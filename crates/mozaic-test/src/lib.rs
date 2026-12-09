use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};
use mozaic_content::ContentRef;
use mozaic_host::{Asked, Launch, ProcessOutput, Processes, RunningProcess, WantedPanel};
use mozaic_log::Reader;
use mozaic_wit_json::{Fact, Live, Query, Request};
use mozaicd::{Core, Paths, Settings, Wiring};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tempfile::TempDir;

pub const SOURCE: &str = "mozaic:test";
const WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(10);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

type Heard = Arc<Mutex<Vec<(String, String, String)>>>;
type Notified = Arc<Mutex<Vec<(String, String, bool)>>>;
type Shown = Arc<Mutex<Vec<WantedPanel>>>;

pub struct Rig {
    runtime: tokio::runtime::Runtime,
    core: Core,
    reader: Reader,
    scripted: Arc<Scripted>,
    live: Heard,
    notified: Notified,
    shown: Shown,
    settings: String,
    settings_file: PathBuf,
    _dir: TempDir,
}

fn built_root() -> PathBuf {
    std::env::var_os("MOZAIC_BUILT").map_or_else(|| repo().join("target"), PathBuf::from)
}

impl Rig {
    pub fn new(extensions: &[&str]) -> Self {
        Self::with_settings(extensions, "")
    }

    pub fn with_settings(extensions: &[&str], settings: &str) -> Self {
        Self::try_new(extensions, settings)
            .unwrap_or_else(|error| panic!("starting the rig: {error:#}"))
    }

    fn try_new(extensions: &[&str], settings: &str) -> anyhow::Result<Self> {
        let dir = tempfile::tempdir()?;
        let builtins = dir.path().join("builtins");
        std::fs::create_dir_all(&builtins)?;
        for built in extensions {
            let from = built_root().join(built.strip_prefix("target/").unwrap_or(built));
            if !from.join("reactor.wasm").exists() && !from.join("folds.wasm").exists() {
                bail!(
                    "{} isn't built. Run scripts/build-wasm first.",
                    from.display()
                );
            }
            let name = Path::new(built)
                .file_name()
                .context("an extension needs a folder name")?;
            std::os::unix::fs::symlink(&from, builtins.join(name))?;
        }
        Self::open(dir, settings)
    }

    pub fn restarted(self) -> Self {
        let Rig {
            runtime,
            core,
            reader,
            settings,
            _dir: dir,
            ..
        } = self;
        drop(reader);
        drop(core);
        drop(runtime);
        Self::open(dir, &settings).unwrap_or_else(|error| panic!("restarting the rig: {error:#}"))
    }

    fn open(dir: TempDir, text: &str) -> anyhow::Result<Self> {
        let settings = Settings::parse(text, Path::new("settings.toml"))?;
        let builtins = dir.path().join("builtins");
        let mut paths = Paths::under(dir.path(), &repo());
        paths.builtins = builtins;
        paths.compiled = built_root().join("compiled");
        std::fs::create_dir_all(&paths.config)?;
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        let scripted = Arc::new(Scripted::default());
        let live = Heard::default();
        let heard = Arc::clone(&live);
        let notified = Notified::default();
        let posted = Arc::clone(&notified);
        let shown = Shown::default();
        let showing = Arc::clone(&shown);
        let wiring = Wiring {
            emitted: Arc::new(|_| {}),
            live: Arc::new(move |stream, type_name, payload| {
                locked(&heard).push((stream.to_owned(), type_name.to_owned(), payload.to_owned()));
            }),
            notify: Arc::new(move |title, body, bounce| {
                locked(&posted).push((title.to_owned(), body.to_owned(), bounce));
            }),
            show_panel: Arc::new(move |wanted| locked(&showing).push(wanted)),
            save_settings: Arc::new(|_, _| {
                let (answer, reply) = mozaic_reply::channel("settings");
                answer.send(Err(anyhow!("the test rig doesn't save settings")));
                reply
            }),
            processes: Arc::clone(&scripted) as Arc<dyn Processes>,
            answered: HashMap::new(),
        };
        let (core, _) = runtime.block_on(Core::open(&paths, &settings, wiring))?;
        core.set_environment(vec![("PATH".into(), "/usr/bin:/bin".into())]);
        let reader = core.reader()?;
        Ok(Rig {
            runtime,
            core,
            reader,
            scripted,
            live,
            notified,
            shown,
            settings: text.to_owned(),
            settings_file: paths.settings(),
            _dir: dir,
        })
    }

    pub fn change_settings(&mut self, text: &str) {
        std::fs::write(&self.settings_file, text)
            .unwrap_or_else(|error| panic!("writing the settings: {error}"));
        let settings = Settings::parse(text, &self.settings_file)
            .unwrap_or_else(|error| panic!("reading the settings: {error:#}"));
        self.runtime
            .block_on(self.core.apply(&settings))
            .unwrap_or_else(|error| panic!("applying the settings: {error:#}"));
        text.clone_into(&mut self.settings);
    }

    pub fn dir(&self) -> &Path {
        self._dir.path()
    }

    pub fn request<R: Request>(&self, stream: &str, request: &R) -> R::Reply {
        self.request_during(stream, request, || ()).0
    }

    pub fn request_during<R: Request, T>(
        &self,
        stream: &str,
        request: &R,
        during: impl FnOnce() -> T,
    ) -> (R::Reply, T) {
        let asked = Asked {
            stream: stream.to_owned(),
            type_name: R::TYPE.to_owned(),
            payload: serde_json::to_value(request).expect("a request encodes"),
            source: SOURCE.to_owned(),
        };
        let (reply, during) = self
            .runtime
            .block_on(async { tokio::join!(self.core.request(asked), async { during() }) });
        let reply =
            reply.unwrap_or_else(|error| panic!("`{}` wasn't answered: {error:#}", R::TYPE));
        let reply = serde_json::from_str(&reply)
            .unwrap_or_else(|_| panic!("`{}` was answered {reply}", R::TYPE));
        (reply, during)
    }

    pub fn request_then<R: Request, S: Request, T>(
        &self,
        stream: &str,
        request: &R,
        then: impl FnOnce() -> (String, S),
        after: impl FnOnce() -> T,
    ) -> (R::Reply, S::Reply, T) {
        let (reply, (then, after)) = self.runtime.block_on(async {
            tokio::join!(self.core.request(asked::<R>(stream, request)), async {
                let (stream, second) = then();
                let then = self.core.request(asked::<S>(&stream, &second)).await;
                (then, after())
            })
        });
        (answered::<R>(reply), answered::<S>(then), after)
    }

    pub fn log<F: Fact>(&self, stream: &str, fact: &F) {
        let payload = serde_json::to_value(fact).expect("a fact encodes");
        self.runtime
            .block_on(self.core.emit(stream, F::TYPE, &payload))
            .unwrap_or_else(|error| panic!("logging a `{}`: {error:#}", F::TYPE));
    }

    pub fn facts<F: Fact>(&self, stream: &str) -> Vec<F> {
        #[expect(
            clippy::disallowed_methods,
            reason = "a test reads the facts its extension just logged, all at the current version"
        )]
        let rows = self
            .reader
            .after(stream, 0, 100_000)
            .expect("the log reads");
        rows.into_iter()
            .filter(|row| row.type_name == F::TYPE)
            .map(|row| serde_json::from_str(&row.payload).expect("a logged fact decodes"))
            .collect()
    }

    pub fn wait_for<F: Fact>(&self, stream: &str, found: impl Fn(&F) -> bool) -> F {
        until(&format!("a `{}` on {stream}", F::TYPE), || {
            self.facts::<F>(stream).into_iter().find(&found)
        })
    }

    pub fn query<Q: Query>(&self, stream: &str, query: &Q) -> Q::Reply {
        let args = serde_json::to_string(query).expect("a query encodes");
        let answer = self
            .runtime
            .block_on(self.core.ask(stream, Q::TYPE, &args))
            .unwrap_or_else(|error| panic!("asking `{}`: {error:#}", Q::TYPE))
            .unwrap_or_else(|unanswered| panic!("`{}` went unanswered: {unanswered:?}", Q::TYPE));
        serde_json::from_str(&answer).expect("an answer decodes")
    }

    pub fn live<L: Live + DeserializeOwned>(&self, stream: &str) -> Vec<L> {
        locked(&self.live)
            .iter()
            .filter(|(on, type_name, _)| on == stream && type_name == L::TYPE)
            .map(|(_, _, payload)| serde_json::from_str(payload).expect("a live update decodes"))
            .collect()
    }

    pub fn notified(&self) -> Vec<(String, String, bool)> {
        locked(&self.notified).clone()
    }

    pub fn shown_panels(&self) -> Vec<WantedPanel> {
        locked(&self.shown).clone()
    }

    pub fn put(&self, kind: &str, bytes: &[u8]) -> ContentRef {
        self.runtime
            .block_on(async { self.core.content.put(kind, bytes.to_vec()).await })
            .unwrap_or_else(|error| panic!("keeping {kind} content: {error:#}"))
    }

    pub fn read(&self, hash: &str) -> String {
        let bytes = self
            .core
            .content
            .reader()
            .and_then(|reader| reader.read(hash, 0, usize::MAX))
            .unwrap_or_else(|error| panic!("reading content {hash}: {error:#}"))
            .unwrap_or_else(|| panic!("content {hash} isn't kept"));
        String::from_utf8_lossy(&bytes).into_owned()
    }

    pub fn spawned(&self) -> Spawned {
        self.scripted.next()
    }

    pub fn spawned_within(&self, wait: Duration) -> Option<Spawned> {
        self.scripted.next_within(wait)
    }
}

fn asked<R: Request>(stream: &str, request: &R) -> Asked {
    Asked {
        stream: stream.to_owned(),
        type_name: R::TYPE.to_owned(),
        payload: serde_json::to_value(request).expect("a request encodes"),
        source: SOURCE.to_owned(),
    }
}

fn answered<R: Request>(reply: anyhow::Result<String>) -> R::Reply {
    let reply = reply.unwrap_or_else(|error| panic!("`{}` wasn't answered: {error:#}", R::TYPE));
    serde_json::from_str(&reply).unwrap_or_else(|_| panic!("`{}` was answered {reply}", R::TYPE))
}

pub fn until<T>(what: &str, found: impl FnMut() -> Option<T>) -> T {
    until_within(WAIT, what, found)
}

pub fn until_within<T>(wait: Duration, what: &str, mut found: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + wait;
    loop {
        if let Some(value) = found() {
            return value;
        }
        assert!(
            Instant::now() < deadline,
            "no {what} within {} s",
            wait.as_secs()
        );
        std::thread::sleep(POLL);
    }
}

#[derive(Default)]
struct Scripted {
    started: Mutex<VecDeque<Spawned>>,
    arrived: Condvar,
}

impl Scripted {
    fn next(&self) -> Spawned {
        self.next_within(WAIT)
            .expect("no process was started within 10 s")
    }

    fn next_within(&self, wait: Duration) -> Option<Spawned> {
        let started = locked(&self.started);
        let (mut started, _) = self
            .arrived
            .wait_timeout_while(started, wait, |started| started.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        started.pop_front()
    }
}

impl Processes for Scripted {
    fn start(
        &self,
        launch: Launch,
        output: ProcessOutput,
    ) -> anyhow::Result<Box<dyn RunningProcess>> {
        let (writes, written) = mpsc::channel();
        let killed = Arc::new(AtomicBool::new(false));
        locked(&self.started).push_back(Spawned {
            program: launch.program,
            args: launch.args,
            cwd: launch.cwd,
            env: launch.env,
            written: Mutex::new(Lines {
                from: written,
                pending: Vec::new(),
            }),
            sent: Mutex::new(Vec::new()),
            output,
            killed: Arc::clone(&killed),
        });
        self.arrived.notify_all();
        Ok(Box::new(ScriptedProcess { writes, killed }))
    }
}

struct ScriptedProcess {
    writes: Sender<Vec<u8>>,
    killed: Arc<AtomicBool>,
}

impl RunningProcess for ScriptedProcess {
    fn write(&mut self, bytes: &[u8]) {
        drop(self.writes.send(bytes.to_vec()));
    }

    fn kill(&mut self) {
        self.killed.store(true, Ordering::SeqCst);
    }
}

struct Lines {
    from: Receiver<Vec<u8>>,
    pending: Vec<u8>,
}

impl Lines {
    fn next(&mut self, wait: Duration) -> Option<String> {
        let deadline = Instant::now() + wait;
        loop {
            if let Some(end) = self.pending.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.pending.drain(..=end).collect();
                return Some(String::from_utf8_lossy(&line[..end]).into_owned());
            }
            match self
                .from
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            {
                Ok(bytes) => self.pending.extend(bytes),
                Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => return None,
            }
        }
    }
}

pub struct Spawned {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub env: Vec<(String, String)>,
    written: Mutex<Lines>,
    sent: Mutex<Vec<Value>>,
    output: ProcessOutput,
    killed: Arc<AtomicBool>,
}

impl Spawned {
    pub fn send_line(&self, line: &str) {
        self.output.output(format!("{line}\n").into_bytes());
    }

    pub fn next_line(&self) -> String {
        locked(&self.written)
            .next(WAIT)
            .expect("the process was written nothing within 10 s")
    }

    pub fn exit(&self, code: Option<i32>) {
        self.output.exited(code);
    }

    pub fn killed(&self) -> bool {
        self.killed.load(Ordering::SeqCst)
    }

    pub fn play(self, transcript: Transcript) -> Player {
        let spawned = Arc::new(self);
        let playing = Arc::clone(&spawned);
        let thread = std::thread::spawn(move || transcript.play(&playing));
        Player {
            spawned,
            thread: Some(thread),
        }
    }
}

pub struct Player {
    spawned: Arc<Spawned>,
    thread: Option<JoinHandle<Result<(), String>>>,
}

impl Player {
    pub fn finished(&mut self) -> Result<(), String> {
        match self.thread.take() {
            Some(thread) => thread
                .join()
                .unwrap_or_else(|_| Err("the player panicked".into())),
            None => Ok(()),
        }
    }

    pub fn process(&self) -> &Spawned {
        &self.spawned
    }

    pub fn sent(&self, method: &str) -> Vec<Value> {
        locked(&self.spawned.sent)
            .iter()
            .filter(|message| message["method"] == method)
            .cloned()
            .collect()
    }

    pub fn replied(&self, id: &Value) -> Option<Value> {
        locked(&self.spawned.sent)
            .iter()
            .find(|message| is_response(message) && message["id"] == *id)
            .cloned()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Line {
    Client(Value),
    Agent(Value),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transcript {
    pub lines: Vec<Line>,
}

fn is_response(message: &Value) -> bool {
    message.get("id").is_some()
        && (message.get("result").is_some() || message.get("error").is_some())
}

impl Transcript {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let lines = text
            .lines()
            .filter(|line| !line.trim().is_empty())
            .enumerate()
            .map(|(index, line)| {
                let mut entry: HashMap<String, Value> = serde_json::from_str(line)
                    .with_context(|| format!("line {} isn't JSON", index + 1))?;
                match (entry.remove("client"), entry.remove("agent")) {
                    (Some(message), None) => Ok(Line::Client(message)),
                    (None, Some(message)) => Ok(Line::Agent(message)),
                    _ => bail!(
                        "line {} needs exactly one of `client` or `agent`",
                        index + 1
                    ),
                }
            })
            .collect::<anyhow::Result<_>>()?;
        Ok(Transcript { lines })
    }

    pub fn load(path: &Path) -> Self {
        let text = std::fs::read_to_string(path)
            .unwrap_or_else(|error| panic!("reading {}: {error}", path.display()));
        Self::parse(&text).unwrap_or_else(|error| panic!("{}: {error:#}", path.display()))
    }

    #[must_use]
    pub fn through(mut self, count: usize) -> Self {
        self.lines.truncate(count);
        self
    }

    pub fn position(&self, found: impl Fn(&Line) -> bool) -> Option<usize> {
        self.lines.iter().position(found)
    }

    fn play(self, process: &Spawned) -> Result<(), String> {
        let mut ids: HashMap<String, Value> = HashMap::new();
        for (index, line) in self.lines.into_iter().enumerate() {
            match line {
                Line::Agent(mut message) => {
                    if is_response(&message)
                        && let Some(live) = ids.get(&message["id"].to_string())
                    {
                        message["id"] = live.clone();
                    }
                    process.send_line(&message.to_string());
                }
                Line::Client(expected) => {
                    let written = locked(&process.written).next(WAIT).ok_or_else(|| {
                        format!(
                            "line {}: the agent sent nothing, expected {expected}",
                            index + 1
                        )
                    })?;
                    let actual: Value = serde_json::from_str(&written)
                        .map_err(|_| format!("line {}: the agent sent {written}", index + 1))?;
                    locked(&process.sent).push(actual.clone());
                    let matches = match expected.get("method") {
                        Some(method) => actual.get("method") == Some(method),
                        None => is_response(&actual) && actual["id"] == expected["id"],
                    };
                    if !matches {
                        return Err(format!(
                            "line {}: expected the agent to send {expected}, but it sent {actual}",
                            index + 1
                        ));
                    }
                    if expected.get("method").is_some()
                        && let Some(id) = expected.get("id")
                    {
                        ids.insert(id.to_string(), actual["id"].clone());
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Line, Transcript};

    #[test]
    fn a_transcript_reads_each_line_as_the_client_or_the_agent_speaking() {
        let transcript = Transcript::parse(
            "{\"client\":{\"id\":\"uuid-1\",\"method\":\"initialize\"}}\n\n{\"agent\":{\"id\":\"uuid-1\",\"result\":{}}}\n",
        )
        .unwrap();
        assert_eq!(
            transcript.lines,
            [
                Line::Client(json!({"id": "uuid-1", "method": "initialize"})),
                Line::Agent(json!({"id": "uuid-1", "result": {}})),
            ]
        );
        assert_eq!(transcript.through(1).lines.len(), 1);
    }

    #[test]
    fn a_line_must_say_who_spoke_once() {
        for line in ["{\"server\":{}}", "{\"client\":{},\"agent\":{}}"] {
            assert_eq!(
                Transcript::parse(line).unwrap_err().to_string(),
                "line 1 needs exactly one of `client` or `agent`"
            );
        }
        assert_eq!(
            Transcript::parse("not json").unwrap_err().to_string(),
            "line 1 isn't JSON"
        );
    }
}
