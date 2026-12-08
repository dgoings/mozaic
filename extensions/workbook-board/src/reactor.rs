use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::time::Duration;

use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_reactor::{Command, FolderWatch, Process, Restarted, Watch};
use mozaic_ui::{Block, Here, Stored};
use mozaic_wit_json::{Answer, Event, WitResult};

use crate::moves::{self, Moved, StatusMap};
use crate::mozaic_workbook_board::{
    BoardClosed, BoardDrawn, BoardOpened, BoardShowing, BoardUnavailable, BoardWatched,
    CardDetails, CardDetailsReply, CloseBoard, CloseBoardReply, ContentRef, MoveCard,
    MoveCardReply, MoveFailed, OpenBoard, OpenBoardReply, PACKAGE, Reactor, ReadFailed, Settings,
    Showing, TaskMoved, Unavailable, Watched,
};
use crate::tasks::{self, Answered, Refused, Statuses, Tasks};
use crate::{details, draw};

const GATHER_MS: u32 = 1_000;
const WITHIN_MS: u32 = 20_000;
const WITHIN_SECONDS: u32 = WITHIN_MS / 1_000;
const MOST_OUTPUT: usize = 6 * 1024 * 1024;
const BOARD: &str = "board";
const STATUSES: &str = "board-statuses";
const DETAILS: &str = "board-card";
const MOST_QUEUED: usize = 3;
const MOVE_WITHIN: Duration = Duration::from_secs(150);
const MOST_NAME: usize = 100;
const BOARD_CLOSED: &str = "the board was closed";
const COMMAND: &str = "workbook";
const QUIETLY: &str = "exec \"$0\" \"$@\" 2>/dev/null";
const GIT_QUIETLY: &str = "git \"$@\" 2>/dev/null";
const NOT_FOUND: i32 = 127;

thread_local! {
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

#[derive(Clone, Debug, PartialEq)]
struct Drawing {
    head: String,
    blocks: ContentRef,
    statuses: ContentRef,
}

#[derive(Clone, Debug, PartialEq)]
enum Outcome {
    Drawn(Drawing),
    Failed(String),
    Unavailable(Unavailable),
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Last {
    #[default]
    Nothing,
    Drawn(String),
    Failed(String),
    Unavailable(Unavailable),
}

impl Last {
    fn of(outcome: &Outcome) -> Self {
        match outcome {
            Outcome::Drawn(drawing) => Last::Drawn(drawing.blocks.hash.clone()),
            Outcome::Failed(reason) => Last::Failed(reason.clone()),
            Outcome::Unavailable(why) => Last::Unavailable(*why),
        }
    }

    fn showing(showing: &Showing) -> Self {
        match (&showing.unavailable, &showing.failed, &showing.blocks) {
            (Some(why), _, _) => Last::Unavailable(*why),
            (None, Some(reason), _) => Last::Failed(reason.clone()),
            (None, None, Some(blocks)) => Last::Drawn(blocks.hash.clone()),
            (None, None, None) => Last::Nothing,
        }
    }
}

fn seeded(showing: &Showing) -> Option<Drawing> {
    Some(Drawing {
        head: showing.head.clone()?,
        blocks: showing.blocks.clone()?,
        statuses: showing.statuses.clone()?,
    })
}

struct Root {
    panels: BTreeSet<String>,
    refs: FolderWatch,
    packed: Watch,
    generation: u64,
    drawing: Option<Drawing>,
    outcome: Option<Outcome>,
    reading: bool,
    again: bool,
    wanted: bool,
    process: Option<Process>,
    jobs: VecDeque<Job>,
}

impl Root {
    fn stop(self) {
        self.refs.stop();
        self.packed.stop();
        if let Some(process) = self.process {
            process.kill();
        }
        for job in self.jobs {
            job.cancel();
        }
    }
}

struct Move {
    id: String,
    panel: String,
    card: String,
    column: String,
    before: Option<String>,
}

struct Details {
    id: String,
    card: String,
}

enum Job {
    Move(Move),
    Details(Details),
}

impl Job {
    fn cancel(self) {
        let reason = BOARD_CLOSED.to_owned();
        match self {
            Job::Move(Move { id, .. }) => answer_move(&id, Err(reason)),
            Job::Details(Details { id, .. }) => answer_details(&id, Err(reason)),
        }
    }
}

fn answer_move(id: &str, result: Result<(), String>) {
    if let Err(reason) = mozaic_reactor::reply::<MoveCard>(id, &WitResult::from(result)) {
        eprintln!("couldn't answer {id}: {reason}");
    }
}

fn answer_details(id: &str, result: Result<Vec<Block>, String>) {
    if let Err(reason) = mozaic_reactor::reply::<CardDetails>(id, &WitResult::from(result)) {
        eprintln!("couldn't answer {id}: {reason}");
    }
}

struct Rejected {
    reason: String,
    validation: bool,
}

struct Read {
    outcome: Outcome,
    moved: Vec<Moved>,
}

struct Panel {
    root: String,
    last: Last,
}

#[derive(Clone, Default)]
struct Shared {
    roots: Rc<RefCell<HashMap<String, Root>>>,
    panels: Rc<RefCell<HashMap<String, Panel>>>,
    opening: Rc<RefCell<HashSet<String>>>,
}

#[derive(Default)]
pub struct Boards {
    shared: Shared,
}

enum Ran {
    Exited(Option<i32>, Vec<u8>),
    TimedOut,
    TooLarge,
}

fn command() -> String {
    let command = mozaic_reactor::settings_or(Settings::defaults).command;
    if command.trim().is_empty() {
        COMMAND.to_owned()
    } else {
        command
    }
}

fn last_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}

fn folder_of(open: OpenBoard) -> Option<String> {
    let OpenBoard { folder, here } = open;
    folder
        .filter(|folder| !folder.trim().is_empty())
        .or_else(|| {
            let Here {
                folders, panels, ..
            } = here?;
            folders
                .and_then(|folders| folders.into_iter().next())
                .or_else(|| {
                    panels
                        .into_iter()
                        .filter(|panel| panel.front)
                        .find_map(|panel| panel.folder)
                })
        })
}

async fn collected(process: Process) -> Option<(Option<i32>, Vec<u8>)> {
    let mut bytes = Vec::new();
    while let Some(chunk) = process.read().await {
        if bytes.len() + chunk.len() > MOST_OUTPUT {
            return None;
        }
        bytes.extend(chunk);
    }
    Some((process.exited().await, bytes))
}

async fn drained(process: Process) {
    while process.read().await.is_some() {}
}

async fn ran(process: Process) -> Ran {
    let collecting = collected(process);
    let limit = mozaic_reactor::sleep(WITHIN_MS);
    pin_mut!(collecting, limit);
    let ran = match future::select(collecting, limit).await {
        Either::Left((Some((code, bytes)), _)) => return Ran::Exited(code, bytes),
        Either::Left((None, _)) => Ran::TooLarge,
        Either::Right(_) => Ran::TimedOut,
    };
    process.kill();
    mozaic_reactor::spawn(drained(process));
    ran
}

fn lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(str::to_owned)
        .collect()
}

async fn repository(folder: &str) -> Option<(String, String)> {
    let args = [
        "-c",
        GIT_QUIETLY,
        "sh",
        "-C",
        folder,
        "rev-parse",
        "--path-format=absolute",
        "--show-toplevel",
        "--git-common-dir",
    ];
    let Ran::Exited(Some(0), bytes) =
        ran(Process::start(&Command::new("/bin/sh", &args, "/"))).await
    else {
        return None;
    };
    let [root, common_dir]: [String; 2] = lines(&bytes).try_into().ok()?;
    Some((root, common_dir))
}

fn refusal(what: &str, refused: &Refused) -> Outcome {
    if refused.not_initialized() {
        return Outcome::Unavailable(Unavailable::Uninitialized);
    }
    let Refused { category, message } = refused;
    Outcome::Failed(format!("{what} refused ({category}): {message}"))
}

fn output_of(what: &str, ran: Ran) -> Result<Vec<u8>, Outcome> {
    match ran {
        Ran::Exited(Some(0), bytes) => Ok(bytes),
        Ran::Exited(None | Some(NOT_FOUND), _) => {
            Err(Outcome::Unavailable(Unavailable::MissingCommand))
        }
        Ran::Exited(Some(code), bytes) => Err(tasks::refused(&bytes).map_or_else(
            || Outcome::Failed(format!("{what} stopped with exit code {code}")),
            |refused| refusal(what, &refused),
        )),
        Ran::TimedOut => Err(Outcome::Failed(format!(
            "{what} took longer than {WITHIN_SECONDS} s, so it was stopped"
        ))),
        Ran::TooLarge => Err(Outcome::Failed(format!(
            "{what} printed more than {} MB, so it was stopped",
            MOST_OUTPUT / 1024 / 1024
        ))),
    }
}

fn answered<T>(what: &str, parsed: Result<Answered<T>, String>) -> Result<T, Outcome> {
    match parsed {
        Ok(Answered::Read(read)) => Ok(read),
        Ok(Answered::Refused(refused)) => Err(refusal(what, &refused)),
        Err(reason) => Err(Outcome::Failed(format!(
            "{what} printed output that {reason}"
        ))),
    }
}

fn drawn(root: &str, statuses: &Statuses, listed: &Tasks) -> Result<(Drawing, StatusMap), Outcome> {
    let failed = |error: String| Outcome::Failed(format!("keeping the board: {error}"));
    let blocks = draw::board(
        &format!("{} tasks", last_name(root)),
        statuses,
        &listed.tasks,
    );
    let blocks = serde_json::to_vec(&blocks).map_err(|error| failed(error.to_string()))?;
    let map = draw::status_map(listed);
    let kept = serde_json::to_vec(&map).map_err(|error| failed(error.to_string()))?;
    let drawing = Drawing {
        head: statuses.head.clone(),
        blocks: mozaic_reactor::content::put(BOARD, &blocks).map_err(failed)?,
        statuses: mozaic_reactor::content::put(STATUSES, &kept).map_err(failed)?,
    };
    Ok((drawing, map))
}

fn rejected(what: &str, ran: Ran) -> Result<Vec<u8>, Rejected> {
    let plain = |reason: String| Rejected {
        reason,
        validation: false,
    };
    match ran {
        Ran::Exited(Some(0), bytes) => Ok(bytes),
        Ran::Exited(None | Some(NOT_FOUND), _) => Err(plain(
            "the workbook command isn't installed, or Settings names one that isn't".to_owned(),
        )),
        Ran::Exited(Some(code), bytes) => Err(tasks::refused(&bytes).map_or_else(
            || plain(format!("{what} stopped with exit code {code}")),
            |refused| refusal_of(what, &refused),
        )),
        Ran::TimedOut => Err(plain(format!(
            "{what} took longer than {WITHIN_SECONDS} s, so it was stopped"
        ))),
        Ran::TooLarge => Err(plain(format!(
            "{what} printed more than {} MB, so it was stopped",
            MOST_OUTPUT / 1024 / 1024
        ))),
    }
}

fn refusal_of(what: &str, refused: &Refused) -> Rejected {
    let Refused { category, message } = refused;
    Rejected {
        reason: format!("{what} refused ({category}): {message}"),
        validation: category == "validation",
    }
}

fn written(what: &str, ran: Ran) -> Result<(), Rejected> {
    let bytes = rejected(what, ran)?;
    match tasks::refused(&bytes) {
        Some(refused) => Err(refusal_of(what, &refused)),
        None => Ok(()),
    }
}

fn named(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MOST_NAME
        && !text.starts_with('-')
        && text
            .chars()
            .all(|each| each.is_ascii_alphanumeric() || matches!(each, '-' | '_' | '.'))
}

impl Shared {
    fn alive(&self, root: &str, generation: u64) -> bool {
        self.roots
            .borrow()
            .get(root)
            .is_some_and(|known| known.generation == generation)
    }

    async fn run(&self, root: &str, generation: u64, program: &str, args: &[&str]) -> Option<Ran> {
        let argv: Vec<&str> = ["-c", QUIETLY, program]
            .into_iter()
            .chain(args.iter().copied())
            .collect();
        let process = Process::start(&Command::new("/bin/sh", &argv, root));
        match self
            .roots
            .borrow_mut()
            .get_mut(root)
            .filter(|known| known.generation == generation)
        {
            Some(known) => known.process = Some(process),
            None => {
                process.kill();
                return None;
            }
        }
        let ran = ran(process).await;
        let mut roots = self.roots.borrow_mut();
        let known = roots
            .get_mut(root)
            .filter(|known| known.generation == generation)?;
        known.process = None;
        Some(ran)
    }

    fn cached(&self, root: &str, head: &str) -> Option<Drawing> {
        self.roots
            .borrow()
            .get(root)?
            .drawing
            .clone()
            .filter(|drawing| drawing.head == head)
    }

    async fn read(&self, root: &str, generation: u64) -> Option<Read> {
        let program = command();
        let listing_statuses = "workbook status list";
        let ran = self
            .run(root, generation, &program, &["status", "list", "--json"])
            .await?;
        let statuses = match output_of(listing_statuses, ran)
            .and_then(|bytes| answered(listing_statuses, tasks::statuses(&bytes)))
        {
            Ok(statuses) => statuses,
            Err(outcome) => {
                return Some(Read {
                    outcome,
                    moved: Vec::new(),
                });
            }
        };
        if let Some(drawing) = self.cached(root, &statuses.head) {
            return Some(Read {
                outcome: Outcome::Drawn(drawing),
                moved: Vec::new(),
            });
        }
        let listing = "workbook list";
        let ran = self
            .run(root, generation, &program, &["list", "--json"])
            .await?;
        let done = statuses.done();
        let drawing = output_of(listing, ran)
            .and_then(|bytes| answered(listing, tasks::tasks(&bytes, &done)))
            .and_then(|listed| {
                drawn(root, &statuses, &listed)
                    .map(|(drawing, map)| (drawing, map, listed.complete()))
            });
        Some(match drawing {
            Ok((drawing, map, complete)) => Read {
                moved: if complete {
                    self.changed(root, &map)
                } else {
                    Vec::new()
                },
                outcome: Outcome::Drawn(drawing),
            },
            Err(outcome) => Read {
                outcome,
                moved: Vec::new(),
            },
        })
    }

    fn drawn_before(&self, root: &str) -> Option<StatusMap> {
        let statuses = self.roots.borrow().get(root)?.drawing.clone()?.statuses;
        moves::read(&mozaic_reactor::content::read(&statuses).ok()?)
    }

    fn changed(&self, root: &str, now: &StatusMap) -> Vec<Moved> {
        let Some(before) = self.drawn_before(root) else {
            return Vec::new();
        };
        moves::changes(&before, now).unwrap_or_else(|count| {
            eprintln!("{count} tasks changed status at once, so none were recorded");
            Vec::new()
        })
    }

    fn enqueue(&self, panel: &str, job: Job) -> Result<(), String> {
        let root = self
            .panels
            .borrow()
            .get(panel)
            .map(|shown| shown.root.clone())
            .ok_or_else(|| "this board isn't open on a repository".to_owned())?;
        {
            let mut roots = self.roots.borrow_mut();
            let known = roots
                .get_mut(&root)
                .ok_or_else(|| "this board isn't open on a repository".to_owned())?;
            if known.jobs.len() >= MOST_QUEUED {
                return Err("wait for the moves before this one to finish".to_owned());
            }
            known.jobs.push_back(job);
        }
        self.wake(&root, false, false);
        Ok(())
    }

    async fn working(&self, root: &str, generation: u64) -> bool {
        loop {
            let job = {
                let mut roots = self.roots.borrow_mut();
                let Some(known) = roots
                    .get_mut(root)
                    .filter(|known| known.generation == generation)
                else {
                    return false;
                };
                known.jobs.pop_front()
            };
            match job {
                Some(Job::Move(job)) => {
                    if self.moving(root, generation, job).await && self.leave_for_read(root) {
                        return true;
                    }
                }
                Some(Job::Details(job)) => self.detailing(root, generation, job).await,
                None => return true,
            }
        }
    }

    fn kept_map(&self, root: &str) -> Result<StatusMap, String> {
        self.drawn_before(root)
            .ok_or_else(|| "the board hasn't drawn its tasks yet".to_owned())
    }

    async fn write(
        &self,
        root: &str,
        generation: u64,
        what: &str,
        args: &[&str],
    ) -> Result<(), Rejected> {
        let ran = self
            .run(root, generation, &command(), args)
            .await
            .ok_or_else(|| Rejected {
                reason: BOARD_CLOSED.to_owned(),
                validation: false,
            })?;
        written(what, ran)
    }

    async fn moved(&self, root: &str, generation: u64, job: &Move) -> Result<(), String> {
        let Move {
            card,
            column,
            before,
            ..
        } = job;
        let kept = self.kept_map(root)?;
        let status = kept
            .get(card)
            .ok_or_else(|| "that task isn't on this board any more".to_owned())?;
        if status != column {
            self.write(
                root,
                generation,
                "workbook update",
                &["update", card, "--status", column, "--json"],
            )
            .await
            .map_err(|rejected| rejected.reason)?;
            self.wants_again(root);
        }
        let Some(before) = before
            .as_deref()
            .filter(|before| kept.get(*before) == Some(column))
        else {
            return Ok(());
        };
        match self
            .write(
                root,
                generation,
                "workbook move",
                &["move", card, "--before", before, "--json"],
            )
            .await
        {
            Err(Rejected {
                validation: false,
                reason,
            }) => Err(reason),
            Ok(()) | Err(_) => Ok(()),
        }
    }

    fn wants_again(&self, root: &str) {
        if let Some(known) = self.roots.borrow_mut().get_mut(root) {
            known.wanted = true;
        }
    }

    fn leave_for_read(&self, root: &str) -> bool {
        let mut roots = self.roots.borrow_mut();
        let Some(known) = roots.get_mut(root) else {
            return false;
        };
        let waiting = !known.jobs.is_empty();
        known.again |= waiting;
        waiting
    }

    async fn moving(&self, root: &str, generation: u64, job: Move) -> bool {
        let result = self.moved(root, generation, &job).await;
        if let Err(reason) = &result {
            self.move_failed(root, &job, reason);
        }
        let wrote = result.is_ok() && self.is_wanted(root);
        answer_move(&job.id, result);
        wrote
    }

    fn is_wanted(&self, root: &str) -> bool {
        self.roots
            .borrow()
            .get(root)
            .is_some_and(|known| known.wanted)
    }

    fn move_failed(&self, root: &str, job: &Move, reason: &str) {
        if !self.panels.borrow().contains_key(&job.panel) {
            return;
        }
        let fact = MoveFailed {
            root: root.to_owned(),
            card: job.card.clone(),
            reason: reason.to_owned(),
        };
        if let Err(error) = mozaic_reactor::emit(&job.panel, &fact, None) {
            eprintln!("recording {}'s failed move: {error}", job.panel);
            return;
        }
        if let Some(shown) = self.panels.borrow_mut().get_mut(&job.panel) {
            shown.last = Last::Failed(reason.to_owned());
        }
    }

    async fn shown(&self, root: &str, generation: u64, card: &str) -> Result<Vec<Block>, String> {
        let ran = self
            .run(root, generation, &command(), &["show", card, "--json"])
            .await
            .ok_or_else(|| BOARD_CLOSED.to_owned())?;
        let what = "workbook show";
        let bytes = rejected(what, ran).map_err(|rejected| rejected.reason)?;
        let shown = match tasks::shown(&bytes) {
            Ok(Answered::Read(shown)) => shown,
            Ok(Answered::Refused(refused)) => return Err(refusal_of(what, &refused).reason),
            Err(reason) => return Err(format!("{what} printed output that {reason}")),
        };
        let blocks =
            serde_json::to_vec(&details::blocks(&shown)).map_err(|error| error.to_string())?;
        let kept = mozaic_reactor::content::put(DETAILS, &blocks)?;
        Ok(vec![Block::Stored(Stored { content: kept.hash })])
    }

    async fn detailing(&self, root: &str, generation: u64, job: Details) {
        let result = self.shown(root, generation, &job.card).await;
        answer_details(&job.id, result);
    }

    fn begin(&self, root: &str) {
        if let Some(known) = self.roots.borrow_mut().get_mut(root) {
            known.again = false;
        }
    }

    fn wants(&self, root: &str) -> bool {
        self.roots
            .borrow_mut()
            .get_mut(root)
            .is_some_and(|known| std::mem::take(&mut known.wanted))
    }

    fn continues(&self, root: &str) -> bool {
        let mut roots = self.roots.borrow_mut();
        let Some(known) = roots.get_mut(root) else {
            return false;
        };
        if known.again {
            return true;
        }
        known.reading = false;
        false
    }

    fn settle(&self, root: &str, generation: u64, read: Read) {
        let Read { outcome, moved } = read;
        let panels: Vec<String> = {
            let mut roots = self.roots.borrow_mut();
            let Some(known) = roots
                .get_mut(root)
                .filter(|known| known.generation == generation)
            else {
                return;
            };
            if let Outcome::Drawn(drawing) = &outcome {
                known.drawing = Some(drawing.clone());
            }
            known.outcome = Some(outcome.clone());
            known.panels.iter().cloned().collect()
        };
        for panel in panels {
            if let Err(reason) = self.deliver(&panel, root, &outcome) {
                eprintln!("drawing {panel}'s board: {reason}");
            }
        }
        for Moved { id, from, to } in moved {
            let fact = TaskMoved {
                root: root.to_owned(),
                id,
                from,
                to,
            };
            if let Err(reason) = mozaic_reactor::emit(PACKAGE, &fact, None) {
                eprintln!("recording a task moved: {reason}");
            }
        }
    }

    fn deliver(&self, panel: &str, root: &str, outcome: &Outcome) -> Result<(), String> {
        let last = Last::of(outcome);
        if self
            .panels
            .borrow()
            .get(panel)
            .is_none_or(|shown| shown.last == last)
        {
            return Ok(());
        }
        let root = root.to_owned();
        match outcome {
            Outcome::Drawn(drawing) => mozaic_reactor::emit(
                panel,
                &BoardDrawn {
                    root,
                    head: drawing.head.clone(),
                    blocks: drawing.blocks.clone(),
                    statuses: drawing.statuses.clone(),
                },
                None,
            )?,
            Outcome::Failed(reason) => mozaic_reactor::emit(
                panel,
                &ReadFailed {
                    root,
                    reason: reason.clone(),
                },
                None,
            )?,
            Outcome::Unavailable(why) => mozaic_reactor::emit(
                panel,
                &BoardUnavailable {
                    folder: root,
                    why: *why,
                },
                None,
            )?,
        }
        if let Some(shown) = self.panels.borrow_mut().get_mut(panel) {
            shown.last = last;
        }
        Ok(())
    }

    fn schedule(&self, root: &str, gather: bool) {
        self.wake(root, gather, true);
    }

    fn wake(&self, root: &str, gather: bool, wanted: bool) {
        let generation = {
            let mut roots = self.roots.borrow_mut();
            let Some(known) = roots.get_mut(root) else {
                return;
            };
            known.wanted |= wanted;
            if known.reading {
                known.again = true;
                return;
            }
            known.reading = true;
            known.generation
        };
        mozaic_reactor::spawn(reading(self.clone(), root.to_owned(), generation, gather));
    }

    fn arm(&self, root: &str, common_dir: &str, drawing: Option<Drawing>) {
        let generation = GENERATION.replace(GENERATION.get() + 1);
        let refs = FolderWatch::start(&format!("{common_dir}/refs/workbook"));
        let packed = Watch::start(&format!("{common_dir}/packed-refs"));
        let outcome = drawing.clone().map(Outcome::Drawn);
        let known = Root {
            panels: BTreeSet::new(),
            refs,
            packed,
            generation,
            drawing,
            outcome,
            reading: false,
            again: false,
            wanted: false,
            process: None,
            jobs: VecDeque::new(),
        };
        if let Some(before) = self.roots.borrow_mut().insert(root.to_owned(), known) {
            before.stop();
        }
        mozaic_reactor::spawn(following_refs(
            self.clone(),
            root.to_owned(),
            generation,
            refs,
        ));
        mozaic_reactor::spawn(following_packed(
            self.clone(),
            root.to_owned(),
            generation,
            packed,
        ));
    }

    fn attach(
        &self,
        panel: &str,
        root: &str,
        common_dir: &str,
        last: Last,
        seed: Option<Drawing>,
    ) -> bool {
        self.panels.borrow_mut().insert(
            panel.to_owned(),
            Panel {
                root: root.to_owned(),
                last,
            },
        );
        let armed = self.roots.borrow().contains_key(root);
        if !armed {
            self.arm(root, common_dir, seed);
        }
        if let Some(known) = self.roots.borrow_mut().get_mut(root) {
            known.panels.insert(panel.to_owned());
        }
        !armed
    }

    fn opened(&self, panel: &str, root: &str, common_dir: &str) -> Result<(), String> {
        mozaic_reactor::emit(
            panel,
            &BoardOpened {
                root: root.to_owned(),
                common_dir: common_dir.to_owned(),
            },
            None,
        )?;
        mozaic_reactor::emit(
            PACKAGE,
            &BoardWatched {
                panel: panel.to_owned(),
                root: root.to_owned(),
                common_dir: common_dir.to_owned(),
            },
            None,
        )?;
        if self.attach(panel, root, common_dir, Last::Nothing, None) {
            self.schedule(root, false);
            return Ok(());
        }
        let outcome = self
            .roots
            .borrow()
            .get(root)
            .and_then(|known| known.outcome.clone());
        match outcome {
            Some(outcome) => self.deliver(panel, root, &outcome),
            None => Ok(()),
        }
    }

    fn not_git(&self, panel: &str, folder: &str) -> Result<(), String> {
        mozaic_reactor::emit(
            panel,
            &BoardUnavailable {
                folder: folder.to_owned(),
                why: Unavailable::OutsideGit,
            },
            None,
        )
    }

    fn closed(&self, panel: &str) -> Result<(), String> {
        self.opening.borrow_mut().remove(panel);
        let Some(Panel { root, .. }) = self.panels.borrow_mut().remove(panel) else {
            return Ok(());
        };
        let emptied = {
            let mut roots = self.roots.borrow_mut();
            roots.get_mut(&root).is_some_and(|known| {
                known.panels.remove(panel);
                known.panels.is_empty()
            })
        };
        if emptied && let Some(known) = self.roots.borrow_mut().remove(&root) {
            known.stop();
        }
        mozaic_reactor::emit(
            PACKAGE,
            &BoardClosed {
                panel: panel.to_owned(),
            },
            None,
        )
    }

    fn stop_all(&self) {
        for (_, known) in self.roots.borrow_mut().drain() {
            known.stop();
        }
        self.panels.borrow_mut().clear();
        self.opening.borrow_mut().clear();
    }

    fn resume(&self) -> Result<(), String> {
        let watched = mozaic_reactor::query(PACKAGE, &Watched {})?;
        let mut roots = BTreeSet::new();
        for BoardWatched {
            panel,
            root,
            common_dir,
        } in watched
        {
            let showing = mozaic_reactor::query(&panel, &BoardShowing {}).ok();
            let last = showing.as_ref().map_or(Last::Nothing, Last::showing);
            let seed = showing.as_ref().and_then(seeded);
            self.attach(&panel, &root, &common_dir, last, seed);
            roots.insert(root);
        }
        for root in roots {
            self.schedule(&root, false);
        }
        Ok(())
    }
}

async fn reading(shared: Shared, root: String, generation: u64, mut gather: bool) {
    loop {
        if gather {
            mozaic_reactor::sleep(GATHER_MS).await;
        }
        shared.begin(&root);
        if !shared.working(&root, generation).await {
            return;
        }
        if shared.wants(&root) {
            let Some(read) = shared.read(&root, generation).await else {
                return;
            };
            shared.settle(&root, generation, read);
        }
        if !shared.continues(&root) {
            return;
        }
        gather = true;
    }
}

async fn following_refs(shared: Shared, root: String, generation: u64, watch: FolderWatch) {
    while watch.changes().await.is_some() {
        if !shared.alive(&root, generation) {
            return;
        }
        shared.schedule(&root, true);
    }
}

async fn following_packed(shared: Shared, root: String, generation: u64, watch: Watch) {
    while watch.changed().await {
        if !shared.alive(&root, generation) {
            return;
        }
        shared.schedule(&root, true);
    }
}

async fn opening(shared: Shared, panel: String, folder: String) {
    let found = repository(&folder).await;
    if !shared.opening.borrow_mut().remove(&panel) {
        return;
    }
    let done = match found {
        Some((root, common_dir)) => shared.opened(&panel, &root, &common_dir),
        None => shared.not_git(&panel, &folder),
    };
    if let Err(reason) = done {
        eprintln!("opening {panel}'s board: {reason}");
    }
}

impl Restarted for Boards {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        self.shared.stop_all();
        if let Err(reason) = self.shared.resume() {
            eprintln!("watching the open boards again: {reason}");
        }
        Ok(())
    }
}

impl Reactor for Boards {
    fn move_card(&mut self, event: Event<MoveCard>) -> Result<Answer<MoveCardReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let MoveCard {
            card,
            column,
            before,
        } = payload;
        let valid = named(&card) && named(&column) && before.as_deref().is_none_or(named);
        let queued = if valid {
            self.shared.enqueue(
                &stream,
                Job::Move(Move {
                    id,
                    panel: stream.clone(),
                    card,
                    column,
                    before,
                }),
            )
        } else {
            Err("that isn't a task and a status to move it to".to_owned())
        };
        Ok(match queued {
            Ok(()) => Answer::Later(MOVE_WITHIN),
            Err(value) => Answer::Now(MoveCardReply::Err { value }),
        })
    }

    fn card_details(
        &mut self,
        event: Event<CardDetails>,
    ) -> Result<Answer<CardDetailsReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let queued = if named(&payload.card) {
            self.shared.enqueue(
                &stream,
                Job::Details(Details {
                    id,
                    card: payload.card,
                }),
            )
        } else {
            Err("that isn't a task".to_owned())
        };
        Ok(match queued {
            Ok(()) => Answer::Later(MOVE_WITHIN),
            Err(value) => Answer::Now(CardDetailsReply::Err { value }),
        })
    }

    fn open_board(&mut self, event: Event<OpenBoard>) -> Result<Answer<OpenBoardReply>, String> {
        let Event {
            stream, payload, ..
        } = event;
        let Some(folder) = folder_of(payload) else {
            return Ok(Answer::Now(OpenBoardReply::Err {
                value: "pick a folder in a repository".to_owned(),
            }));
        };
        self.shared.opening.borrow_mut().insert(stream.clone());
        mozaic_reactor::spawn(opening(self.shared.clone(), stream, folder));
        Ok(Answer::Now(OpenBoardReply::Ok { value: () }))
    }

    fn close_board(&mut self, event: Event<CloseBoard>) -> Result<Answer<CloseBoardReply>, String> {
        Ok(Answer::Now(match self.shared.closed(&event.stream) {
            Ok(()) => CloseBoardReply::Ok { value: () },
            Err(value) => CloseBoardReply::Err { value },
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_command_or_one_that_isnt_installed_says_so_and_a_refusal_says_why() {
        for ran in [
            Ran::Exited(None, Vec::new()),
            Ran::Exited(Some(127), Vec::new()),
        ] {
            assert!(matches!(
                output_of("workbook list", ran),
                Err(Outcome::Unavailable(Unavailable::MissingCommand))
            ));
        }
        let not_initialized = br#"{"format":"workbook.error","version":1,"error":{"category":"not-initialized","message":"run setup"}}"#;
        assert!(matches!(
            output_of(
                "workbook status list",
                Ran::Exited(Some(1), not_initialized.to_vec())
            ),
            Err(Outcome::Unavailable(Unavailable::Uninitialized))
        ));
        assert_eq!(
            output_of("workbook list", Ran::Exited(Some(2), b"panic".to_vec())).err(),
            Some(Outcome::Failed(
                "workbook list stopped with exit code 2".to_owned()
            ))
        );
        assert_eq!(
            output_of("workbook list", Ran::TimedOut).err(),
            Some(Outcome::Failed(
                "workbook list took longer than 20 s, so it was stopped".to_owned()
            ))
        );
    }

    #[test]
    fn only_plain_ids_and_statuses_reach_the_commands_arguments() {
        for good in [
            "EX-01M9AY54NKY1AAAAAAAAAAAAAA",
            "in-progress",
            "in_review.2",
        ] {
            assert!(named(good), "{good}");
        }
        for bad in [
            "",
            "--status",
            "-x",
            "a b",
            "a;b",
            "$(x)",
            &"x".repeat(MOST_NAME + 1),
        ] {
            assert!(!named(bad), "{bad}");
        }
    }

    #[test]
    fn a_refusal_to_order_across_priorities_is_told_apart_from_a_failure() {
        let refused = br#"{"format":"workbook.error","version":1,"error":{"category":"validation","message":"move anchor must be in the same status and priority bucket"}}"#;
        let ordering = written("workbook move", Ran::Exited(Some(1), refused.to_vec()));
        assert!(matches!(
            ordering,
            Err(Rejected {
                validation: true,
                ..
            })
        ));
        let missing = br#"{"format":"workbook.error","version":1,"error":{"category":"not-found","message":"no such task"}}"#;
        let Err(rejected) = written("workbook update", Ran::Exited(Some(1), missing.to_vec()))
        else {
            panic!("a missing task is a failure");
        };
        assert!(!rejected.validation);
        assert!(rejected.reason.contains("no such task"));
        assert!(written("workbook update", Ran::Exited(Some(0), b"{}".to_vec())).is_ok());
        assert!(written("workbook update", Ran::Exited(Some(0), missing.to_vec())).is_err());
        assert!(written("workbook update", Ran::TimedOut).is_err());
    }

    #[test]
    fn a_board_opens_on_the_folder_picked_or_else_the_one_youre_in() {
        let open = |folder: Option<&str>, folders: Option<Vec<String>>| OpenBoard {
            folder: folder.map(str::to_owned),
            here: Some(Here {
                workspace: None,
                panels: Vec::new(),
                chosen: None,
                home: "/home".to_owned(),
                folders,
            }),
        };
        assert_eq!(
            folder_of(open(Some("/work/a"), Some(vec!["/work/b".to_owned()]))).as_deref(),
            Some("/work/a")
        );
        assert_eq!(
            folder_of(open(None, Some(vec!["/work/b".to_owned()]))).as_deref(),
            Some("/work/b")
        );
        assert_eq!(folder_of(open(None, None)), None);
    }
}
