use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use mozaic_reactor::{Command, FolderWatch, Restarted};
use mozaic_terminal::Cwd;
use mozaic_wit_json::{Answer, Event, Request};

use crate::draw;
use crate::git::{self, Commits};
use crate::index::{self, Index};
use crate::mozaic_memory::{
    Current, Drawn, Forget, ForgetReply, Memories, MemoriesDrawn, MemoriesReply, OpenFolder,
    OpenFolderReply, PACKAGE, Reactor, Recall, RecallReply, Remember, RememberReply, Revise,
    ReviseReply, Revision, Scope, Settings, Written,
};
use crate::store::{self, Header, Place, Revised};

const ANSWER_WITHIN: Duration = Duration::from_secs(60);
const BATCH: usize = 50;
const DRAW_AFTER_MS: u32 = 1_000;

#[derive(Default)]
struct State {
    folder: Option<PathBuf>,
    watch: Option<FolderWatch>,
    generation: u64,
    index: Index,
    drawing: bool,
    drawn: Option<String>,
}

type Shared = Rc<RefCell<State>>;

#[derive(Clone, Default)]
pub struct Keeper {
    state: Shared,
    commits: Commits,
}

struct Caller {
    project: Option<(String, String)>,
    by: String,
}

fn folder_setting() -> Result<PathBuf, String> {
    let chosen = mozaic_reactor::settings_or(Settings::defaults).folder;
    let chosen = chosen.trim();
    if chosen.is_empty() {
        return Err("Settings → Memory → Folder is empty".to_owned());
    }
    let expanded = match chosen.strip_prefix("~/") {
        Some(rest) => {
            let home = std::env::var("HOME").map_err(|_| "HOME isn't set".to_owned())?;
            Path::new(&home).join(rest)
        }
        None => PathBuf::from(chosen),
    };
    if !expanded.is_absolute() {
        return Err(format!("the memory folder {chosen} isn't a full path"));
    }
    Ok(expanded)
}

fn stale(state: &Shared, generation: u64) -> bool {
    state.borrow().generation != generation
}

fn switch(state: &Shared, folder: Option<PathBuf>) {
    let generation = {
        let mut now = state.borrow_mut();
        if let Some(watch) = now.watch.take() {
            watch.stop();
        }
        now.generation += 1;
        now.folder.clone_from(&folder);
        now.index = Index::default();
        now.generation
    };
    if let Some(folder) = folder {
        mozaic_reactor::spawn(indexing(Rc::clone(state), folder, generation));
    }
}

fn current(state: &Shared) -> Result<(PathBuf, u64), String> {
    let wanted = folder_setting()?;
    if state.borrow().folder.as_ref() != Some(&wanted) {
        switch(state, Some(wanted.clone()));
    }
    Ok((wanted, state.borrow().generation))
}

async fn indexing(state: Shared, folder: PathBuf, generation: u64) {
    let found = index::listed(&folder);
    for batch in found.chunks(BATCH) {
        if stale(&state, generation) {
            return;
        }
        {
            let mut now = state.borrow_mut();
            for path in batch {
                now.index.put_file(&folder, path);
            }
        }
        mozaic_reactor::sleep(0).await;
    }
    if stale(&state, generation) {
        return;
    }
    watch(&state, &folder, generation);
    redraw(&state);
}

fn watch(state: &Shared, folder: &Path, generation: u64) {
    let mut now = state.borrow_mut();
    if now.watch.is_some() || now.generation != generation || !folder.is_dir() {
        return;
    }
    let watch = FolderWatch::start(&folder.display().to_string());
    now.watch = Some(watch);
    mozaic_reactor::spawn(watching(
        Rc::clone(state),
        folder.to_owned(),
        generation,
        watch,
    ));
}

async fn watching(state: Shared, folder: PathBuf, generation: u64, watch: FolderWatch) {
    while let Some(changed) = watch.changes().await {
        if stale(&state, generation) {
            return;
        }
        let within = index::reported(&folder, &changed);
        if within.as_ref().is_some_and(|folders| folders.is_empty()) {
            continue;
        }
        let changed = state.borrow_mut().index.rescan(&folder, within.as_ref());
        if changed {
            redraw(&state);
        }
    }
}

fn redraw(state: &Shared) {
    {
        let mut now = state.borrow_mut();
        if now.drawing {
            return;
        }
        now.drawing = true;
    }
    let state = Rc::clone(state);
    mozaic_reactor::spawn(async move {
        mozaic_reactor::sleep(DRAW_AFTER_MS).await;
        if let Err(reason) = draw_now(&state) {
            eprintln!("memory: couldn't draw the list: {reason}");
        }
    });
}

fn draw_now(state: &Shared) -> Result<(), String> {
    let mut now = state.borrow_mut();
    now.drawing = false;
    let Some(folder) = now.folder.clone() else {
        return Ok(());
    };
    let blocks = draw::blocks(&folder, &now.index);
    let bytes = serde_json::to_vec(&blocks).map_err(|error| error.to_string())?;
    let kept = mozaic_reactor::content::put(draw::KIND, &bytes)?;
    if now.drawn.as_deref() == Some(kept.hash.as_str()) {
        return Ok(());
    }
    now.drawn = Some(kept.hash.clone());
    drop(now);
    mozaic_reactor::emit(PACKAGE, &MemoriesDrawn { blocks: kept }, None)
}

async fn caller(stream: &str) -> Caller {
    let cwd = mozaic_reactor::query(stream, &Cwd {}).ok().flatten();
    let root = match cwd {
        Some(cwd) => git::root_of(&cwd).await,
        None => None,
    };
    let provider = mozaic_reactor::query(stream, &mozaic_agent::CurrentSession {})
        .ok()
        .flatten()
        .map_or_else(|| "agent".to_owned(), |session| session.provider);
    Caller {
        project: root.map(|root| {
            let folder = store::project_folder(&root);
            (root, folder)
        }),
        by: format!("{provider} {stream}"),
    }
}

impl Caller {
    fn project(&self) -> Option<&str> {
        self.project.as_ref().map(|(_, folder)| folder.as_str())
    }

    fn may_change(&self, relative: &str) -> Result<(), String> {
        match store::place_of(relative) {
            Some(Place::General) => Ok(()),
            Some(Place::Project(folder)) if Some(folder.as_str()) == self.project() => Ok(()),
            _ => Err(
                "only general memories and those of this terminal's repository can be changed"
                    .to_owned(),
            ),
        }
    }
}

fn answer<R: Request>(id: &str, reply: &R::Reply) {
    if let Err(reason) = mozaic_reactor::reply::<R>(id, reply) {
        eprintln!("memory: couldn't answer {id}: {reason}");
    }
}

fn later<R>(work: impl Future<Output = ()> + 'static) -> Answer<R> {
    mozaic_reactor::spawn(work);
    Answer::Later(ANSWER_WITHIN)
}

impl Keeper {
    fn wrote(&self, folder: &Path, generation: u64, path: &Path, what: String) {
        self.commits.wrote(folder, what);
        if stale(&self.state, generation) {
            return;
        }
        self.state.borrow_mut().index.put_file(folder, path);
        watch(&self.state, folder, generation);
        redraw(&self.state);
    }

    fn forgot(&self, folder: &Path, generation: u64, relative: &str, what: String) {
        self.commits.wrote(folder, what);
        if stale(&self.state, generation) {
            return;
        }
        self.state.borrow_mut().index.remove(relative);
        redraw(&self.state);
    }
}

async fn remembered(keeper: Keeper, event: Event<Remember>) -> Result<Written, String> {
    let title = store::title(&event.payload.title)?;
    let text = store::text(&event.payload.text)?;
    let tags = store::tags(&event.payload.tags);
    let (folder, generation) = current(&keeper.state)?;
    let caller = caller(&event.stream).await;
    let (place, root) = match event.payload.scope {
        Scope::General => (Place::General, None),
        Scope::Project => match &caller.project {
            Some((root, folder)) => (Place::Project(folder.clone()), Some(root.clone())),
            None => {
                return Err(
                    "this terminal isn't in a Git repository, so remember it as general".to_owned(),
                );
            }
        },
    };
    let header = Header {
        title,
        tags,
        updated: store::iso(event.ts),
        by: caller.by,
        root,
    };
    let (path, hash) = store::remember(&folder, &place, &header, &text)?;
    let absolute = folder.join(&path);
    keeper.wrote(
        &folder,
        generation,
        &absolute,
        git::noted("remember", &absolute),
    );
    Ok(Written { path, hash })
}

async fn revised(keeper: Keeper, event: Event<Revise>) -> Result<Revision, String> {
    let text = store::text(&event.payload.text)?;
    let (folder, generation) = current(&keeper.state)?;
    let caller = caller(&event.stream).await;
    let (path, relative) = store::inside(&folder, &event.payload.path)?;
    caller.may_change(&relative)?;
    let by = caller.by;
    match store::revise(
        &path,
        &text,
        &event.payload.base,
        &store::iso(event.ts),
        &by,
    )? {
        Revised::Written(hash) => {
            keeper.wrote(&folder, generation, &path, git::noted("revise", &path));
            Ok(Revision::Revised(Written {
                path: relative,
                hash,
            }))
        }
        Revised::Changed { text, hash } => Ok(Revision::Changed(Current { text, hash })),
    }
}

async fn forgotten(keeper: Keeper, event: Event<Forget>) -> Result<String, String> {
    let (folder, generation) = current(&keeper.state)?;
    let caller = caller(&event.stream).await;
    let (path, relative) = store::inside(&folder, &event.payload.path)?;
    caller.may_change(&relative)?;
    let trashed = store::forget(&folder, &path, &relative)?;
    keeper.forgot(&folder, generation, &relative, git::noted("forget", &path));
    Ok(trashed)
}

impl Restarted for Keeper {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        let drawn = mozaic_reactor::query(PACKAGE, &Drawn {})
            .ok()
            .flatten()
            .map(|content| content.hash);
        self.state.borrow_mut().drawn = drawn;
        match folder_setting() {
            Ok(folder) => switch(&self.state, Some(folder)),
            Err(reason) => {
                eprintln!("memory: {reason}");
                switch(&self.state, None);
            }
        }
        Ok(())
    }
}

impl Reactor for Keeper {
    fn recall(&mut self, event: Event<Recall>) -> Result<Answer<RecallReply>, String> {
        let state = Rc::clone(&self.state);
        let id = event.id.clone();
        Ok(later(async move {
            let found = match current(&state) {
                Ok(_) => {
                    let caller = caller(&event.stream).await;
                    Ok(state.borrow().index.recall(
                        &event.payload.about,
                        event.payload.limit,
                        caller.project(),
                    ))
                }
                Err(value) => Err(value),
            };
            let reply = match found {
                Ok(value) => RecallReply::Ok { value },
                Err(value) => RecallReply::Err { value },
            };
            answer::<Recall>(&id, &reply);
        }))
    }

    fn memories(&mut self, event: Event<Memories>) -> Result<Answer<MemoriesReply>, String> {
        let state = Rc::clone(&self.state);
        let id = event.id.clone();
        Ok(later(async move {
            let found = match current(&state) {
                Ok(_) => {
                    let caller = caller(&event.stream).await;
                    Ok(state
                        .borrow()
                        .index
                        .memories(event.payload.scope, caller.project()))
                }
                Err(value) => Err(value),
            };
            let reply = match found {
                Ok(value) => MemoriesReply::Ok { value },
                Err(value) => MemoriesReply::Err { value },
            };
            answer::<Memories>(&id, &reply);
        }))
    }

    fn remember(&mut self, event: Event<Remember>) -> Result<Answer<RememberReply>, String> {
        let keeper = self.clone();
        let id = event.id.clone();
        Ok(later(async move {
            let reply = match remembered(keeper, event).await {
                Ok(value) => RememberReply::Ok { value },
                Err(value) => RememberReply::Err { value },
            };
            answer::<Remember>(&id, &reply);
        }))
    }

    fn revise(&mut self, event: Event<Revise>) -> Result<Answer<ReviseReply>, String> {
        let keeper = self.clone();
        let id = event.id.clone();
        Ok(later(async move {
            let reply = match revised(keeper, event).await {
                Ok(value) => ReviseReply::Ok { value },
                Err(value) => ReviseReply::Err { value },
            };
            answer::<Revise>(&id, &reply);
        }))
    }

    fn forget(&mut self, event: Event<Forget>) -> Result<Answer<ForgetReply>, String> {
        let keeper = self.clone();
        let id = event.id.clone();
        Ok(later(async move {
            let reply = match forgotten(keeper, event).await {
                Ok(value) => ForgetReply::Ok { value },
                Err(value) => ForgetReply::Err { value },
            };
            answer::<Forget>(&id, &reply);
        }))
    }

    fn open_folder(&mut self, event: Event<OpenFolder>) -> Result<Answer<OpenFolderReply>, String> {
        let state = Rc::clone(&self.state);
        let id = event.id.clone();
        Ok(later(async move {
            let opened = match current(&state) {
                Ok((folder, _)) if folder.is_dir() => {
                    let at = folder.display().to_string();
                    git::ran(&Command::new("/usr/bin/open", &[&at], "/"))
                        .await
                        .map(drop)
                        .map_err(|why| format!("couldn't open the memory folder: {why}"))
                }
                Ok(_) => Err(
                    "the memory folder doesn't exist yet; it's made with the first memory"
                        .to_owned(),
                ),
                Err(value) => Err(value),
            };
            let reply = match opened {
                Ok(()) => OpenFolderReply::Ok { value: () },
                Err(value) => OpenFolderReply::Err { value },
            };
            answer::<OpenFolder>(&id, &reply);
        }))
    }
}
