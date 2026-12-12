use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use futures::channel::oneshot;
use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_agent::{
    ChooseProvider, ProviderChanged, ProviderState, ProviderStatus, ProviderStatuses,
    ProviderWanted, Providers, SessionEnded, SessionFailed, SessionStarted, StreamProvider,
    TurnFinished, TurnInterrupted, TurnStarted,
};
use mozaic_canvas::{Layout, SectionsArranged};
use mozaic_reactor::{Command, FolderWatch, Process, Restarted};
use mozaic_ui::{Does, Entry, Sent};
use mozaic_wit_json::{Answer, Event, Request, WitResult};
use mozaic_workspace::{AddPanel, Opened};
use serde_json::json;

use crate::boxes::{
    self, CLAUDE, Clock, named, pick_chosen, provider_id, sandbox_of, side_label, side_word,
};
use crate::bringing;
use crate::limits;
use crate::link;
use crate::make::{self, CONFIRM_WITHIN, MAKE_WITHIN};
use crate::moves;
use crate::moving;
use crate::mozaic_ds9::{
    BringBack, BringBackReply, CancelMove, CancelMoveReply, ChosenCopy, InUse, ListedState,
    Listing, ListingFailed, MakeFromForm, MakeFromFormReply, MakeSandbox, MakeSandboxReply,
    MoveFromRow, MoveFromRowReply, MoveSandbox, MoveSandboxReply, NewSandbox, NewSandboxReply,
    OpenInSandbox, OpenInSandboxReply, PACKAGE, Reactor, Refresh, RefreshReply, RemoveSandbox,
    RemoveSandboxReply, RunInSandbox, RunInSandboxReply, Sandbox, SandboxFailed, SandboxLeft,
    SandboxPicks, SandboxPicksReply, SandboxSpec, SandboxUsed, Sandboxes, SandboxesListed,
    Settings, StartNewSandbox, StartNewSandboxReply, StartSandbox, StartSandboxReply, StopSandbox,
    StopSandboxReply, TerminalWorking, UseCopy, UseCopyReply, UseSandbox, UseSandboxReply,
};
use crate::provider::{self, Folders};

const AGENT: &str = mozaic_agent::PACKAGE;
pub const POOL: &str = mozaic_workspace::PACKAGE;
pub const TERMINAL: &str = mozaic_terminal::PACKAGE;
const LIST_WITHIN_MS: u32 = 30_000;
pub const ACT_WITHIN_MS: u32 = 120_000;
pub const PROBE_WITHIN_MS: u32 = 10_000;
pub const ANSWER_WITHIN: Duration = Duration::from_secs(150);
const BRING_BACK_WITHIN: Duration = Duration::from_secs(32 * 60);
const REMOVE_WITHIN: Duration = Duration::from_secs(17 * 60);
const MOST_LISTING: usize = 1024 * 1024;
const MOST_SAID: usize = 64 * 1024;
const MOST_REASON: usize = 400;
const WAIT_STEP_MS: u32 = 100;
const MOST_MINUTES: u32 = 24 * 60;
pub const NO_NODE: &str = "DS9 sandboxes need node on your PATH";
const NODE_PROBE: &str = "command -v node";

type Waiters<T> = RefCell<HashMap<String, T>>;

#[derive(Default)]
pub struct Shared {
    listing: Cell<bool>,
    again: Cell<bool>,
    timer: Cell<bool>,
    open: Cell<bool>,
    node: RefCell<Option<String>>,
    watching: Cell<bool>,
    offset: Cell<Option<i32>>,
    attempt: Cell<u64>,
    using: RefCell<HashMap<String, (String, bool)>>,
    offering: RefCell<HashSet<String>>,
    preparing: RefCell<HashSet<String>>,
    pub job_watch: Cell<Option<FolderWatch>>,
    pub job_waiters: RefCell<Vec<oneshot::Sender<()>>>,
    pub jobs_pending: Cell<usize>,
    pub driving: RefCell<HashSet<String>>,
    pub made_waiters: Waiters<Vec<oneshot::Sender<Result<(), String>>>>,
    pub confirming: Waiters<oneshot::Sender<String>>,
    pub bringing: RefCell<HashSet<String>>,
    pub form_streams: RefCell<HashMap<String, String>>,
    pub removing: RefCell<HashSet<String>>,
    pub moving: RefCell<HashSet<String>>,
    pub move_asks: Waiters<oneshot::Sender<bool>>,
    pub limits: RefCell<HashMap<String, (i64, oneshot::Sender<()>)>>,
}

impl Shared {
    pub fn attempt(&self) -> u64 {
        let next = self.attempt.get() + 1;
        self.attempt.set(next);
        next
    }

    fn wanted(&self) -> bool {
        self.open.get() || !self.using.borrow().is_empty()
    }

    pub fn working_in(&self, name: &str) -> bool {
        self.using
            .borrow()
            .values()
            .any(|(sandbox, working)| sandbox == name && *working)
    }
}

#[derive(Default)]
pub struct Ds9 {
    shared: Rc<Shared>,
}

fn app_key() -> String {
    format!("{PACKAGE}/sandboxes")
}

pub fn settings() -> Settings {
    mozaic_reactor::settings_or(Settings::defaults)
}

pub fn folder(variable: &str) -> Result<String, String> {
    std::env::var(variable).map_err(|_| format!("the daemon gave ds9 no {variable}"))
}

pub fn short(text: &str) -> String {
    let line = text.trim();
    if line.chars().count() <= MOST_REASON {
        return line.to_owned();
    }
    let cut: String = line.chars().take(MOST_REASON).collect();
    format!("{cut}…")
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
        })
}

pub struct Ran {
    pub code: Option<i32>,
    pub said: String,
}

async fn collected(process: Process, most: usize) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    while let Some(chunk) = process.read().await {
        if bytes.len() + chunk.len() > most {
            return None;
        }
        bytes.extend(chunk);
    }
    Some(bytes)
}

async fn drained(process: Process) {
    while process.read().await.is_some() {}
}

pub async fn run(program: &str, args: &[&str], within_ms: u32, most: usize) -> Result<Ran, String> {
    let process = Process::start(&Command::new(program, args, "/"));
    let collecting = collected(process, most);
    let limit = mozaic_reactor::sleep(within_ms);
    pin_mut!(collecting, limit);
    match future::select(collecting, limit).await {
        Either::Left((Some(bytes), _)) => Ok(Ran {
            code: process.exited().await,
            said: String::from_utf8_lossy(&bytes).into_owned(),
        }),
        Either::Left((None, _)) => {
            process.kill();
            mozaic_reactor::spawn(drained(process));
            Err(format!("`{program}` printed more than Mozaic reads"))
        }
        Either::Right(_) => {
            process.kill();
            mozaic_reactor::spawn(drained(process));
            Err(format!(
                "`{program}` didn't finish within {} seconds",
                within_ms / 1000
            ))
        }
    }
}

pub fn refusal(ran: &Ran) -> String {
    let said = serde_json::from_str::<serde_json::Value>(ran.said.trim())
        .ok()
        .and_then(|value| value["error"].as_str().map(str::to_owned));
    short(&said.unwrap_or_else(|| match ran.code {
        Some(code) => format!("ds9 exited with {code}"),
        None => "ds9 was stopped".to_owned(),
    }))
}

fn listed_state() -> ListedState {
    mozaic_reactor::query(PACKAGE, &Listing {}).unwrap_or(ListedState {
        sandboxes: None,
        failed: None,
    })
}

pub fn listed() -> Option<Vec<Sandbox>> {
    listed_state().sandboxes
}

async fn clock(shared: &Shared, listing: &str) -> Option<Clock> {
    if !boxes::has_expiry(listing) {
        return None;
    }
    if shared.offset.get().is_none() {
        let zone = run("/bin/date", &["+%z"], PROBE_WITHIN_MS, 64).await.ok()?;
        shared.offset.set(boxes::offset_minutes(&zone.said));
    }
    Some(Clock {
        now_ms: now_ms(),
        offset_minutes: shared.offset.get()?,
    })
}

fn record_listing(sandboxes: &[Sandbox], before: Option<&[Sandbox]>) -> Result<(), String> {
    if boxes::changed(before, sandboxes) {
        let fact = SandboxesListed {
            sandboxes: sandboxes.to_vec(),
        };
        mozaic_reactor::emit(PACKAGE, &fact, None)?;
    }
    Ok(())
}

fn record_failure(reason: String) -> Result<(), String> {
    if listed_state().failed.as_deref() == Some(reason.as_str()) {
        return Ok(());
    }
    mozaic_reactor::emit(PACKAGE, &ListingFailed { reason }, None)
}

fn state_path(name: &str) -> Result<String, String> {
    Ok(format!(
        "{}/boxes/{name}.json",
        folder("MOZAIC_EXTENSION_DATA")?
    ))
}

pub fn write_state(shared: &Shared, name: &str, text: &str) -> Result<(), String> {
    link::write_file(&state_path(name)?, text, shared.attempt()).map(drop)
}

fn resting(path: &str) -> bool {
    std::fs::read_to_string(path).is_ok_and(|text| moves::resting(&text))
}

fn refresh_at(path: &str, text: &str, attempt: u64) -> Result<bool, String> {
    if resting(path) {
        return Ok(false);
    }
    link::write_file(path, text, attempt)
}

pub fn refresh_state(shared: &Shared, name: &str, text: &str) -> Result<(), String> {
    refresh_at(&state_path(name)?, text, shared.attempt()).map(drop)
}

pub fn pick<'a>(sandboxes: &'a [Sandbox], name: &str) -> Option<&'a Sandbox> {
    let chosen = mozaic_reactor::query(
        PACKAGE,
        &ChosenCopy {
            name: name.to_owned(),
        },
    )
    .ok()
    .flatten();
    pick_chosen(sandboxes, name, chosen)
}

fn update_state_files(shared: &Shared, sandboxes: &[Sandbox]) {
    let mut seen = HashSet::new();
    for sandbox in sandboxes {
        if !seen.insert(sandbox.name.as_str()) {
            continue;
        }
        let Ok(path) = state_path(&sandbox.name) else {
            return;
        };
        if !std::path::Path::new(&path).exists() {
            continue;
        }
        let Some(chosen) = pick(sandboxes, &sandbox.name) else {
            continue;
        };
        if let Err(reason) = refresh_state(shared, &sandbox.name, &boxes::state_file(chosen)) {
            eprintln!("{reason}");
        }
    }
}

fn status_of(provider: &str) -> Option<(ProviderState, Option<String>)> {
    mozaic_reactor::query(AGENT, &ProviderStatuses {})
        .ok()?
        .into_iter()
        .find(|status| status.provider == provider)
        .map(|status| (status.state, status.detail))
}

fn changed(name: &str, state: ProviderState, detail: Option<String>, cause: Option<&str>) {
    let provider = provider_id(name);
    if status_of(&provider) == Some((state, detail.clone())) {
        return;
    }
    let changed = ProviderChanged {
        status: ProviderStatus {
            provider,
            name: provider::name(name),
            state,
            detail,
        },
    };
    if let Err(reason) = mozaic_reactor::emit(AGENT, &changed, cause) {
        eprintln!("couldn't say how {name} is: {reason}");
    }
}

fn unavailable(name: &str, why: String, cause: Option<&str>) {
    changed(name, ProviderState::Unavailable, Some(why), cause);
}

pub fn say_provider(name: &str, state: ProviderState, detail: Option<String>) {
    if status_of(&provider_id(name)).is_some() {
        changed(name, state, detail, None);
    }
}

fn statuses(data: &str) -> HashMap<String, String> {
    let Ok(entries) = std::fs::read_dir(format!("{data}/boxes")) else {
        return HashMap::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let file = entry.file_name().to_string_lossy().into_owned();
            let name = boxes::status_owner(&file)?.to_owned();
            let line = boxes::preparing_line(&std::fs::read_to_string(entry.path()).ok()?)?;
            Some((name, line))
        })
        .collect()
}

fn apply_statuses(shared: &Shared, data: &str) {
    let found = statuses(data);
    for (name, line) in &found {
        if status_of(&provider_id(name)).is_none() {
            continue;
        }
        shared.preparing.borrow_mut().insert(name.clone());
        changed(name, ProviderState::Preparing, Some(line.clone()), None);
    }
    let gone: Vec<String> = shared
        .preparing
        .borrow()
        .iter()
        .filter(|name| !found.contains_key(*name))
        .cloned()
        .collect();
    for name in gone {
        shared.preparing.borrow_mut().remove(&name);
        if matches!(
            status_of(&provider_id(&name)),
            Some((ProviderState::Preparing, Some(_)))
        ) {
            changed(&name, ProviderState::Ready, None, None);
        }
    }
}

fn forget_status(shared: &Shared, name: &str) {
    let Ok(data) = folder("MOZAIC_EXTENSION_DATA") else {
        return;
    };
    drop(std::fs::remove_file(format!("{data}/boxes/{name}.status")));
    apply_statuses(shared, &data);
}

fn watch_statuses(shared: &Rc<Shared>) {
    if shared.watching.replace(true) {
        return;
    }
    let Ok(data) = folder("MOZAIC_EXTENSION_DATA") else {
        return;
    };
    for name in statuses(&data).into_keys() {
        drop(std::fs::remove_file(format!("{data}/boxes/{name}.status")));
    }
    let watch = FolderWatch::start(&data);
    let shared = Rc::clone(shared);
    mozaic_reactor::spawn(async move {
        while watch.changes().await.is_some() {
            apply_statuses(&shared, &data);
        }
    });
}

fn mark_removed(sandboxes: &[Sandbox]) {
    let Ok(offered) = mozaic_reactor::query(AGENT, &Providers {}) else {
        return;
    };
    for provider in offered {
        let Some(name) = sandbox_of(&provider.provider) else {
            continue;
        };
        if pick(sandboxes, name).is_none() {
            unavailable(name, format!("{name} was removed"), None);
        }
    }
}

async fn list_once(shared: &Rc<Shared>) {
    let ds9 = settings().ds9_command;
    let before = listed();
    let ran = run(&ds9, &["ls", "--json"], LIST_WITHIN_MS, MOST_LISTING).await;
    let result = match ran {
        Ok(ran) if ran.code == Some(0) => {
            let clock = clock(shared, &ran.said).await;
            let parsed = boxes::parse(&ran.said, clock);
            if let Ok(sandboxes) = &parsed {
                limits::arm(shared, &boxes::expiries(&ran.said), sandboxes);
            }
            parsed
        }
        Ok(ran) => Err(format!("ds9 ls failed: {}", refusal(&ran))),
        Err(reason) => Err(reason),
    };
    let recorded = match result {
        Ok(sandboxes) => {
            update_state_files(shared, &sandboxes);
            mark_removed(&sandboxes);
            record_listing(&sandboxes, before.as_deref())
        }
        Err(reason) => record_failure(short(&reason)),
    };
    if let Err(reason) = recorded {
        eprintln!("couldn't record the listing: {reason}");
    }
}

pub async fn list(shared: Rc<Shared>) {
    if shared.listing.replace(true) {
        shared.again.set(true);
        let mut waited = 0;
        while shared.listing.get() && waited < LIST_WITHIN_MS * 3 {
            mozaic_reactor::sleep(WAIT_STEP_MS).await;
            waited += WAIT_STEP_MS;
        }
        return;
    }
    loop {
        shared.again.set(false);
        list_once(&shared).await;
        if !shared.again.get() {
            break;
        }
    }
    shared.listing.set(false);
}

fn schedule(shared: &Rc<Shared>) {
    if shared.timer.get() || !shared.wanted() {
        return;
    }
    shared.timer.set(true);
    let shared = Rc::clone(shared);
    mozaic_reactor::spawn(async move {
        loop {
            let minutes = settings().refresh_minutes.clamp(1, MOST_MINUTES);
            mozaic_reactor::sleep(minutes * 60_000).await;
            if !shared.wanted() {
                break;
            }
            list(Rc::clone(&shared)).await;
        }
        shared.timer.set(false);
    });
}

pub async fn node_path(shared: &Shared) -> Option<String> {
    if let Some(path) = shared.node.borrow().clone() {
        return Some(path);
    }
    let found = run("/bin/sh", &["-c", NODE_PROBE], PROBE_WITHIN_MS, 4096)
        .await
        .ok()
        .filter(|ran| ran.code == Some(0))
        .and_then(|ran| ran.said.lines().next().map(|line| line.trim().to_owned()))
        .filter(|path| path.starts_with('/'));
    shared.node.replace(found.clone());
    found
}

fn offered_as(ready: &mozaic_agent::ProviderReady) -> bool {
    mozaic_reactor::query(AGENT, &Providers {})
        .ok()
        .and_then(|offered| {
            offered
                .into_iter()
                .find(|provider| provider.provider == ready.provider.provider)
        })
        .is_some_and(|provider| provider == ready.provider)
}

pub async fn ensure_listed(shared: &Rc<Shared>) -> Option<Vec<Sandbox>> {
    if let Some(sandboxes) = listed() {
        return Some(sandboxes);
    }
    list(Rc::clone(shared)).await;
    listed()
}

async fn offer(shared: &Rc<Shared>, name: &str, cause: &str) -> Result<(), String> {
    let Some(sandboxes) = ensure_listed(shared).await else {
        return Err(listed_state()
            .failed
            .unwrap_or_else(|| "ds9 couldn't list your sandboxes".to_owned()));
    };
    let Some(sandbox) = pick(&sandboxes, name).cloned() else {
        return Err(format!("{name} isn't one of your sandboxes"));
    };
    if sandbox.agent != CLAUDE {
        return Err(format!("{name} was made for {}, not Claude", sandbox.agent));
    }
    if node_path(shared).await.is_none() {
        return Err(NO_NODE.to_owned());
    }
    refresh_state(shared, name, &boxes::state_file(&sandbox))?;
    ready(shared, &sandbox, Some(cause))
}

fn ready(shared: &Shared, sandbox: &Sandbox, cause: Option<&str>) -> Result<(), String> {
    let (cache, data) = (
        folder("MOZAIC_EXTENSION_CACHE")?,
        folder("MOZAIC_EXTENSION_DATA")?,
    );
    link::ensure(&cache, shared.attempt())?;
    let folders = Folders {
        cache: &cache,
        data: &data,
    };
    let ready = provider::ready(sandbox, &folders, &settings());
    changed(&sandbox.name, ProviderState::Ready, None, cause);
    if !offered_as(&ready) {
        mozaic_reactor::emit(AGENT, &ready, cause)?;
    }
    Ok(())
}

pub fn reoffer(shared: &Shared, name: &str) {
    let offered = mozaic_reactor::query(AGENT, &Providers {})
        .unwrap_or_default()
        .iter()
        .any(|provider| provider.provider == provider_id(name));
    let Some(sandbox) = listed().and_then(|sandboxes| pick(&sandboxes, name).cloned()) else {
        return;
    };
    if offered && let Err(reason) = ready(shared, &sandbox, None) {
        eprintln!("couldn't offer {name} again: {reason}");
    }
}

fn later<R: Request<Reply = WitResult<T, String>>, T: serde::Serialize + 'static>(
    id: String,
    within: Duration,
    work: impl Future<Output = Result<T, String>> + 'static,
) -> Answer<WitResult<T, String>> {
    mozaic_reactor::spawn(async move {
        let done = WitResult::from(work.await);
        if let Err(reason) = mozaic_reactor::reply::<R>(&id, &done) {
            eprintln!("couldn't answer {id}: {reason}");
        }
    });
    Answer::Later(within)
}

fn checked(name: &str) -> Result<(), String> {
    if named(name) {
        Ok(())
    } else {
        Err(format!("“{}” isn't a DS9 sandbox's name", short(name)))
    }
}

pub async fn claude_sandbox(shared: &Rc<Shared>, name: &str) -> Result<Sandbox, String> {
    checked(name)?;
    let sandboxes = ensure_listed(shared)
        .await
        .ok_or("ds9 couldn't list your sandboxes")?;
    let sandbox = pick(&sandboxes, name)
        .cloned()
        .ok_or_else(|| format!("{name} isn't one of your sandboxes"))?;
    if sandbox.agent != CLAUDE {
        return Err(format!(
            "{name} was made for {}, so Claude can't run there",
            sandbox.agent
        ));
    }
    Ok(sandbox)
}

pub async fn choose(terminal: &str, name: &str) -> Result<(), String> {
    let chosen = ChooseProvider {
        provider: provider_id(name),
    };
    match mozaic_reactor::request(terminal, &chosen).await? {
        WitResult::Ok { .. } => Ok(()),
        WitResult::Err { value } => Err(value),
    }
}

async fn use_sandbox(shared: Rc<Shared>, terminal: String, name: String) -> Result<(), String> {
    claude_sandbox(&shared, &name).await?;
    choose(&terminal, &name).await
}

pub fn new_panel(shared: &Shared) -> String {
    format!("panel:ds9-{:x}-{}", now_ms(), shared.attempt())
}

async fn open_in(shared: Rc<Shared>, name: String) -> Result<(), String> {
    claude_sandbox(&shared, &name).await?;
    let workspace = mozaic_reactor::query(POOL, &Opened {})?
        .ok_or("Open a workspace first, so the terminal has somewhere to go")?;
    let panel = new_panel(&shared);
    choose(&panel, &name).await?;
    let adding = AddPanel {
        workspace,
        panel,
        kind: TERMINAL.to_owned(),
    };
    match mozaic_reactor::request(POOL, &adding).await? {
        WitResult::Ok { .. } => Ok(()),
        WitResult::Err { value } => Err(value),
    }
}

async fn act(shared: Rc<Shared>, verb: &'static str, name: String) -> Result<(), String> {
    checked(&name)?;
    let sandboxes = ensure_listed(&shared)
        .await
        .ok_or("ds9 couldn't list your sandboxes")?;
    let sandbox = pick(&sandboxes, &name)
        .cloned()
        .ok_or_else(|| format!("{name} isn't one of your sandboxes"))?;
    let side = format!("--{}", side_word(sandbox.side));
    let ds9 = settings().ds9_command;
    let ran = run(
        &ds9,
        &[verb, &name, &side, "--json"],
        ACT_WITHIN_MS,
        MOST_SAID,
    )
    .await;
    list(Rc::clone(&shared)).await;
    let ran = ran?;
    if ran.code == Some(0) {
        Ok(())
    } else {
        Err(format!("ds9 couldn't {verb} {name}: {}", refusal(&ran)))
    }
}

fn picks(stream: &str) -> Vec<Entry> {
    let in_use = mozaic_reactor::query(stream, &StreamProvider {}).unwrap_or_default();
    let sandboxes = mozaic_reactor::query(PACKAGE, &Sandboxes {}).unwrap_or_default();
    let mut seen = HashSet::new();
    sandboxes
        .iter()
        .filter(|sandbox| sandbox.agent == CLAUDE && seen.insert(sandbox.name.clone()))
        .map(|sandbox| Entry {
            label: sandbox.name.clone(),
            description: Some(format!("{} · {}", side_label(sandbox.side), sandbox.state)),
            current: in_use == provider_id(&sandbox.name),
            does: Does::Request(Sent {
                request: "use-sandbox".to_owned(),
                payload: json!({ "name": sandbox.name }).to_string(),
            }),
            fold: None,
        })
        .collect()
}

impl Ds9 {
    fn seed(&self) {
        let Ok(in_use) = mozaic_reactor::query(PACKAGE, &InUse {}) else {
            return;
        };
        let mut using = self.shared.using.borrow_mut();
        for used in in_use {
            using.insert(used.terminal, (used.sandbox, used.working));
        }
    }

    fn working(&self, terminal: &str, working: bool, cause: &str) -> Result<(), String> {
        let mut using = self.shared.using.borrow_mut();
        let Some((_, was)) = using.get_mut(terminal) else {
            return Ok(());
        };
        if *was == working {
            return Ok(());
        }
        *was = working;
        let fact = TerminalWorking {
            terminal: terminal.to_owned(),
            working,
        };
        mozaic_reactor::emit(PACKAGE, &fact, Some(cause))
    }

    fn left(&self, terminal: &str, cause: &str) -> Result<(), String> {
        let Some((sandbox, _)) = self.shared.using.borrow_mut().remove(terminal) else {
            return Ok(());
        };
        forget_status(&self.shared, &sandbox);
        let fact = SandboxLeft {
            terminal: terminal.to_owned(),
        };
        mozaic_reactor::emit(PACKAGE, &fact, Some(cause))
    }
}

impl Restarted for Ds9 {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        self.seed();
        watch_statuses(&self.shared);
        make::resume(&self.shared);
        moving::resume(&self.shared);
        let sections = mozaic_reactor::query(POOL, &Layout {})
            .ok()
            .and_then(|layout| layout.sections);
        self.shared
            .open
            .set(sections.is_some_and(|sections| sections.contains(&app_key())));
        let shared = Rc::clone(&self.shared);
        mozaic_reactor::spawn(async move {
            list(Rc::clone(&shared)).await;
            schedule(&shared);
        });
        Ok(())
    }
}

impl Reactor for Ds9 {
    fn provider_wanted(&mut self, event: Event<ProviderWanted>) -> Result<(), String> {
        let wanted = mozaic_reactor::query(&event.payload.strm, &StreamProvider {})?;
        let Some(rest) = wanted.strip_prefix(boxes::PROVIDER_PREFIX) else {
            return Ok(());
        };
        let Some(name) = sandbox_of(&wanted).map(str::to_owned) else {
            eprintln!(
                "a terminal wants a sandbox whose name isn't DS9's ({} characters)",
                rest.len()
            );
            return Ok(());
        };
        if !self.shared.offering.borrow_mut().insert(name.clone()) {
            return Ok(());
        }
        if status_of(&provider_id(&name))
            .is_none_or(|(state, _)| state == ProviderState::Unavailable)
        {
            changed(&name, ProviderState::Preparing, None, Some(&event.id));
        }
        let shared = Rc::clone(&self.shared);
        mozaic_reactor::spawn(async move {
            if let Err(reason) = offer(&shared, &name, &event.id).await {
                unavailable(&name, reason, Some(&event.id));
            }
            shared.offering.borrow_mut().remove(&name);
        });
        Ok(())
    }

    fn session_started(&mut self, event: Event<SessionStarted>) -> Result<(), String> {
        let Some(name) = sandbox_of(&event.payload.provider).map(str::to_owned) else {
            return self.left(&event.stream, &event.id);
        };
        let same = self
            .shared
            .using
            .borrow()
            .get(&event.stream)
            .is_some_and(|(sandbox, _)| sandbox == &name);
        if !same {
            self.shared
                .using
                .borrow_mut()
                .insert(event.stream.clone(), (name.clone(), false));
            let fact = SandboxUsed {
                terminal: event.stream.clone(),
                sandbox: name,
            };
            mozaic_reactor::emit(PACKAGE, &fact, Some(&event.id))?;
        }
        schedule(&self.shared);
        Ok(())
    }

    fn session_ended(&mut self, event: Event<SessionEnded>) -> Result<(), String> {
        self.left(&event.stream, &event.id)?;
        moving::start_planned(&self.shared);
        Ok(())
    }

    fn session_failed(&mut self, event: Event<SessionFailed>) -> Result<(), String> {
        let Some(name) = sandbox_of(&event.payload.provider) else {
            return Ok(());
        };
        forget_status(&self.shared, name);
        let fact = SandboxFailed {
            sandbox: name.to_owned(),
            terminal: event.stream.clone(),
            reason: short(&event.payload.reason),
        };
        mozaic_reactor::emit(PACKAGE, &fact, Some(&event.id))?;
        self.left(&event.stream, &event.id)?;
        moving::start_planned(&self.shared);
        Ok(())
    }

    fn turn_started(&mut self, event: Event<TurnStarted>) -> Result<(), String> {
        self.working(&event.stream, true, &event.id)
    }

    fn turn_finished(&mut self, event: Event<TurnFinished>) -> Result<(), String> {
        self.working(&event.stream, false, &event.id)?;
        moving::start_planned(&self.shared);
        Ok(())
    }

    fn turn_interrupted(&mut self, event: Event<TurnInterrupted>) -> Result<(), String> {
        self.working(&event.stream, false, &event.id)?;
        moving::start_planned(&self.shared);
        Ok(())
    }

    fn sections_arranged(&mut self, event: Event<SectionsArranged>) -> Result<(), String> {
        if event.stream != POOL {
            return Ok(());
        }
        let open = event
            .payload
            .sections
            .is_some_and(|sections| sections.contains(&app_key()));
        let opened = open && !self.shared.open.get();
        self.shared.open.set(open);
        if opened {
            let shared = Rc::clone(&self.shared);
            mozaic_reactor::spawn(async move {
                list(Rc::clone(&shared)).await;
                schedule(&shared);
            });
        }
        Ok(())
    }

    fn use_sandbox(&mut self, event: Event<UseSandbox>) -> Result<Answer<UseSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<UseSandbox, _>(
            event.id,
            ANSWER_WITHIN,
            use_sandbox(shared, event.stream, event.payload.name),
        ))
    }

    fn open_in_sandbox(
        &mut self,
        event: Event<OpenInSandbox>,
    ) -> Result<Answer<OpenInSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<OpenInSandbox, _>(
            event.id,
            ANSWER_WITHIN,
            open_in(shared, event.payload.name),
        ))
    }

    fn start_sandbox(
        &mut self,
        event: Event<StartSandbox>,
    ) -> Result<Answer<StartSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<StartSandbox, _>(
            event.id,
            ANSWER_WITHIN,
            act(shared, "start", event.payload.name),
        ))
    }

    fn stop_sandbox(
        &mut self,
        event: Event<StopSandbox>,
    ) -> Result<Answer<StopSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<StopSandbox, _>(
            event.id,
            ANSWER_WITHIN,
            act(shared, "stop", event.payload.name),
        ))
    }

    fn refresh(&mut self, event: Event<Refresh>) -> Result<Answer<RefreshReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<Refresh, _>(event.id, ANSWER_WITHIN, async move {
            list(shared).await;
            Ok(())
        }))
    }

    fn sandbox_picks(
        &mut self,
        event: Event<SandboxPicks>,
    ) -> Result<Answer<SandboxPicksReply>, String> {
        Ok(Answer::Now(SandboxPicksReply::Ok {
            value: picks(&event.stream),
        }))
    }

    fn new_sandbox(&mut self, event: Event<NewSandbox>) -> Result<Answer<NewSandboxReply>, String> {
        Ok(Answer::Now(new_sandbox_here(&event.stream).into()))
    }

    fn start_new_sandbox(
        &mut self,
        event: Event<StartNewSandbox>,
    ) -> Result<Answer<StartNewSandboxReply>, String> {
        let StartNewSandbox {
            folder,
            here,
            name,
            side,
            network,
            asked,
        } = event.payload;
        let spec = folder.map(|folder| SandboxSpec {
            folder,
            name,
            side,
            network,
        });
        let shared = Rc::clone(&self.shared);
        Ok(later::<StartNewSandbox, _>(
            event.id,
            ANSWER_WITHIN,
            make::fill_form(shared, event.stream, spec, here, asked),
        ))
    }

    fn make_from_form(
        &mut self,
        event: Event<MakeFromForm>,
    ) -> Result<Answer<MakeFromFormReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<MakeFromForm, _>(
            event.id,
            ANSWER_WITHIN,
            make::from_form(shared, event.stream, event.payload),
        ))
    }

    fn make_sandbox(
        &mut self,
        event: Event<MakeSandbox>,
    ) -> Result<Answer<MakeSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        let id = event.id.clone();
        Ok(later::<MakeSandbox, _>(
            event.id,
            CONFIRM_WITHIN + MAKE_WITHIN,
            make::make(shared, id, event.payload.spec),
        ))
    }

    fn run_in_sandbox(
        &mut self,
        event: Event<RunInSandbox>,
    ) -> Result<Answer<RunInSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        let id = event.id.clone();
        Ok(later::<RunInSandbox, _>(
            event.id,
            CONFIRM_WITHIN + ANSWER_WITHIN,
            make::run_in(shared, id, event.payload.work),
        ))
    }

    fn bring_back(&mut self, event: Event<BringBack>) -> Result<Answer<BringBackReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<BringBack, _>(
            event.id,
            BRING_BACK_WITHIN,
            bringing::bring_back(shared, event.payload.name),
        ))
    }

    fn remove_sandbox(
        &mut self,
        event: Event<RemoveSandbox>,
    ) -> Result<Answer<RemoveSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<RemoveSandbox, _>(
            event.id,
            REMOVE_WITHIN,
            bringing::remove(shared, event.payload.name),
        ))
    }

    fn move_sandbox(
        &mut self,
        event: Event<MoveSandbox>,
    ) -> Result<Answer<MoveSandboxReply>, String> {
        let shared = Rc::clone(&self.shared);
        let id = event.id.clone();
        Ok(later::<MoveSandbox, _>(
            event.id,
            CONFIRM_WITHIN + ANSWER_WITHIN,
            moving::move_sandbox(shared, id, event.payload),
        ))
    }

    fn move_from_row(
        &mut self,
        event: Event<MoveFromRow>,
    ) -> Result<Answer<MoveFromRowReply>, String> {
        let shared = Rc::clone(&self.shared);
        let id = event.id.clone();
        Ok(later::<MoveFromRow, _>(
            event.id,
            ANSWER_WITHIN,
            moving::move_from_row(shared, id, event.payload),
        ))
    }

    fn cancel_move(&mut self, event: Event<CancelMove>) -> Result<Answer<CancelMoveReply>, String> {
        let shared = Rc::clone(&self.shared);
        Ok(later::<CancelMove, _>(
            event.id,
            ANSWER_WITHIN,
            moving::cancel(shared, event.payload.name),
        ))
    }

    fn use_copy(&mut self, event: Event<UseCopy>) -> Result<Answer<UseCopyReply>, String> {
        let shared = Rc::clone(&self.shared);
        let UseCopy { name, side } = event.payload;
        Ok(later::<UseCopy, _>(
            event.id,
            ANSWER_WITHIN,
            moving::use_copy(shared, name, side),
        ))
    }
}

fn new_sandbox_here(terminal: &str) -> Result<(), String> {
    let folder = mozaic_reactor::query(terminal, &mozaic_terminal::Cwd {})?
        .ok_or("This terminal hasn't said which folder it's in yet")?;
    make::show_form(&make::spec_of(folder), None, Some(terminal.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_ds9::Side;

    fn running(side: Side) -> Sandbox {
        Sandbox {
            name: "ds9-a".into(),
            side,
            state: "running".into(),
            network: Some("open".into()),
            agent: CLAUDE.into(),
            stops_at: None,
            stops_soon: false,
        }
    }

    #[test]
    fn a_listing_never_overwrites_a_state_file_that_says_moving_or_unclear() {
        let dir = std::env::temp_dir().join(format!("mozaic-ds9-resting-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        let path = dir.join("boxes/ds9-a.json").display().to_string();
        let laptop = running(Side::Laptop);
        let listed = boxes::state_file(&laptop);
        assert!(refresh_at(&path, &listed, 1).unwrap());
        for resting in [
            moves::moving_file(&laptop, Side::Cloud),
            moves::unclear_file(&laptop, Side::Cloud),
        ] {
            link::write_file(&path, &resting, 2).unwrap();
            assert!(!refresh_at(&path, &listed, 3).unwrap());
            assert!(!refresh_at(&path, &boxes::state_file(&running(Side::Cloud)), 4).unwrap());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), resting);
        }
        let arrived = moves::arrived_file(Side::Cloud, Some("open"));
        link::write_file(&path, &arrived, 5).unwrap();
        assert!(refresh_at(&path, &listed, 6).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), listed);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
