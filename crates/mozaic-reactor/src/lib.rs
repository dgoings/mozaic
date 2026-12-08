use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::task::{Poll, Waker};
use std::time::Duration;

use futures::executor::{LocalPool, LocalSpawner};
use futures::task::LocalSpawnExt;
use futures::{Stream, StreamExt, future, stream};
use mozaic_wit_json::{Answer, Event, Fact, Live, Query, Request, WitResult};
use serde::Serialize;
use serde::de::DeserializeOwned;

pub mod bindings {
    wit_bindgen::generate!({
        world: "reactor",
        path: "../../wit/reactor.wit",
        pub_export_macro: true,
        export_macro_name: "export_world",
        default_bindings_module: "mozaic_reactor::bindings",
    });
}

pub use bindings::mozaic::reactor::host;
pub use bindings::mozaic::reactor::types::Command;
pub use bindings::{Answer as Answered, Message};

#[derive(Default)]
struct Pipe {
    chunks: VecDeque<Vec<u8>>,
    exited: Option<Option<i32>>,
}

#[derive(Default)]
struct Inbox {
    pipes: HashMap<u32, Pipe>,
    fired: HashSet<u32>,
    changed: HashMap<u32, bool>,
    replies: HashMap<u32, Result<String, String>>,
    waiting: Vec<Waker>,
}

static INBOX: LazyLock<Mutex<Inbox>> = LazyLock::new(Mutex::default);

fn inbox() -> MutexGuard<'static, Inbox> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Runtime {
    pool: RefCell<LocalPool>,
    spawner: LocalSpawner,
}

struct Answering {
    request: String,
    reply: Option<String>,
}

thread_local! {
    static RUNTIME: Runtime = {
        let pool = LocalPool::new();
        let spawner = pool.spawner();
        Runtime { pool: RefCell::new(pool), spawner }
    };
    static ANSWERING: RefCell<Option<Answering>> = const { RefCell::new(None) };
}

pub fn spawn(task: impl Future<Output = ()> + 'static) {
    RUNTIME.with(|runtime| drop(runtime.spawner.spawn_local(task)));
}

pub fn answering(event: &str) {
    let request = Event::parse(event).ok().map(|event| event.id);
    ANSWERING.set(request.map(|request| Answering {
        request,
        reply: None,
    }));
}

fn kept_as_answer(request: &str, reply: &str) -> bool {
    ANSWERING.with_borrow_mut(|answering| match answering {
        Some(answering) if answering.request == request => {
            answering.reply = Some(reply.to_owned());
            true
        }
        _ => false,
    })
}

pub fn settled(
    handled: Result<Option<Answer<String>>, String>,
) -> Result<Option<Answered>, String> {
    let kept = ANSWERING.take().and_then(|answering| answering.reply);
    handled.map(|answer| {
        answer.map(|answer| match (answer, kept) {
            (Answer::Later(_), Some(reply)) => Answered::Now(reply),
            (answer, _) => answered(answer),
        })
    })
}

pub fn deliver(message: Message) {
    let mut inbox = inbox();
    match message {
        Message::Output((process, bytes)) => {
            inbox
                .pipes
                .entry(process)
                .or_default()
                .chunks
                .push_back(bytes);
        }
        Message::Exited((process, code)) => {
            inbox.pipes.entry(process).or_default().exited = Some(code)
        }
        Message::Timer(timer) => {
            inbox.fired.insert(timer);
        }
        Message::Changed(watcher) => {
            if let Some(changed) = inbox.changed.get_mut(&watcher) {
                *changed = true;
            }
        }
        Message::Replied((asked, replied)) => {
            inbox.replies.insert(asked, replied);
        }
        Message::Event(_) | Message::Restarted(_) => {}
    }
    for waker in inbox.waiting.drain(..) {
        waker.wake();
    }
}

pub fn run_until_stalled() {
    RUNTIME.with(|runtime| runtime.pool.borrow_mut().run_until_stalled());
}

pub fn emit<F: Fact>(stream: &str, fact: &F, caused_by: Option<&str>) -> Result<(), String> {
    let payload = serde_json::to_string(fact).map_err(|error| error.to_string())?;
    host::emit(stream, F::TYPE, &payload, caused_by)
}

pub fn record<F: Fact, T>(
    stream: &str,
    caused_by: &str,
    fact: Result<F, String>,
    ok: T,
) -> Result<Answer<WitResult<T, String>>, String> {
    Ok(Answer::Now(match fact {
        Ok(fact) => {
            emit(stream, &fact, Some(caused_by))?;
            WitResult::Ok { value: ok }
        }
        Err(value) => WitResult::Err { value },
    }))
}

pub fn live<L: Live>(stream: &str, update: &L) -> Result<(), String> {
    let payload = serde_json::to_string(update).map_err(|error| error.to_string())?;
    host::live(stream, L::TYPE, &payload)
}

pub fn notify(title: &str, body: &str, bounce: bool) {
    host::notify(title, body, bounce);
}

#[derive(Default)]
pub struct Showing {
    pub key: Option<String>,
    pub beside: Option<String>,
    pub line: Option<u32>,
}

pub fn show_panel<A: Serialize>(
    panel: Option<&str>,
    args: &A,
    showing: Showing,
) -> Result<(), String> {
    let Showing { key, beside, line } = showing;
    host::show_panel(&host::PanelWanted {
        panel: panel.map(str::to_owned),
        args: serde_json::to_string(args).map_err(|error| error.to_string())?,
        key,
        beside,
        line,
    });
    Ok(())
}

pub fn reply<R: Request>(request: &str, reply: &R::Reply) -> Result<(), String> {
    let reply = serde_json::to_string(reply).map_err(|error| error.to_string())?;
    if kept_as_answer(request, &reply) {
        return Ok(());
    }
    host::reply(request, &reply)
}

pub fn query<Q: Query>(stream: &str, args: &Q) -> Result<Q::Reply, String> {
    let args = serde_json::to_string(args).map_err(|error| error.to_string())?;
    let answer = host::query(stream, Q::TYPE, &args)?;
    serde_json::from_str(&answer).map_err(|error| error.to_string())
}

fn reply_to(asked: u32) -> impl Future<Output = Result<String, String>> + Send {
    future::poll_fn(move |cx| {
        let mut inbox = inbox();
        if let Some(replied) = inbox.replies.remove(&asked) {
            return Poll::Ready(replied);
        }
        inbox.waiting.push(cx.waker().clone());
        Poll::Pending
    })
}

pub fn request<R: Request>(
    stream: &str,
    request: &R,
) -> impl Future<Output = Result<R::Reply, String>> + Send + use<R> {
    let asked = serde_json::to_string(request)
        .map(|payload| host::request(stream, R::TYPE, &payload))
        .map_err(|error| error.to_string());
    async move {
        let reply = reply_to(asked?).await?;
        serde_json::from_str(&reply).map_err(|error| error.to_string())
    }
}

fn send_named(
    send: impl FnOnce(&str, &str, &str) -> u32,
    stream: &str,
    type_: &str,
    payload_json: &str,
) -> impl Future<Output = Result<String, String>> + Send {
    reply_to(send(stream, type_, payload_json))
}

pub fn request_named(
    stream: &str,
    type_: &str,
    payload_json: &str,
) -> impl Future<Output = Result<String, String>> + Send {
    send_named(host::request, stream, type_, payload_json)
}

pub fn query_named(stream: &str, name: &str, args_json: &str) -> Result<String, String> {
    host::query(stream, name, args_json)
}

pub fn settings<S: DeserializeOwned>() -> Result<S, String> {
    let settings = host::settings()?;
    serde_json::from_str(&settings).map_err(|error| error.to_string())
}

pub fn settings_or<S: DeserializeOwned>(defaults: fn() -> S) -> S {
    settings().unwrap_or_else(|reason| {
        eprintln!("reading settings: {reason}; using mozaic.toml's");
        defaults()
    })
}

fn field_key(name: &str) -> String {
    let mut parts = name.split('-');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |key, part| {
        let mut letters = part.chars();
        letters.next().map_or(key.clone(), |initial| {
            format!("{key}{}{}", initial.to_uppercase(), letters.as_str())
        })
    })
}

pub fn save_setting<V: Serialize>(key: &[&str], value: &V) -> Result<(), String> {
    let change = host::SettingChange {
        key: key.iter().map(|name| field_key(name)).collect(),
        value: serde_json::to_string(value).map_err(|error| error.to_string())?,
    };
    host::save_settings(&[change])
}

fn answered(answer: Answer<String>) -> Answered {
    match answer {
        Answer::Now(reply) => Answered::Now(reply),
        Answer::Later(within) => Answered::Later(millis(within)),
    }
}

fn millis(duration: Duration) -> u32 {
    u32::try_from(duration.as_millis()).unwrap_or(u32::MAX)
}

pub fn sleep(ms: u32) -> impl Future<Output = ()> + Send {
    let timer = host::set_timer(ms);
    future::poll_fn(move |cx| {
        let mut inbox = inbox();
        if inbox.fired.remove(&timer) {
            return Poll::Ready(());
        }
        inbox.waiting.push(cx.waker().clone());
        Poll::Pending
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch(u32);

impl Watch {
    pub fn start(path: &str) -> Self {
        let watcher = host::watch(path);
        inbox().changed.insert(watcher, false);
        Watch(watcher)
    }

    pub fn stop(self) {
        host::unwatch(self.0);
        let mut inbox = inbox();
        inbox.changed.remove(&self.0);
        for waker in inbox.waiting.drain(..) {
            waker.wake();
        }
    }

    pub fn changed(self) -> impl Future<Output = bool> + Send {
        future::poll_fn(move |cx| {
            let mut inbox = inbox();
            match inbox.changed.get_mut(&self.0) {
                None => Poll::Ready(false),
                Some(changed) if *changed => {
                    *changed = false;
                    Poll::Ready(true)
                }
                Some(_) => {
                    inbox.waiting.push(cx.waker().clone());
                    Poll::Pending
                }
            }
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FolderWatch(u32);

impl FolderWatch {
    pub fn start(folder: &str) -> Self {
        let watcher = host::watch_folder(folder);
        inbox().changed.insert(watcher, false);
        FolderWatch(watcher)
    }

    pub fn stop(self) {
        Watch(self.0).stop();
    }

    pub fn changes(self) -> impl Future<Output = Option<Vec<String>>> + Send {
        let changed = Watch(self.0).changed();
        async move { changed.await.then(|| host::changes(self.0)) }
    }
}

pub trait Restarted {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        Ok(())
    }
}

pub mod content {
    use mozaic_common::ContentRef;
    use mozaic_wit_json::U64;

    use super::host;

    pub fn put(kind: &str, bytes: &[u8]) -> Result<ContentRef, String> {
        let kept = host::put_content(kind, bytes)?;
        Ok(ContentRef {
            hash: kept.hash,
            bytes: U64(kept.bytes),
        })
    }

    pub fn read(content: &ContentRef) -> Result<Vec<u8>, String> {
        host::read_content(&host::ContentRef {
            hash: content.hash.clone(),
            bytes: content.bytes.0,
        })
    }
}

impl Command {
    pub fn new(program: &str, args: &[&str], cwd: &str) -> Self {
        Command {
            program: program.to_owned(),
            args: args.iter().map(|arg| (*arg).to_owned()).collect(),
            cwd: cwd.to_owned(),
            env: Vec::new(),
            terminal: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Output {
    pub code: Option<i32>,
    pub lines: Vec<String>,
}

impl Output {
    pub fn succeeded(&self) -> bool {
        self.code == Some(0)
    }

    pub fn text(&self) -> String {
        self.lines.join("\n")
    }

    pub fn tail(&self, count: usize) -> String {
        let said: Vec<&str> = self
            .lines
            .iter()
            .map(String::as_str)
            .filter(|line| !line.trim().is_empty())
            .collect();
        said[said.len().saturating_sub(count)..].join(" / ")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process(u32);

impl Process {
    pub async fn run(command: &Command) -> Output {
        let process = Process::start(command);
        let lines = process.lines().collect().await;
        let code = process.exited().await;
        Output { code, lines }
    }

    pub fn start(command: &Command) -> Self {
        let process = host::spawn(command);
        inbox().pipes.entry(process).or_default();
        Process(process)
    }

    pub fn write(self, bytes: &[u8]) {
        host::write(self.0, bytes);
    }

    pub fn kill(self) {
        host::kill(self.0);
    }

    pub fn exit_code(self) -> Option<Option<i32>> {
        inbox().pipes.get(&self.0).and_then(|pipe| pipe.exited)
    }

    pub fn exited(self) -> impl Future<Output = Option<i32>> + Send {
        future::poll_fn(move |cx| {
            let mut inbox = inbox();
            if let Some(code) = inbox.pipes.entry(self.0).or_default().exited {
                return Poll::Ready(code);
            }
            inbox.waiting.push(cx.waker().clone());
            Poll::Pending
        })
    }

    pub fn read(self) -> impl Future<Output = Option<Vec<u8>>> + Send {
        future::poll_fn(move |cx| {
            let mut inbox = inbox();
            let pipe = inbox.pipes.entry(self.0).or_default();
            if let Some(chunk) = pipe.chunks.pop_front() {
                return Poll::Ready(Some(chunk));
            }
            if pipe.exited.is_some() {
                return Poll::Ready(None);
            }
            inbox.waiting.push(cx.waker().clone());
            Poll::Pending
        })
    }

    pub fn lines(self) -> impl Stream<Item = String> + Send {
        stream::unfold((self, Vec::new()), |(process, mut buffer)| async move {
            loop {
                if let Some(end) = buffer.iter().position(|byte| *byte == b'\n') {
                    let line: Vec<u8> = buffer.drain(..=end).collect();
                    let text = String::from_utf8_lossy(&line[..end]).into_owned();
                    return Some((text, (process, buffer)));
                }
                match process.read().await {
                    Some(chunk) => buffer.extend(chunk),
                    None if buffer.is_empty() => return None,
                    None => {
                        let text =
                            String::from_utf8_lossy(&std::mem::take(&mut buffer)).into_owned();
                        return Some((text, (process, buffer)));
                    }
                }
            }
        })
    }
}

#[macro_export]
macro_rules! reactor {
    ($state:ty, $($package:ident)::+) => {
        struct MozaicReactor;

        thread_local! {
            static STATE: ::core::cell::RefCell<$state> =
                ::core::cell::RefCell::new(<$state as ::core::default::Default>::default());
        }

        impl $crate::bindings::Guest for MozaicReactor {
            fn handle(
                message: $crate::Message,
            ) -> ::core::result::Result<Option<$crate::Answered>, String> {
                let handled = match message {
                    $crate::Message::Event(event) => {
                        $crate::answering(&event);
                        STATE.with_borrow_mut(|state| $($package)::+::react(state, &event))
                    }
                    $crate::Message::Restarted(reason) => STATE
                        .with_borrow_mut(|state| {
                            <$state as $crate::Restarted>::restarted(state, &reason)
                        })
                        .map(|()| None),
                    other => {
                        $crate::deliver(other);
                        Ok(None)
                    }
                };
                $crate::run_until_stalled();
                $crate::settled(handled)
            }
        }

        $crate::bindings::export_world!(MozaicReactor with_types_in $crate::bindings);
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_setting_is_saved_by_its_wit_name_or_its_json_name() {
        assert_eq!(field_key("top-rail"), "topRail");
        assert_eq!(field_key("topRail"), "topRail");
        assert_eq!(field_key("folders"), "folders");
        assert_eq!(field_key("opens-as-a-tab"), "opensAsATab");
    }

    fn handling(request: &str) {
        let event = serde_json::json!({
            "id": request,
            "seq": 1,
            "ts": 0,
            "stream": "fixture:echo",
            "source": "mozaic:window",
            "causedBy": null,
            "type": "fixture:echo/delayed",
            "version": "0.1.0",
            "payload": {},
        });
        answering(&event.to_string());
    }

    fn later() -> Result<Option<Answer<String>>, String> {
        Ok(Some(Answer::Later(Duration::from_millis(300))))
    }

    #[test]
    fn a_reply_given_while_its_request_is_handled_answers_it_at_once() {
        handling("01A");
        assert!(kept_as_answer("01A", r#""done""#));
        assert!(!kept_as_answer("01B", r#""other""#));
        assert!(matches!(
            settled(later()),
            Ok(Some(Answered::Now(reply))) if reply == r#""done""#
        ));
        assert!(!kept_as_answer("01A", r#""again""#));
    }

    #[test]
    fn a_handler_that_answers_now_or_waits_with_nothing_replied_keeps_its_answer() {
        handling("01A");
        assert!(kept_as_answer("01A", r#""early""#));
        assert!(matches!(
            settled(Ok(Some(Answer::Now(r#""now""#.to_owned())))),
            Ok(Some(Answered::Now(reply))) if reply == r#""now""#
        ));
        handling("01A");
        assert!(matches!(settled(later()), Ok(Some(Answered::Later(300)))));
        assert!(matches!(settled(Err("no".to_owned())), Err(reason) if reason == "no"));
    }

    #[test]
    fn a_request_sent_by_name_goes_with_its_type_and_payload_and_answers_the_raw_reply() {
        let sent = RefCell::new(Vec::new());
        let asked = send_named(
            |stream, type_, payload| {
                sent.borrow_mut()
                    .push([stream, type_, payload].map(str::to_owned));
                7_001
            },
            "mozaic:todo",
            "mozaic:todo/add",
            r#"{"text":"x"}"#,
        );
        assert_eq!(
            *sent.borrow(),
            [["mozaic:todo", "mozaic:todo/add", r#"{"text":"x"}"#].map(str::to_owned)]
        );
        deliver(Message::Replied((
            7_001,
            Ok(r#"{"_tag":"ok","value":"1"}"#.to_owned()),
        )));
        assert_eq!(
            futures::executor::block_on(asked),
            Ok(r#"{"_tag":"ok","value":"1"}"#.to_owned())
        );
    }

    #[test]
    fn a_request_sent_by_name_that_fails_answers_the_reason() {
        let asked = send_named(|_, _, _| 7_002, "s", "t", "{}");
        deliver(Message::Replied((7_002, Err("no such request".to_owned()))));
        assert_eq!(
            futures::executor::block_on(asked),
            Err("no such request".to_owned())
        );
    }

    #[test]
    fn output_tells_what_a_process_said_last() {
        let output = Output {
            code: Some(1),
            lines: ["one", "", "two", "three", "  "]
                .map(str::to_owned)
                .to_vec(),
        };
        assert!(!output.succeeded());
        assert_eq!(output.tail(2), "two / three");
        assert_eq!(output.tail(9), "one / two / three");
        assert_eq!(output.text(), "one\n\ntwo\nthree\n  ");
    }

    #[test]
    fn a_command_runs_in_its_folder_with_nothing_extra() {
        let command = Command::new("git", &["status"], "/repo");
        assert_eq!(
            (command.program.as_str(), command.args, command.cwd.as_str()),
            ("git", vec!["status".to_owned()], "/repo")
        );
        assert!(command.env.is_empty() && command.terminal.is_none());
    }
}
