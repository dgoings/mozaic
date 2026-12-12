use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use mozaic_file::{FileOpened, FilePreviewed, Path as FilePath};
use mozaic_reactor::{Command, Process, Restarted, Watch};
use mozaic_wit_json::{Answer, Event};
use mozaic_workspace::{PanelRemoved, Workspaces};
use serde_json::Value;

use crate::frames::{Framer, frame};
use crate::lsp;
use crate::mozaic_language_servers::{
    Document, DocumentClosed, DocumentOpened, Problem, ProblemsPublished, Reactor, Reported,
    Restart, RestartReply, Server, ServerMissing, ServerStarted, ServerStopped, ServersLost,
    Settings, Start, StartReply, Stop, StopReply, StoppedWhy,
};
use crate::servers::{self, Entry};

const STREAM: &str = crate::mozaic_language_servers::PACKAGE;
const WORKSPACES: &str = mozaic_workspace::PACKAGE;
const FILE_PANEL: &str = mozaic_file::PACKAGE;
const LOGIN_SHELL: &str = "/bin/zsh";
const INITIALIZE: i64 = 1;
const IDLE_CHECK_MS: u32 = 30_000;
const ADOPT_AFTER_MS: u32 = 3_000;
const KILL_AFTER_MS: u32 = 1_500;

struct Wanted {
    entry: Entry,
    server: Server,
}

struct Live {
    process: Process,
    next_id: i64,
}

struct Open {
    server: String,
    language_id: String,
    version: i64,
    sent: bool,
    watch: Watch,
}

#[derive(Default)]
struct Hub {
    live: HashMap<String, Live>,
    used: HashMap<String, u64>,
    wanted: HashMap<String, Wanted>,
    documents: HashMap<String, Open>,
    panels: HashMap<String, String>,
    published: HashMap<String, Vec<Problem>>,
    said_missing: HashSet<String>,
    held_off: HashSet<String>,
}

type Shared = Rc<RefCell<Hub>>;

#[derive(Default)]
pub struct Keeper {
    hub: Shared,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

fn settings() -> Settings {
    mozaic_reactor::settings_or(Settings::defaults)
}

fn say<F: mozaic_wit_json::Fact>(fact: &F) {
    if let Err(reason) = mozaic_reactor::emit(STREAM, fact, None) {
        eprintln!("couldn't record a fact: {reason}");
    }
}

fn send(process: Process, message: &Value) {
    process.write(&frame(message));
}

impl Restarted for Keeper {
    fn restarted(&mut self, reason: &str) -> Result<(), String> {
        say(&ServersLost {
            reason: reason.to_owned(),
        });
        mozaic_reactor::spawn(follow_idle(Rc::clone(&self.hub)));
        mozaic_reactor::spawn(adopt_panels(Rc::clone(&self.hub)));
        Ok(())
    }
}

impl Keeper {
    fn opened(&self, panel: String, path: String) {
        track(&self.hub, panel, path);
    }
}

impl Reactor for Keeper {
    fn file_opened(&mut self, event: Event<FileOpened>) -> Result<(), String> {
        self.opened(event.stream, event.payload.file.path);
        Ok(())
    }

    fn file_previewed(&mut self, event: Event<FilePreviewed>) -> Result<(), String> {
        self.opened(event.stream, event.payload.file.path);
        Ok(())
    }

    fn panel_removed(&mut self, event: Event<PanelRemoved>) -> Result<(), String> {
        let released = self.hub.borrow_mut().panels.remove(&event.payload.panel);
        if let Some(path) = released {
            release(&self.hub, &path);
        }
        Ok(())
    }

    fn restart(&mut self, event: Event<Restart>) -> Result<Answer<RestartReply>, String> {
        restart(&self.hub, &event.payload.server);
        Ok(Answer::Now(RestartReply::from(Ok(()))))
    }

    fn stop(&mut self, event: Event<Stop>) -> Result<Answer<StopReply>, String> {
        let key = event.payload.server;
        self.hub.borrow_mut().held_off.insert(key.clone());
        stop_server(&self.hub, &key, StoppedWhy::You);
        Ok(Answer::Now(StopReply::from(Ok(()))))
    }

    fn start(&mut self, event: Event<Start>) -> Result<Answer<StartReply>, String> {
        let key = event.payload.server;
        self.hub.borrow_mut().held_off.remove(&key);
        mozaic_reactor::spawn(ensure_started(Rc::clone(&self.hub), key));
        Ok(Answer::Now(StartReply::from(Ok(()))))
    }
}

fn track(hub: &Shared, panel: String, path: String) {
    let settings = settings();
    if !settings.enabled {
        return;
    }
    let released = {
        let mut held = hub.borrow_mut();
        if held.panels.get(&panel) == Some(&path) {
            return;
        }
        held.panels.insert(panel, path.clone())
    };
    if let Some(old) = released {
        release(hub, &old);
    }
    let entries = servers::parse(&settings.servers);
    let Some(entry) = servers::for_path(&entries, &path).cloned() else {
        return;
    };
    mozaic_reactor::spawn(open_document(
        Rc::clone(hub),
        path,
        entry,
        settings.idle_minutes,
    ));
}

fn release(hub: &Shared, path: &str) {
    let held = hub.borrow().panels.values().any(|shown| shown == path);
    if !held {
        close_document(hub, path);
    }
}

fn close_document(hub: &Shared, path: &str) {
    let closed = {
        let mut held = hub.borrow_mut();
        let Some(open) = held.documents.remove(path) else {
            return;
        };
        open.watch.stop();
        held.published.remove(path);
        if open.sent
            && let Some(live) = held.live.get(&open.server)
        {
            send(live.process, &lsp::did_close(path));
        }
        open
    };
    drop(closed);
    say(&DocumentClosed {
        path: path.to_owned(),
    });
}

fn folder_of(path: &str) -> String {
    let folders = mozaic_reactor::query(WORKSPACES, &Workspaces {})
        .unwrap_or_default()
        .into_iter()
        .flat_map(|workspace| workspace.folders)
        .collect::<Vec<_>>();
    servers::folder_for(path, &folders, |folder| {
        Path::new(folder).join(".git").exists()
    })
}

async fn open_document(hub: Shared, path: String, entry: Entry, idle_minutes: u32) {
    let folder = folder_of(&path);
    let key = entry.key(&folder);
    let server = Server {
        key: key.clone(),
        language: entry.language.clone(),
        command: entry.command.clone(),
        folder,
        idle_minutes,
    };
    {
        let mut held = hub.borrow_mut();
        if !held.panels.values().any(|shown| *shown == path) {
            return;
        }
        let open = Open {
            server: key.clone(),
            language_id: servers::language_id(&entry, &path),
            version: 0,
            sent: false,
            watch: Watch::start(&path),
        };
        if let Some(before) = held.documents.insert(path.clone(), open) {
            before.watch.stop();
        }
        held.wanted.insert(key.clone(), Wanted { entry, server });
    }
    say(&DocumentOpened {
        document: Document {
            path: path.clone(),
            server: key.clone(),
        },
    });
    mozaic_reactor::spawn(follow_file(Rc::clone(&hub), path));
    ensure_started(hub, key).await;
}

async fn follow_file(hub: Shared, path: String) {
    let Some(watch) = hub.borrow().documents.get(&path).map(|open| open.watch) else {
        return;
    };
    while watch.changed().await {
        let current = hub.borrow().documents.get(&path).map(|open| open.watch);
        if current != Some(watch) {
            return;
        }
        file_changed(&hub, &path).await;
    }
}

async fn file_changed(hub: &Shared, path: &str) {
    let Some(key) = hub
        .borrow()
        .documents
        .get(path)
        .map(|open| open.server.clone())
    else {
        return;
    };
    if hub.borrow().held_off.contains(&key) {
        return;
    }
    if !hub.borrow().live.contains_key(&key) {
        ensure_started(Rc::clone(hub), key).await;
        return;
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let mut held = hub.borrow_mut();
    let Some(open) = held.documents.get_mut(path) else {
        return;
    };
    let wrote = open.sent;
    if wrote {
        open.version += 1;
    }
    let version = open.version;
    held.used.insert(key.clone(), now());
    if wrote && let Some(live) = held.live.get(&key) {
        send(live.process, &lsp::did_change(path, version, &text));
        send(live.process, &lsp::did_save(path));
    }
}

fn login_shell(script: &str, words: &[&str], folder: &str) -> Command {
    let mut command = Command::new(
        LOGIN_SHELL,
        &[&["-lc", script, "server"][..], words].concat(),
        folder,
    );
    command.env = ["HOME", "USER", "LANG"]
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?)))
        .collect();
    command
}

async fn command_found(wanted: &Wanted) -> bool {
    let check = login_shell(
        "command -v \"$1\" >/dev/null",
        &[&wanted.entry.command],
        &wanted.server.folder,
    );
    Process::run(&check).await.succeeded()
}

async fn ensure_started(hub: Shared, key: String) {
    {
        let held = hub.borrow();
        if held.live.contains_key(&key) || held.held_off.contains(&key) {
            return;
        }
    }
    let Some(wanted) = hub.borrow_mut().wanted.remove(&key) else {
        return;
    };
    let found = command_found(&wanted).await;
    let program = wanted.entry.program().to_owned();
    let mut held = hub.borrow_mut();
    let server = wanted.server.clone();
    held.wanted.insert(key.clone(), wanted);
    if held.live.contains_key(&key) {
        return;
    }
    if !found {
        if held.said_missing.insert(key) {
            let install = servers::install_line(&program).map(str::to_owned);
            drop(held);
            say(&ServerMissing { server, install });
        }
        return;
    }
    let Some(wanted) = held.wanted.get(&key) else {
        return;
    };
    let args: Vec<&str> = wanted.entry.args.iter().map(String::as_str).collect();
    let words: Vec<&str> = std::iter::once(wanted.entry.command.as_str())
        .chain(args)
        .collect();
    let command = login_shell("exec \"$@\"", &words, &server.folder);
    let process = Process::start(&command);
    held.said_missing.remove(&key);
    held.live.insert(
        key.clone(),
        Live {
            process,
            next_id: INITIALIZE + 1,
        },
    );
    held.used.insert(key.clone(), now());
    send(process, &lsp::initialize(INITIALIZE, &server.folder));
    drop(held);
    say(&ServerStarted { server });
    mozaic_reactor::spawn(read_server(hub, key, process));
}

async fn read_server(hub: Shared, key: String, process: Process) {
    let mut framer = Framer::default();
    while let Some(chunk) = process.read().await {
        for message in framer.push(&chunk) {
            heard(&hub, &key, process, &message);
        }
    }
    process.exited().await;
    ended(&hub, &key, process);
}

fn heard(hub: &Shared, key: &str, process: Process, message: &Value) {
    match (message["method"].as_str(), message.get("id")) {
        (Some(method), Some(id)) => send(
            process,
            &lsp::result(id, lsp::answer_to_server(method, &message["params"])),
        ),
        (Some("textDocument/publishDiagnostics"), None) => published(hub, &message["params"]),
        (Some(_), None) => {}
        (None, Some(id)) if id.as_i64() == Some(INITIALIZE) => ready(hub, key, process),
        (None, _) => {}
    }
}

fn ready(hub: &Shared, key: &str, process: Process) {
    let mut held = hub.borrow_mut();
    if held.live.get(key).map(|live| live.process) != Some(process) {
        return;
    }
    send(process, &lsp::initialized());
    for (path, open) in held
        .documents
        .iter_mut()
        .filter(|(_, open)| open.server == key)
    {
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        open.version += 1;
        open.sent = true;
        send(
            process,
            &lsp::did_open(path, &open.language_id, open.version, &text),
        );
    }
}

fn published(hub: &Shared, params: &Value) {
    let Some((path, problems)) = lsp::published(params) else {
        return;
    };
    {
        let mut held = hub.borrow_mut();
        if !held.documents.contains_key(&path) {
            return;
        }
        let before = held.published.get(&path).map_or(&[][..], Vec::as_slice);
        if before == problems.as_slice() {
            return;
        }
        if problems.is_empty() {
            held.published.remove(&path);
        } else {
            held.published.insert(path.clone(), problems.clone());
        }
    }
    say(&ProblemsPublished {
        reported: Reported { path, problems },
    });
}

fn ended(hub: &Shared, key: &str, process: Process) {
    {
        let mut held = hub.borrow_mut();
        if held.live.get(key).map(|live| live.process) != Some(process) {
            return;
        }
        held.live.remove(key);
        held.used.remove(key);
        forget_documents_sent(&mut held, key);
    }
    say(&ServerStopped {
        key: key.to_owned(),
        why: StoppedWhy::Exited,
    });
}

fn forget_documents_sent(held: &mut Hub, key: &str) {
    let paths: Vec<String> = held
        .documents
        .iter_mut()
        .filter(|(_, open)| open.server == key)
        .map(|(path, open)| {
            open.sent = false;
            path.clone()
        })
        .collect();
    for path in paths {
        held.published.remove(&path);
    }
}

fn stop_server(hub: &Shared, key: &str, why: StoppedWhy) {
    let process = {
        let mut held = hub.borrow_mut();
        let Some(live) = held.live.remove(key) else {
            return;
        };
        held.used.remove(key);
        forget_documents_sent(&mut held, key);
        send(
            live.process,
            &lsp::request(live.next_id, "shutdown", Value::Null),
        );
        send(live.process, &lsp::notification("exit", Value::Null));
        live.process
    };
    say(&ServerStopped {
        key: key.to_owned(),
        why,
    });
    mozaic_reactor::spawn(async move {
        mozaic_reactor::sleep(KILL_AFTER_MS).await;
        process.kill();
    });
}

fn restart(hub: &Shared, key: &str) {
    let panels: Vec<(String, String)> = {
        let mut held = hub.borrow_mut();
        held.held_off.remove(key);
        held.said_missing.remove(key);
        let served: HashSet<&String> = held
            .documents
            .iter()
            .filter(|(_, open)| open.server == key)
            .map(|(path, _)| path)
            .collect();
        held.panels
            .iter()
            .filter(|(_, path)| served.contains(path))
            .map(|(panel, path)| (panel.clone(), path.clone()))
            .collect()
    };
    stop_server(hub, key, StoppedWhy::You);
    for (panel, path) in panels {
        hub.borrow_mut().panels.remove(&panel);
        close_document(hub, &path);
        track(hub, panel, path);
    }
}

async fn follow_idle(hub: Shared) {
    loop {
        mozaic_reactor::sleep(IDLE_CHECK_MS).await;
        let minutes = settings().idle_minutes;
        let stale = refreshed(&mut hub.borrow_mut(), now(), minutes);
        for key in stale {
            stop_server(&hub, &key, StoppedWhy::Idle);
        }
    }
}

fn refreshed(held: &mut Hub, now: u64, idle_minutes: u32) -> Vec<String> {
    let serving: HashSet<String> = held
        .documents
        .values()
        .map(|open| open.server.clone())
        .collect();
    held.wanted
        .retain(|key, _| serving.contains(key) || held.live.contains_key(key));
    held.said_missing.retain(|key| serving.contains(key));
    held.held_off.retain(|key| serving.contains(key));
    servers::stale(&mut held.used, &serving, now, idle_minutes)
}

async fn adopt_panels(hub: Shared) {
    mozaic_reactor::sleep(ADOPT_AFTER_MS).await;
    let Ok(workspaces) = mozaic_reactor::query(WORKSPACES, &Workspaces {}) else {
        return;
    };
    let panels = workspaces
        .into_iter()
        .flat_map(|workspace| workspace.panels)
        .filter(|panel| panel.kind == FILE_PANEL);
    for panel in panels {
        if let Ok(Some(path)) = mozaic_reactor::query(&panel.panel, &FilePath {}) {
            track(&hub, panel.panel, path);
        }
    }
}
