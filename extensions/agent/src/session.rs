use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::rc::Rc;
use std::time::Instant;

use crate::attaching;
use crate::looking;
use crate::mozaic_agent::{
    AnswerMoved, Ask, AskOption, Attachment, CarryOnPlanned, CarryOnSent, CarryingOn,
    CommandsOffered, ConfigSet, ContentRef, CurrentSession, Excerpt, FileChange, LatestSaid,
    MessageReceived, ModeChanged, OptionsChanged, PermissionAnswered, PermissionAsked, Picture,
    PicturesSent, PlanEntry, PlanUpdated, PromptQueued, Prompted, Provider, QuestionAnswer,
    QuestionAnswered, QuestionAsked, QueuedPrompts, Session as Logged, SessionDown, SessionDownHow,
    SessionEnded, SessionFailed, SessionLive, SessionLost, SessionMeta, SessionRestarted,
    SessionStarted, SessionStopped, SetOption, SetOptionReply, Steered, SubagentBegan,
    SubagentChanged, SubagentCost, SubagentProgressed, SubagentStarted, SubagentState, Subagents,
    TextAdded, TextStreamed, ThoughtHeard, ToolCall, ToolCalled, ToolUpdated, TurnFinished,
    TurnInterrupted, TurnOpened, TurnStarted, TurnStatus, UsageChanged,
};
use crate::places::{Place, gathered, opened_when_finished, places_in};
use crate::skills::offered;
use agent_client_protocol::schema::ProtocolVersion;
use agent_client_protocol::util::MatchDispatch;
use agent_client_protocol::v1::schema::{
    CancelNotification, ClientCapabilities, CloseSessionRequest, ContentBlock,
    CreateElicitationRequest, CreateElicitationResponse, ElicitationAcceptAction,
    ElicitationAction, ElicitationCapabilities, ElicitationContentValue,
    ElicitationFormCapabilities, EnvVariable, ImageContent, InitializeRequest, LoadSessionRequest,
    McpServer, McpServerStdio, NewSessionRequest, RequestPermissionOutcome,
    RequestPermissionRequest, RequestPermissionResponse, ResumeSessionRequest,
    SelectedPermissionOutcome, SessionId, SessionNotification, SetSessionModeRequest,
    SubagentCapabilities,
};
use agent_client_protocol::v1::{ActiveSession, SessionMessage, SessionSetup};
use agent_client_protocol::{
    Agent, Client, ConnectionTo, Dispatch, HandleDispatchFrom, Handled, Lines, Responder,
    UntypedMessage,
};
use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use futures::channel::oneshot;
use futures::future::{self, Either};
use futures::{FutureExt, StreamExt, pin_mut, select_biased};
use mozaic_attention::Clear;
use mozaic_containers::{AdapterCommand, RunAdapter};
use mozaic_file::{OpenAt, Show};
use mozaic_reactor::Process;
use mozaic_wit_json::{Fact, U64, WitResult};
use serde::Serialize;
use serde_json::{Value, json};

use crate::account::{Account, now};
use crate::answers;
use crate::limits::{RATE_LIMIT, readings, refusal};
use crate::memory::{pid_file, pids_folder, wrapped};
use crate::reactor::{
    Command, Nudge, PROVIDERS, Phase, Sender, Shared, TOO_MANY, announce_after, answers_folder,
    carry_on, carry_on_after, home, inside_containers, long_answers_in_panels, mozaic_tools,
    name_opened_panels, open_excerpts, panel_name, quiet_reads, stop_idle_after, tell_gave_way,
    when_shell_moves, workspace_name,
};
use crate::restart::cut_off_reason;
use crate::sessions::short_reason;
use crate::stopping::{Activity, PRESSED_AFTER_MS, idle_reason, idle_stop_in, stops_when_idle};
use crate::tools::{ACTS, READS, instructions, quiet_tools};
use crate::turn::{
    Change, Ended, Field, Murmur, Output, Pending, Run, accepted, allowing, approval,
    asked_questions, changes, closes, config_options, context_note, explain, finished, given,
    last_tool, loads, locations, meta_at, own_tool_title, patched, plan_entries, previewed,
    question_signal, ran_in_terminal, remembered, reported, restored, resumed_mode, resumes,
    said_text, sending_title, session_meta, setting, signal_key, start_mode, steered_text,
    steering, subagent_title, takes_pictures, text, turn_done, usage, with_attachment,
    with_excerpts, with_note,
};
use crate::{choosing, container};

const START_MS: u32 = 30_000;
const STREAM_VARIABLE: &str = "MOZAIC_STREAM";
const TERMINAL_RUN: &str = "terminal_run";
const ATTENTION: &str = mozaic_attention::PACKAGE;
const FLUSH_MS: u32 = 200;
const IDLE_MS: u32 = 3000;
const TOOL_INPUT: &str = "tool-input";
const TOOL_OUTPUT: &str = "tool-output";
const TOOL_DIFF: &str = "tool-diff";
const SUBAGENT: &str = "subagent";
const PROGRESS_MS: u32 = 1_000;
const CUT_OFF: &str = "its agent session stopped before the turn finished";
const PARENT_ENDED: &str = "its parent's turn ended first";
const LAUNCHED: &str = ":reply";
const CLOSE_MS: u32 = 2_000;
const REPLAY_BATCH: u32 = 200;
const MEMORY_LOW: &str = "memory is low";

type Acp<T> = Result<T, agent_client_protocol::Error>;

pub fn start(
    stream: &str,
    provider: Provider,
    shared: Rc<RefCell<Shared>>,
    commands: UnboundedReceiver<Command>,
    before: Option<oneshot::Receiver<()>>,
    account: Account,
) {
    let (press, pressed) = mpsc::unbounded();
    {
        let mut shared = shared.borrow_mut();
        shared.phase = Phase::Starting;
        shared.press = Some(press);
        shared.heard = Some(Instant::now());
    }
    mozaic_reactor::spawn(run(
        stream.to_owned(),
        provider,
        shared,
        commands,
        pressed,
        before,
        account,
    ));
}

fn log<F: Fact>(stream: &str, fact: &F, caused_by: Option<&str>) {
    if let Err(reason) = mozaic_reactor::emit(stream, fact, caused_by) {
        eprintln!("couldn't log a `{}`: {reason}", F::TYPE);
    }
}

fn log_live(stream: &str, provider: &str, cwd: &str) {
    let live = SessionLive {
        strm: stream.to_owned(),
        provider: provider.to_owned(),
        cwd: cwd.to_owned(),
        panel: panel_name(stream),
        workspace: workspace_name(stream),
    };
    log(PROVIDERS, &live, None);
}

pub fn log_down(stream: &str, how: SessionDownHow, reason: &str) {
    let down = SessionDown {
        strm: stream.to_owned(),
        how,
        reason: short_reason(reason),
    };
    log(PROVIDERS, &down, None);
}

fn log_start_failed(stream: &str, provider: &str, cwd: &str, reason: &str) {
    log_live(stream, provider, cwd);
    log_down(stream, SessionDownHow::Failed, reason);
}

fn wire(value: &impl Serialize) -> Value {
    serde_json::to_value(value).unwrap_or_default()
}

fn string(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn put(kind: &str, value: &Value) -> Option<ContentRef> {
    let value = given(value)?;
    keep(kind, &serde_json::to_vec(value).ok()?)
}

fn has_diff(content: &Value) -> bool {
    content
        .as_array()
        .is_some_and(|items| items.iter().any(|item| item["type"] == "diff"))
}

fn file_changes(content: &Value) -> Vec<FileChange> {
    kept(changes(content))
}

fn kept(changes: Vec<Change>) -> Vec<FileChange> {
    changes
        .into_iter()
        .filter_map(|change| {
            Some(FileChange {
                patch: keep(TOOL_DIFF, change.patch.as_bytes())?,
                path: change.path,
                added: change.added,
                removed: change.removed,
                exact: change.exact,
            })
        })
        .collect()
}

fn keep(kind: &str, bytes: &[u8]) -> Option<ContentRef> {
    match mozaic_reactor::content::put(kind, bytes) {
        Ok(kept) => Some(kept),
        Err(reason) => {
            eprintln!("couldn't keep a tool's {kind}: {reason}");
            None
        }
    }
}

fn read(content: &ContentRef) -> Result<String, String> {
    mozaic_reactor::content::read(content).map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

fn read_bytes(content: &ContentRef) -> Result<Vec<u8>, String> {
    mozaic_reactor::content::read(content)
}

fn readable(pictures: &[Picture]) -> Vec<(&Picture, Vec<u8>)> {
    pictures
        .iter()
        .filter_map(|picture| match read_bytes(&picture.image) {
            Ok(bytes) => Some((picture, bytes)),
            Err(reason) => {
                eprintln!("couldn't read {} to send it: {reason}", picture.name);
                None
            }
        })
        .collect()
}

fn prompt_blocks(text: String, pictures: &[Picture]) -> Vec<ContentBlock> {
    std::iter::once(ContentBlock::from(text))
        .chain(readable(pictures).into_iter().map(|(picture, bytes)| {
            ContentBlock::Image(ImageContent::new(
                attaching::encoded(&bytes),
                picture.mime.clone(),
            ))
        }))
        .collect()
}

fn steering_blocks(text: String, pictures: &[Picture]) -> Vec<Value> {
    std::iter::once(json!({"type": "text", "text": text}))
        .chain(
            readable(pictures)
                .into_iter()
                .map(|(picture, bytes)| attaching::image_block(&picture.mime, &bytes)),
        )
        .collect()
}

fn interrupt_running(stream: &str, cut: &str) -> u32 {
    let last = mozaic_reactor::query(stream, &LatestSaid {}).ok().flatten();
    if let Some(turn) = &last
        && turn.status == TurnStatus::Running
    {
        let interrupted = TurnInterrupted {
            turn: turn.turn,
            reason: cut.to_owned(),
        };
        log(stream, &interrupted, None);
        for subagent in mozaic_reactor::query(stream, &Subagents {}).unwrap_or_default() {
            interrupt_running(&subagent.strm, cut);
        }
    }
    last.map_or(1, |turn| turn.turn + 1)
}

fn close_previous(stream: &str, cut: &str) -> (u32, Option<Logged>) {
    let next = interrupt_running(stream, cut);
    let open = mozaic_reactor::query(stream, &CurrentSession {})
        .ok()
        .flatten()
        .filter(|session| session.ended.is_none());
    (next, open)
}

async fn note_restart(stream: &str, reason: &str, account: &Account) {
    let last = mozaic_reactor::query(stream, &LatestSaid {}).ok().flatten();
    let Some(turn) = last.filter(|turn| turn.status == TurnStatus::Running) else {
        return;
    };
    let when = account.clock(now()).await;
    let restarted = SessionRestarted {
        turn: turn.turn,
        reason: reason.to_owned(),
        when,
    };
    log(stream, &restarted, None);
}

fn restored_queue(stream: &str, cwd: &str) -> VecDeque<Queued> {
    mozaic_reactor::query(stream, &QueuedPrompts {})
        .unwrap_or_default()
        .into_iter()
        .map(|text| Queued {
            request: None,
            text,
            cwd: cwd.to_owned(),
            attachment: None,
            excerpts: Vec::new(),
            pictures: Vec::new(),
            from_agent: None,
        })
        .collect()
}

fn session_of(message: &Dispatch) -> Option<String> {
    message
        .message()?
        .params()
        .get("sessionId")?
        .as_str()
        .map(ToOwned::to_owned)
}

struct Sessions(UnboundedSender<Dispatch>);

impl HandleDispatchFrom<Agent> for Sessions {
    async fn handle_dispatch_from(
        &mut self,
        message: Dispatch,
        _connection: ConnectionTo<Agent>,
    ) -> Result<Handled<Dispatch>, agent_client_protocol::Error> {
        if session_of(&message).is_none() {
            return Ok(Handled::No {
                message,
                retry: false,
            });
        }
        match self.0.unbounded_send(message) {
            Ok(()) => Ok(Handled::Yes),
            Err(unsent) => Ok(Handled::No {
                message: unsent.into_inner(),
                retry: false,
            }),
        }
    }

    fn describe_chain(&self) -> impl std::fmt::Debug {
        "every session's messages, the agent's and its subagents'"
    }
}

async fn run(
    stream: String,
    provider: Provider,
    shared: Rc<RefCell<Shared>>,
    mut commands: UnboundedReceiver<Command>,
    pressed: UnboundedReceiver<Nudge>,
    before: Option<oneshot::Receiver<()>>,
    account: Account,
) {
    if let Some(before) = before {
        before.await.unwrap_or(());
    }
    let restart = shared.borrow_mut().restart.take();
    let cut = match &restart {
        Some(reason) => {
            note_restart(&stream, reason, &account).await;
            cut_off_reason(reason)
        }
        None => CUT_OFF.to_owned(),
    };
    let (next, open) = close_previous(&stream, &cut);
    let resuming = open.is_some();
    if let Some(open) = &open {
        shared.borrow_mut().cwd.clone_from(&open.cwd);
    }
    let cwd = shared.borrow().cwd.clone();
    let restored = restored_queue(&stream, &cwd);
    let (command, inside) = match launch(&stream, &provider, &cwd).await {
        Ok(launched) => launched,
        Err(reason) => {
            let failed = SessionFailed {
                provider: provider.provider.clone(),
                fallback: provider.fallback,
                reason,
                name: Some(provider.name.clone()),
            };
            log(&stream, &failed, None);
            log_start_failed(&stream, &provider.provider, &cwd, &failed.reason);
            let phase = if provider.fallback {
                Phase::Ended
            } else {
                Phase::Failed { commands }
            };
            return settle(&shared, phase);
        }
    };
    shared.borrow_mut().local_only = inside || provider.place.is_some();
    let process = Process::start(&recorded(&stream, command));
    let (withdrawing, withdrawn) = mpsc::unbounded();
    let mut session = Session {
        stream: stream.clone(),
        process,
        provider: provider.clone(),
        shared: Rc::clone(&shared),
        steering: false,
        inside,
        last_cwd: cwd,
        next,
        current: None,
        queue: restored,
        restart: restart.is_some(),
        carry_at: None,
        holding: false,
        pending: Pending::default(),
        murmur: Murmur::default(),
        planned: Vec::new(),
        flush_at: None,
        idle_at: None,
        stop_at: None,
        quiet_since: Instant::now(),
        pressed,
        loading: false,
        watched: false,
        closes: false,
        asks: HashMap::new(),
        asked: 0,
        elicited: HashMap::new(),
        withdrawing,
        withdrawn,
        calls: Calls::default(),
        session_id: String::new(),
        children: HashMap::new(),
        held: None,
        places: Vec::new(),
        progress_at: None,
        account,
    };
    let ended = {
        let conversation = session.converse(process, &mut commands, open);
        let deadline = deadline(&shared, &provider.provider);
        pin_mut!(conversation, deadline);
        match future::select(conversation, deadline).await {
            Either::Left((ended, _)) => ended,
            Either::Right((ended, _)) => ended,
        }
    };
    process.kill();
    forget_pid(&stream);
    let ended = match (ended, process.exit_code()) {
        (Err(_), Some(code)) => Err(stopped(code)),
        (ended, _) => ended,
    };
    let started = matches!(shared.borrow().phase, Phase::Ready { .. });
    let ended_by = shared.borrow_mut().ending.take();
    let stopping = shared
        .borrow_mut()
        .stopping
        .take()
        .filter(|_| ended_by.is_none());
    let ending = ended_by
        .or_else(|| stopping.clone())
        .unwrap_or_else(|| "it ended".to_owned());
    session.interrupt(match &ended {
        Ok(()) => &ending,
        Err(reason) => reason,
    });
    let phase = match (ended, stopping) {
        (Ok(()), Some(reason)) if started || resuming => {
            log(
                &stream,
                &SessionStopped {
                    reason: reason.clone(),
                },
                None,
            );
            log_down(&stream, SessionDownHow::Stopped, &reason);
            Phase::Ended
        }
        (Err(reason), _) if !started => {
            let failed = SessionFailed {
                provider: provider.provider.clone(),
                fallback: provider.fallback,
                reason,
                name: Some(provider.name.clone()),
            };
            log(&stream, &failed, None);
            log_start_failed(
                &stream,
                &provider.provider,
                &session.last_cwd,
                &failed.reason,
            );
            if provider.fallback {
                Phase::Ended
            } else {
                Phase::Failed { commands }
            }
        }
        (ended, _) => {
            let (how, reason) = match ended {
                Ok(()) => (SessionDownHow::Ended, ending),
                Err(reason) => (SessionDownHow::Failed, reason),
            };
            log(
                &stream,
                &SessionEnded {
                    reason: reason.clone(),
                },
                None,
            );
            if started || resuming {
                log_down(&stream, how, &reason);
            }
            Phase::Ended
        }
    };
    settle(&shared, phase);
}

fn recorded(stream: &str, mut command: mozaic_reactor::Command) -> mozaic_reactor::Command {
    let Ok(cache) = std::env::var("MOZAIC_EXTENSION_CACHE") else {
        return command;
    };
    if let Err(error) = std::fs::create_dir_all(pids_folder(&cache)) {
        eprintln!("couldn't make the folder for session pids: {error}");
        return command;
    }
    let pid_file = pid_file(&cache, stream);
    drop(std::fs::remove_file(&pid_file));
    let (program, args) = wrapped(&command.program, &command.args, &pid_file);
    command.program = program;
    command.args = args;
    command
}

fn forget_pid(stream: &str) {
    if let Ok(cache) = std::env::var("MOZAIC_EXTENSION_CACHE") {
        drop(std::fs::remove_file(pid_file(&cache, stream)));
    }
}

fn settle(shared: &Rc<RefCell<Shared>>, phase: Phase) {
    let mut shared = shared.borrow_mut();
    shared.phase = phase;
    shared.running = false;
    shared.asks.clear();
    shared.questions.clear();
    if let Some(gone) = shared.gone.take() {
        gone.send(()).unwrap_or(());
    }
}

async fn launch(
    stream: &str,
    provider: &Provider,
    cwd: &str,
) -> Result<(mozaic_reactor::Command, bool), String> {
    let here = mozaic_reactor::Command {
        program: provider.program.clone(),
        args: provider.args.clone(),
        cwd: cwd.to_owned(),
        env: provider
            .env
            .iter()
            .map(|variable| (variable.name.clone(), variable.value.clone()))
            .chain([(STREAM_VARIABLE.to_owned(), stream.to_owned())])
            .collect(),
        terminal: Some(stream.to_owned()),
    };
    if !inside_containers() {
        return Ok((here, false));
    }
    let asked = match &provider.adapter {
        Some(adapter) => {
            let run = RunAdapter {
                adapter: mozaic_containers::Adapter {
                    npm: adapter.npm.clone(),
                    version: adapter.version.clone(),
                    entry: adapter.entry.clone(),
                },
                cwd: cwd.to_owned(),
            };
            mozaic_reactor::request(stream, &run).await
        }
        None => {
            let command = AdapterCommand {
                args: provider.args.clone(),
                version: provider.adapter_version.clone(),
                cwd: cwd.to_owned(),
            };
            mozaic_reactor::request(stream, &command).await
        }
    };
    match asked {
        Ok(WitResult::Ok { value: Some(run) }) => {
            let inside = mozaic_reactor::Command {
                program: run.program,
                args: run.args,
                cwd: cwd.to_owned(),
                env: Vec::new(),
                terminal: Some(stream.to_owned()),
            };
            Ok((inside, true))
        }
        Ok(WitResult::Err { value }) => Err(value),
        Ok(WitResult::Ok { value: None }) | Err(_) => Ok((here, false)),
    }
}

async fn configure(
    session: &mut ActiveSession<'_, Agent>,
    id: &str,
    value: &ConfigSet,
) -> Result<Value, String> {
    let mut params = setting(id, value);
    params["sessionId"] = wire(session.session_id());
    match UntypedMessage::new("session/set_config_option", params) {
        Ok(message) => session
            .connection()
            .send_request(message)
            .block_task()
            .await
            .map_err(|error| error.to_string()),
        Err(error) => Err(error.to_string()),
    }
}

fn stopped(code: Option<i32>) -> String {
    match code {
        Some(code) => format!("the agent's process stopped with exit code {code}"),
        None => "the agent's process stopped".to_owned(),
    }
}

async fn deadline(shared: &Rc<RefCell<Shared>>, provider: &str) -> Result<(), String> {
    mozaic_reactor::sleep(START_MS).await;
    if matches!(shared.borrow().phase, Phase::Starting) {
        return Err(format!(
            "{provider} didn't start a session within {} s",
            START_MS / 1000
        ));
    }
    future::pending().await
}

fn mozaic_servers(stream: &str, inside: bool) -> Vec<McpServer> {
    if inside {
        return Vec::new();
    }
    let (Ok(bin), Ok(socket)) = (std::env::var("MOZAIC_BIN"), std::env::var("MOZAIC_SOCKET"))
    else {
        return Vec::new();
    };
    if !mozaic_tools() {
        return Vec::new();
    }
    let server = |name: &str, part: &str| {
        McpServer::Stdio(
            McpServerStdio::new(name, Path::new(&bin).join("mozaic"))
                .args(vec!["mcp".into(), part.into()])
                .env(vec![
                    EnvVariable::new("MOZAIC_SOCKET", socket.clone()),
                    EnvVariable::new("MOZAIC_TERMINAL", stream),
                    EnvVariable::new(
                        "MOZAIC_MCP_INSTRUCTIONS",
                        instructions(name_opened_panels()),
                    ),
                ]),
        )
    };
    vec![server(READS, "reads"), server(ACTS, "acts")]
}

fn quieted(servers: &[McpServer]) -> Vec<String> {
    if servers.is_empty() {
        return Vec::new();
    }
    quiet_tools(quiet_reads(), name_opened_panels())
}

async fn waiting(timer: &mut Option<Pin<Box<dyn Future<Output = ()>>>>) {
    match timer {
        Some(timer) => timer.await,
        None => future::pending().await,
    }
}

fn transport(
    process: Process,
) -> Lines<
    impl futures::Sink<String, Error = std::io::Error> + Unpin,
    impl futures::Stream<Item = std::io::Result<String>> + Unpin,
> {
    let incoming = Box::pin(process.lines().map(Ok));
    let outgoing = Box::pin(futures::sink::unfold(
        process,
        |process, line: String| async move {
            let mut bytes = line.into_bytes();
            bytes.push(b'\n');
            process.write(&bytes);
            Ok::<_, std::io::Error>(process)
        },
    ));
    Lines::new(outgoing, incoming)
}

struct Current {
    turn: u32,
    prompt: String,
    started: Instant,
    streamed: u32,
    answer: String,
}

#[derive(Default)]
struct Calls {
    outputs: HashMap<String, Output>,
    calls: HashMap<String, (String, String)>,
    turns: HashMap<String, u32>,
}

impl Calls {
    fn called(&mut self, turn: u32, update: &Value, cwd: &str) -> ToolCall {
        let id = string(&update["toolCallId"]);
        self.turns.insert(id.clone(), turn);
        let mut output = Output::default();
        output.update(update);
        self.outputs.insert(id.clone(), output);
        let kind = update["kind"].as_str().unwrap_or("other").to_owned();
        let title = string(&update["title"]);
        let explanation = sending_title(update, false).unwrap_or_else(|| {
            own_tool_title(update, &[READS, ACTS])
                .or_else(|| given(&update["rawInput"]).map(|raw| explain(raw, &kind, &title, cwd)))
        });
        self.calls.insert(id.clone(), (kind.clone(), title.clone()));
        ToolCall {
            id,
            title,
            kind,
            status: update["status"].as_str().unwrap_or("pending").to_owned(),
            locations: locations(update),
            input: put(TOOL_INPUT, &update["rawInput"]),
            explanation,
            changes: file_changes(&update["content"]),
        }
    }

    fn turn_of(&self, id: &str) -> Option<u32> {
        self.turns.get(id).copied()
    }

    fn running_in(&self, turn: u32) -> bool {
        self.turns.values().any(|called| *called == turn)
    }

    fn updated(
        &mut self,
        turn: u32,
        update: &Value,
        cwd: &str,
        meta: Option<&SessionMeta>,
    ) -> (ToolUpdated, bool) {
        let id = string(&update["toolCallId"]);
        let turn = self.turn_of(&id).unwrap_or(turn);
        let output = self.outputs.entry(id.clone()).or_default();
        output.update(update);
        let status = update["status"].as_str();
        let done = status.is_some_and(finished);
        let output = (done && !output.is_empty())
            .then(|| put(TOOL_OUTPUT, &output.to_json()))
            .flatten();
        let title = update["title"].as_str().map(ToOwned::to_owned);
        let (kind, called) = self.calls.get(&id).cloned().unwrap_or_default();
        let explanation = sending_title(update, done).unwrap_or_else(|| {
            own_tool_title(update, &[READS, ACTS]).or_else(|| {
                given(&update["rawInput"])
                    .map(|raw| explain(raw, &kind, title.as_deref().unwrap_or(&called), cwd))
            })
        });
        if done {
            self.outputs.remove(&id);
            self.calls.remove(&id);
            self.turns.remove(&id);
        }
        let changes =
            match meta.and_then(|meta| patched(meta_at(&update["_meta"], &meta.tool_response))) {
                Some(change) => Some(kept(vec![change])),
                None => has_diff(&update["content"]).then(|| file_changes(&update["content"])),
            };
        let updated = ToolUpdated {
            turn,
            id,
            title,
            status: status.map(ToOwned::to_owned),
            input: put(TOOL_INPUT, &update["rawInput"]),
            output,
            explanation,
            changes,
        };
        (updated, done)
    }
}

fn worth_logging(updated: &ToolUpdated) -> bool {
    updated.status.is_some()
        || updated.input.is_some()
        || updated.title.is_some()
        || updated.changes.is_some()
}

struct Opened {
    turn: u32,
    started: Instant,
}

struct Held {
    turn: u32,
    started: Instant,
    cancelled: bool,
}

struct Child {
    strm: String,
    owner: String,
    row: u32,
    title: String,
    state: SubagentState,
    turn: Option<Opened>,
    next: u32,
    calls: Calls,
    pending: Pending,
    asks: Vec<String>,
    tools: u32,
    latest: String,
    last_tool: Option<String>,
    due: bool,
    cost: Option<f64>,
}

impl Child {
    fn working(&self) -> bool {
        self.turn.is_some() || matches!(self.state, SubagentState::Running | SubagentState::Waiting)
    }

    fn flush(&mut self) {
        let text = self.pending.take();
        if let (Some(opened), Some(text)) = (&self.turn, text) {
            let added = TextAdded {
                turn: opened.turn,
                text,
            };
            log(&self.strm, &added, None);
        }
    }

    fn noted(&mut self, id: &str, update: &Value) {
        if id != self.latest {
            self.latest = id.to_owned();
            self.tools += 1;
        }
        if let Some(tool) = last_tool(update) {
            self.last_tool = Some(tool);
        }
        self.due = true;
    }

    fn report(&mut self, session_id: &str) {
        if !self.due {
            return;
        }
        self.due = false;
        let progressed = SubagentProgressed {
            session_id: session_id.to_owned(),
            last_tool: self.last_tool.clone().unwrap_or_default(),
            tools: self.tools,
        };
        log(&self.owner, &progressed, None);
    }

    fn open(&mut self, prompt: String, cwd: &str) -> u32 {
        if let Some(opened) = &self.turn {
            return opened.turn;
        }
        let turn = self.next;
        self.next += 1;
        let started = TurnStarted {
            turn,
            prompt,
            cwd: cwd.to_owned(),
            context_note: None,
            attachment: None,
            excerpts: Vec::new(),
        };
        log(&self.strm, &started, None);
        self.turn = Some(Opened {
            turn,
            started: Instant::now(),
        });
        turn
    }

    fn close(&mut self, ended: Ended) {
        self.flush();
        let Some(opened) = self.turn.take() else {
            return;
        };
        match ended {
            Ended::Finished(stop_reason) => {
                let took = opened.started.elapsed();
                let finished = TurnFinished {
                    turn: opened.turn,
                    stop_reason,
                    duration_ms: U64(u64::try_from(took.as_millis()).unwrap_or(u64::MAX)),
                };
                log(&self.strm, &finished, None);
            }
            Ended::Interrupted(reason) => {
                let interrupted = TurnInterrupted {
                    turn: opened.turn,
                    reason,
                };
                log(&self.strm, &interrupted, None);
            }
        }
    }
}

struct Queued {
    request: Option<String>,
    text: String,
    cwd: String,
    attachment: Option<Attachment>,
    excerpts: Vec<Excerpt>,
    pictures: Vec<Picture>,
    from_agent: Option<Sender>,
}

struct Elicited {
    turn: u32,
    responder: Responder<CreateElicitationResponse>,
    fields: Vec<Field>,
    answers: HashMap<String, QuestionAnswer>,
    _watching: oneshot::Sender<()>,
}

enum Next {
    Command(Option<Command>),
    Message(Option<Dispatch>),
    Update(Acp<SessionMessage>),
    Withdrawn(Option<String>),
    Flush,
    Progress,
    Idle,
    StopIdle,
    Pressed(Option<Nudge>),
    CarryOn,
    Exited,
}

fn heard(next: &Next) -> bool {
    matches!(
        next,
        Next::Command(_) | Next::Message(_) | Next::Update(_) | Next::Withdrawn(_) | Next::CarryOn
    )
}

struct Session {
    stream: String,
    process: Process,
    provider: Provider,
    shared: Rc<RefCell<Shared>>,
    steering: bool,
    inside: bool,
    last_cwd: String,
    next: u32,
    current: Option<Current>,
    queue: VecDeque<Queued>,
    restart: bool,
    carry_at: Option<Pin<Box<dyn Future<Output = ()>>>>,
    holding: bool,
    pending: Pending,
    murmur: Murmur,
    planned: Vec<PlanEntry>,
    flush_at: Option<Pin<Box<dyn Future<Output = ()>>>>,
    idle_at: Option<Pin<Box<dyn Future<Output = ()>>>>,
    stop_at: Option<Pin<Box<dyn Future<Output = ()>>>>,
    quiet_since: Instant,
    pressed: UnboundedReceiver<Nudge>,
    loading: bool,
    watched: bool,
    closes: bool,
    asks: HashMap<String, Responder<RequestPermissionResponse>>,
    asked: u32,
    elicited: HashMap<String, Elicited>,
    withdrawing: UnboundedSender<String>,
    withdrawn: UnboundedReceiver<String>,
    calls: Calls,
    session_id: String,
    children: HashMap<String, Child>,
    held: Option<Held>,
    places: Vec<Place>,
    progress_at: Option<Pin<Box<dyn Future<Output = ()>>>>,
    account: Account,
}

impl Session {
    async fn converse(
        &mut self,
        process: Process,
        commands: &mut UnboundedReceiver<Command>,
        resume: Option<Logged>,
    ) -> Result<(), String> {
        let capabilities = ClientCapabilities::new()
            .elicitation(ElicitationCapabilities::new().form(ElicitationFormCapabilities::new()))
            .subagents(SubagentCapabilities::new())
            .meta(json!({"terminal_output": true}).as_object().cloned());
        let (sessions, mut messages) = mpsc::unbounded();
        let cwd = choosing::session_cwd(&self.provider, &self.last_cwd);
        let servers = mozaic_servers(&self.stream, self.inside);
        let allowed_at = self
            .provider
            .meta
            .as_ref()
            .map_or(&[][..], |meta| meta.allowed_tools.as_slice());
        let meta = session_meta(allowing(&quieted(&servers), allowed_at));
        Client
            .v1()
            .name("mozaic")
            .with_handler(Sessions(sessions))
            .connect_with(transport(process), async |cx| {
                let initialized = cx
                    .send_request(
                        InitializeRequest::new(ProtocolVersion::V1)
                            .client_capabilities(capabilities),
                    )
                    .block_task()
                    .await?;
                let initialized = wire(&initialized);
                self.steering = steering(&initialized);
                self.closes = closes(&initialized);
                self.shared.borrow_mut().resumable = resumes(&initialized) || loads(&initialized);
                self.shared.borrow_mut().images = Some(takes_pictures(&initialized));
                if let Some(resumed) = &resume {
                    let attempt = if resumes(&initialized) {
                        cx.resume_session_from(
                            ResumeSessionRequest::new(resumed.session_id.clone(), &cwd)
                                .mcp_servers(servers.clone())
                                .meta(Some(meta.clone())),
                        )
                        .block_task()
                        .start_session()
                        .await
                        .map(|setup| (setup.session, wire(&setup.response)))
                        .map_err(|error| format!("it couldn't be resumed: {error}"))
                    } else if loads(&initialized) {
                        self.loading = true;
                        cx.load_session_from(
                            LoadSessionRequest::new(resumed.session_id.clone(), &cwd)
                                .mcp_servers(servers.clone())
                                .meta(Some(meta.clone())),
                        )
                        .block_task()
                        .start_session()
                        .await
                        .map(|setup| (setup.session, wire(&setup.response)))
                        .map_err(|error| format!("it couldn't be loaded: {error}"))
                    } else {
                        Err(format!("{} can't resume sessions", self.provider.provider))
                    };
                    match attempt {
                        Ok((mut session, response)) => {
                            self.started(&mut session, Some(resumed), &response).await?;
                            self.replayed(Some(&mut session), &mut messages).await?;
                            return self
                                .converse_until_closed(&mut session, commands, &mut messages)
                                .await;
                        }
                        Err(reason) => {
                            self.replayed(None, &mut messages).await?;
                            log(&self.stream, &SessionLost { reason }, None);
                        }
                    }
                }
                cx.build_session_from(
                    NewSessionRequest::new(&cwd)
                        .mcp_servers(servers)
                        .meta(Some(meta)),
                )
                .block_task()
                .run_until(
                    async |SessionSetup {
                               mut session,
                               response,
                               ..
                           }| {
                        self.started(&mut session, None, &wire(&response)).await?;
                        self.converse_until_closed(&mut session, commands, &mut messages)
                            .await
                    },
                )
                .await
            })
            .await
            .map_err(|error| error.to_string())
    }

    async fn started(
        &mut self,
        session: &mut ActiveSession<'_, Agent>,
        resumed: Option<&Logged>,
        created: &Value,
    ) -> Acp<()> {
        let session_id = resumed.map_or_else(
            || string(&created["sessionId"]),
            |resumed| resumed.session_id.clone(),
        );
        self.session_id.clone_from(&session_id);
        let modes: Vec<String> = created["modes"]["availableModes"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|mode| string(&mode["id"]))
            .collect();
        let mut mode = created["modes"]["currentModeId"]
            .as_str()
            .map(ToOwned::to_owned);
        let wanted = match resumed {
            Some(resumed) => resumed_mode(resumed.mode.as_deref(), mode.as_deref(), &modes),
            None => start_mode(
                self.provider.start_mode.as_deref(),
                mode.as_deref().unwrap_or_default(),
                &modes,
            ),
        };
        if let Some(wanted) = wanted {
            session
                .connection()
                .send_request(SetSessionModeRequest::new(
                    session.session_id().clone(),
                    wanted.clone(),
                ))
                .block_task()
                .await?;
            mode = Some(wanted);
        }
        let mut options = config_options(&created["configOptions"]);
        for (id, value) in
            resumed.map_or_else(Vec::new, |resumed| restored(&resumed.options, &options))
        {
            match configure(session, &id, &value).await {
                Ok(set) => options = config_options(&set["configOptions"]),
                Err(reason) => eprintln!("couldn't set `{id}` back after resuming: {reason}"),
            }
        }
        let started = SessionStarted {
            provider: self.provider.provider.clone(),
            session_id,
            cwd: self.last_cwd.clone(),
            agent_version: self.provider.agent_version.clone(),
            adapter_version: self.provider.adapter_version.clone(),
            mode,
            modes,
            steering: self.steering,
            options,
            place: self.provider.place.clone(),
        };
        log(&self.stream, &started, None);
        log_live(&self.stream, &self.provider.provider, &self.last_cwd);
        self.shared.borrow_mut().phase = Phase::Ready {
            steering: self.steering,
        };
        Ok(())
    }

    async fn replayed(
        &mut self,
        mut session: Option<&mut ActiveSession<'_, Agent>>,
        messages: &mut UnboundedReceiver<Dispatch>,
    ) -> Acp<()> {
        while self.loading {
            let mut heard = 0;
            while heard < REPLAY_BATCH {
                let update = session
                    .as_mut()
                    .and_then(|session| session.read_update().now_or_never());
                match update {
                    Some(Ok(SessionMessage::Message(dispatch))) => {
                        self.dispatch(dispatch.into_raw()).await?;
                    }
                    Some(Ok(_)) => {}
                    Some(Err(error)) => return Err(error),
                    None => match messages.next().now_or_never() {
                        Some(Some(message)) => self.dispatch(message).await?,
                        _ => break,
                    },
                }
                heard += 1;
            }
            if heard < REPLAY_BATCH {
                self.loading = false;
            } else {
                mozaic_reactor::sleep(0).await;
            }
        }
        Ok(())
    }

    fn activity(&self) -> Activity {
        Activity {
            turn: self.current.is_some() || self.held.is_some() || self.shared.borrow().running,
            subagent: self.children.values().any(Child::working),
            question: !self.elicited.is_empty(),
            approval: !self.asks.is_empty(),
            watched: self.watched,
            carry_on: self.carry_at.is_some() || self.holding,
            queued: !self.queue.is_empty(),
        }
    }

    fn stoppable(&self) -> bool {
        stops_when_idle(&self.activity(), self.shared.borrow().resumable)
    }

    fn arm_stop(&mut self) {
        if !self.stoppable() {
            self.stop_at = None;
        } else if self.stop_at.is_none() {
            self.stop_at = idle_stop_in(stop_idle_after(), self.quiet_ms())
                .map(|ms| Box::pin(mozaic_reactor::sleep(ms)) as Pin<Box<dyn Future<Output = ()>>>);
        }
    }

    fn quiet_ms(&self) -> u64 {
        u64::try_from(self.quiet_since.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    async fn close(&self, session: &ActiveSession<'_, Agent>) {
        if !self.closes {
            return;
        }
        let closing = session
            .connection()
            .send_request(CloseSessionRequest::new(session.session_id().clone()))
            .block_task();
        let limit = mozaic_reactor::sleep(CLOSE_MS);
        pin_mut!(closing, limit);
        drop(future::select(closing, limit).await);
    }

    async fn stop_idle(&mut self, session: &ActiveSession<'_, Agent>) -> bool {
        let seconds = stop_idle_after();
        if idle_stop_in(seconds, self.quiet_ms()) != Some(0) || !self.stoppable() {
            return false;
        }
        self.shared.borrow_mut().stopping = Some(idle_reason(seconds));
        self.close(session).await;
        true
    }

    async fn stop_pressed(&mut self, session: &ActiveSession<'_, Agent>) -> bool {
        let quiet = self.shared.borrow().quiet_ms(Instant::now());
        if !self.stoppable() || quiet < PRESSED_AFTER_MS {
            return false;
        }
        self.shared.borrow_mut().stopping = Some(MEMORY_LOW.to_owned());
        self.close(session).await;
        true
    }

    async fn give_way(&mut self, session: &ActiveSession<'_, Agent>, cap: u32) -> bool {
        if !self.stoppable() {
            return false;
        }
        self.shared.borrow_mut().stopping = Some(TOO_MANY.to_owned());
        tell_gave_way(&self.stream, &self.provider.name, cap);
        self.close(session).await;
        true
    }

    fn busy(&self) -> bool {
        self.current.is_some()
            || self.held.is_some()
            || self.holding
            || self.carry_at.is_some()
            || !self.queue.is_empty()
            || !self.asks.is_empty()
            || !self.elicited.is_empty()
            || self.children.values().any(Child::working)
    }

    fn plan_carry_on(&mut self) {
        let now = now();
        let offer = mozaic_reactor::query(&self.stream, &CarryingOn { now: U64(now) })
            .ok()
            .flatten();
        let Some(offer) = offer else {
            return;
        };
        let replanned = offer.send_at.is_some();
        if !offer.by_itself || !carry_on() || !(self.restart || replanned) {
            return;
        }
        let countdown = carry_on_after();
        let planned = CarryOnPlanned {
            turn: offer.turn,
            send_at: U64(now + countdown.as_millis() as u64),
        };
        log(&self.stream, &planned, None);
        self.carry_at = Some(Box::pin(
            mozaic_reactor::sleep(countdown.as_millis() as u32),
        ));
        self.holding = true;
    }

    fn carry_on(&mut self, session: &mut ActiveSession<'_, Agent>, asked: Option<u32>) -> Acp<()> {
        self.carry_at = None;
        self.holding = false;
        let offer = mozaic_reactor::query(&self.stream, &CarryingOn { now: U64(now()) })
            .ok()
            .flatten();
        let Some(offer) = offer.filter(|offer| {
            self.current.is_none()
                && match asked {
                    Some(turn) => offer.turn == turn,
                    None => offer.by_itself && offer.send_at.is_some(),
                }
        }) else {
            return Ok(());
        };
        log(&self.stream, &CarryOnSent { turn: offer.turn }, None);
        let queued = Queued {
            request: None,
            text: offer.prompt,
            cwd: self.last_cwd.clone(),
            attachment: None,
            excerpts: Vec::new(),
            pictures: Vec::new(),
            from_agent: None,
        };
        self.start_turn(session, queued)
    }

    async fn converse_until_closed(
        &mut self,
        session: &mut ActiveSession<'_, Agent>,
        commands: &mut UnboundedReceiver<Command>,
        messages: &mut UnboundedReceiver<Dispatch>,
    ) -> Acp<()> {
        self.plan_carry_on();
        loop {
            if self.current.is_none()
                && !self.holding
                && let Some(queued) = self.queue.pop_front()
            {
                self.start_turn(session, queued)?;
            }
            let idle = self.stoppable();
            {
                let mut shared = self.shared.borrow_mut();
                shared.busy = self.busy();
                shared.idle = idle;
            }
            self.arm_stop();
            let next = {
                let update = session.read_update().fuse();
                let mut command = commands.next();
                let mut message = messages.next();
                let timer = waiting(&mut self.flush_at).fuse();
                let progress = waiting(&mut self.progress_at).fuse();
                let idle = waiting(&mut self.idle_at).fuse();
                let stop = waiting(&mut self.stop_at).fuse();
                let carry = waiting(&mut self.carry_at).fuse();
                let exited = self.process.exited().fuse();
                let mut withdrawn = self.withdrawn.next();
                let mut pressed = self.pressed.next();
                pin_mut!(update, timer, progress, idle, stop, carry, exited);
                select_biased! {
                    command = command => Next::Command(command),
                    message = message => Next::Message(message),
                    update = update => Next::Update(update),
                    ask = withdrawn => Next::Withdrawn(ask),
                    () = timer => Next::Flush,
                    () = progress => Next::Progress,
                    () = idle => Next::Idle,
                    () = carry => Next::CarryOn,
                    pressed = pressed => Next::Pressed(pressed),
                    () = stop => Next::StopIdle,
                    _ = exited => Next::Exited,
                }
            };
            if !matches!(next, Next::StopIdle | Next::Pressed(_)) {
                self.stop_at = None;
                self.quiet_since = Instant::now();
            }
            if heard(&next) {
                self.shared.borrow_mut().heard = Some(Instant::now());
            }
            match next {
                Next::StopIdle => {
                    self.stop_at = None;
                    if self.stop_idle(session).await {
                        return Ok(());
                    }
                }
                Next::Pressed(Some(Nudge::Pressure)) => {
                    if self.stop_pressed(session).await {
                        return Ok(());
                    }
                }
                Next::Pressed(Some(Nudge::Settings)) => self.stop_at = None,
                Next::Pressed(Some(Nudge::GiveWay(cap))) => {
                    if self.give_way(session, cap).await {
                        return Ok(());
                    }
                }
                Next::Pressed(None) => {}
                Next::Flush => self.flush(),
                Next::Progress => self.report_progress(),
                Next::Idle => self.go_idle(),
                Next::CarryOn => self.carry_on(session, None)?,
                Next::Message(Some(message)) => self.dispatch(message).await?,
                Next::Message(None) => return Err(agent_client_protocol::Error::internal_error()),
                Next::Withdrawn(Some(ask)) => self.withdraw(&ask),
                Next::Withdrawn(None) => {}
                Next::Command(Some(command)) if self.shared.borrow().ending.is_none() => {
                    self.command(session, command).await?;
                }
                Next::Command(_) => {
                    if self.shared.borrow().stopping.is_some() {
                        self.close(session).await;
                    }
                    return Ok(());
                }
                Next::Update(Ok(SessionMessage::PromptResponse(response))) => {
                    let ended = match response {
                        Ok(response) => Ok(string(&wire(&response.stop_reason))),
                        Err(error) => Err(self.failed(error).await),
                    };
                    self.finish(ended);
                }
                Next::Update(Ok(SessionMessage::Message(dispatch))) => {
                    self.dispatch(dispatch.into_raw()).await?;
                }
                Next::Update(Ok(_)) => {}
                Next::Update(Err(error)) => return Err(error),
                Next::Exited => return Err(agent_client_protocol::Error::internal_error()),
            }
        }
    }

    async fn command(
        &mut self,
        session: &mut ActiveSession<'_, Agent>,
        command: Command,
    ) -> Acp<()> {
        match command {
            Command::Prompt {
                request,
                text,
                cwd,
                attachment,
                excerpts,
                pictures,
                from_agent,
                settled,
            } => {
                let queued = Queued {
                    request: Some(request),
                    text,
                    cwd,
                    attachment,
                    excerpts,
                    pictures,
                    from_agent,
                };
                let outcome = match &self.current {
                    None => {
                        self.start_turn(session, queued)?;
                        Prompted::Started
                    }
                    Some(current)
                        if self.steering
                            && queued.attachment.is_none()
                            && queued
                                .from_agent
                                .as_ref()
                                .is_none_or(|sender| sender.answer) =>
                    {
                        let turn = current.turn;
                        self.steer(session, turn, queued).await
                    }
                    Some(_) => {
                        self.wait(queued);
                        Prompted::Queued
                    }
                };
                settled.send(outcome).unwrap_or(());
                Ok(())
            }
            Command::CarryOn(turn) => self.carry_on(session, Some(turn)),
            Command::Cancel => {
                if self.current.is_some() || self.held.is_some() {
                    session
                        .connection()
                        .send_notification(CancelNotification::new(session.session_id().clone()))?;
                    let working: Vec<String> = self
                        .children
                        .iter()
                        .filter(|(_, child)| child.working())
                        .map(|(id, _)| id.clone())
                        .collect();
                    for id in working {
                        session
                            .connection()
                            .send_notification(CancelNotification::new(SessionId::new(id)))?;
                    }
                    if let Some(held) = &mut self.held {
                        held.cancelled = true;
                    }
                    self.cancel_asks(None);
                    self.withdraw_all(None);
                }
                Ok(())
            }
            Command::StopSubagent(id) => {
                if self.children.get(&id).is_some_and(Child::working) {
                    session
                        .connection()
                        .send_notification(CancelNotification::new(SessionId::new(id)))?;
                }
                Ok(())
            }
            Command::Answer {
                request,
                ask,
                chosen,
            } => {
                self.answer(&ask, chosen, Some(&request));
                Ok(())
            }
            Command::AnswerQuestion {
                request,
                question,
                answer,
            } => {
                self.answer_question(&question, answer, &request);
                Ok(())
            }
            Command::SetOption { request, id, value } => {
                self.set_option(session, &request, &id, &value).await;
                Ok(())
            }
            Command::Watched(watched) => {
                self.watched = watched;
                Ok(())
            }
        }
    }

    async fn set_option(
        &mut self,
        session: &mut ActiveSession<'_, Agent>,
        request: &str,
        id: &str,
        value: &ConfigSet,
    ) {
        let reply = match configure(session, id, value).await {
            Ok(set) => {
                let options = config_options(&set["configOptions"]);
                log(&self.stream, &OptionsChanged { options }, Some(request));
                SetOptionReply::Ok { value: () }
            }
            Err(value) => SetOptionReply::Err { value },
        };
        if let Err(reason) = mozaic_reactor::reply::<SetOption>(request, &reply) {
            eprintln!("couldn't answer `{request}`: {reason}");
        }
    }

    fn start_turn(&mut self, session: &mut ActiveSession<'_, Agent>, queued: Queued) -> Acp<()> {
        self.flush();
        self.release();
        let turn = self.next;
        self.next += 1;
        let note = context_note(when_shell_moves(), &self.last_cwd, &queued.cwd);
        self.last_cwd.clone_from(&queued.cwd);
        self.shared.borrow_mut().cwd.clone_from(&queued.cwd);
        let asked = match &queued.attachment {
            Some(attachment) => with_attachment(
                &queued.text,
                attachment,
                &queued.cwd,
                read(&attachment.output),
            ),
            None => queued.text.clone(),
        };
        let asked = with_note(
            queued
                .from_agent
                .as_ref()
                .and_then(|sender| sender.preface.as_deref()),
            &with_excerpts(&asked, &queued.excerpts, read),
        );
        let prompt = queued.text.clone();
        let started = TurnStarted {
            turn,
            prompt: queued.text,
            cwd: queued.cwd,
            context_note: note.clone(),
            attachment: queued.attachment,
            excerpts: queued.excerpts,
        };
        log(&self.stream, &started, queued.request.as_deref());
        if !queued.pictures.is_empty() {
            let shown = PicturesSent {
                turn,
                pictures: queued.pictures.clone(),
            };
            log(&self.stream, &shown, queued.request.as_deref());
        }
        if let Some(sender) = queued.from_agent {
            let received = MessageReceived {
                turn,
                request: queued.request.clone().unwrap_or_default(),
                terminal: sender.terminal,
                name: sender.name,
                reply: sender.reply,
            };
            log(&self.stream, &received, queued.request.as_deref());
        }
        session.send_prompt_blocks(prompt_blocks(
            with_note(note.as_deref(), &asked),
            &queued.pictures,
        ))?;
        self.current = Some(Current {
            turn,
            prompt,
            started: Instant::now(),
            streamed: 0,
            answer: String::new(),
        });
        self.shared.borrow_mut().running = true;
        Ok(())
    }

    fn wait(&mut self, queued: Queued) {
        let waiting = PromptQueued {
            text: queued.text.clone(),
        };
        log(&self.stream, &waiting, queued.request.as_deref());
        self.queue.push_back(queued);
    }

    async fn steer(
        &mut self,
        session: &mut ActiveSession<'_, Agent>,
        turn: u32,
        queued: Queued,
    ) -> Prompted {
        self.flush();
        let params = json!({
            "sessionId": session.session_id(),
            "prompt": steering_blocks(
                with_excerpts(&queued.text, &queued.excerpts, read),
                &queued.pictures,
            ),
            "_meta": {"steering": {"idleBehavior": "promptRequired"}},
        });
        let steered = match UntypedMessage::new("_session/steering", params) {
            Ok(message) => session
                .connection()
                .send_request(message)
                .block_task()
                .await
                .is_ok_and(|reply| reply["outcome"] == "injected"),
            Err(_) => false,
        };
        if steered {
            let text = steered_text(&queued.text, &queued.excerpts, &queued.pictures);
            log(
                &self.stream,
                &Steered { turn, text },
                queued.request.as_deref(),
            );
            if !queued.pictures.is_empty() {
                let shown = PicturesSent {
                    turn,
                    pictures: queued.pictures.clone(),
                };
                log(&self.stream, &shown, queued.request.as_deref());
            }
            Prompted::Steered
        } else {
            self.wait(queued);
            Prompted::Queued
        }
    }

    async fn failed(&self, error: agent_client_protocol::Error) -> String {
        if let Some(found) = refusal(error.data.as_ref(), &error.message)
            && let Some(reason) = self.account.refused(found, &self.stream).await
        {
            return reason;
        }
        container::explained(
            error.to_string(),
            self.inside,
            self.provider.sign_in.as_deref(),
        )
    }

    fn finish(&mut self, ended: Result<String, String>) {
        self.flush();
        let Some(current) = self.current.take() else {
            return;
        };
        let spared = self.held.as_ref().map(|held| held.turn);
        self.end_children(PARENT_ENDED, spared);
        self.cancel_asks(spared);
        self.withdraw_all(spared);
        match ended {
            Ok(stop_reason) => {
                let cancelled = stop_reason == "cancelled";
                let took = current.started.elapsed();
                let duration_ms = U64(u64::try_from(took.as_millis()).unwrap_or(u64::MAX));
                let after = announce_after();
                if !after.is_zero() && took >= after && stop_reason != "cancelled" {
                    let ran = turn_done(
                        &self.stream,
                        &self.provider.name,
                        current.turn,
                        &current.prompt,
                        duration_ms,
                    );
                    mozaic_reactor::spawn(async move {
                        drop(mozaic_reactor::request(ATTENTION, &ran).await);
                    });
                }
                let finished = TurnFinished {
                    turn: current.turn,
                    stop_reason,
                    duration_ms,
                };
                log(&self.stream, &finished, None);
                if let Some(path) = self.moved_answer(&current, cancelled) {
                    self.places.clear();
                    self.show_answer(path);
                } else if opened_when_finished(cancelled, open_excerpts()) {
                    self.open_places(current.turn);
                } else {
                    self.places.clear();
                }
            }
            Err(reason) => {
                self.places.clear();
                log(
                    &self.stream,
                    &TurnInterrupted {
                        turn: current.turn,
                        reason,
                    },
                    None,
                );
            }
        }
        self.shared.borrow_mut().running = !self.queue.is_empty();
    }

    fn interrupt(&mut self, reason: &str) {
        self.flush();
        self.end_children(reason, None);
        self.cancel_asks(None);
        self.withdraw_all(None);
        let open = [
            self.current.take().map(|current| current.turn),
            self.held.take().map(|held| held.turn),
        ];
        for turn in open.into_iter().flatten() {
            let interrupted = TurnInterrupted {
                turn,
                reason: reason.to_owned(),
            };
            log(&self.stream, &interrupted, None);
        }
    }

    fn stream_live(&mut self, turn: u32, piece: &str) {
        let Some(current) = &mut self.current else {
            return;
        };
        let streamed = TextStreamed {
            key: turn.to_string(),
            offset: current.streamed,
            text: piece.to_owned(),
        };
        current.streamed += u32::try_from(piece.encode_utf16().count()).unwrap_or(u32::MAX);
        if let Err(reason) = mozaic_reactor::live(&self.stream, &streamed) {
            eprintln!("couldn't stream text: {reason}");
        }
    }

    fn flush(&mut self) {
        self.flush_at = None;
        let text = self.pending.take();
        let turn = self.current.as_ref().map(|current| current.turn);
        let turn = turn.or_else(|| self.held.as_ref().map(|held| held.turn));
        if let (Some(turn), Some(text)) = (turn, text) {
            gathered(&mut self.places, places_in(&text));
            if let Some(current) = self.current.as_mut().filter(|current| current.turn == turn) {
                current.answer.push_str(&text);
            }
            log(&self.stream, &TextAdded { turn, text }, None);
        }
    }

    fn moved_answer(&self, current: &Current, cancelled: bool) -> Option<String> {
        if cancelled || !long_answers_in_panels() || !answers::is_long(&current.answer) {
            return None;
        }
        let skill = answers::skill_of(&current.prompt)?;
        let folder = answers_folder(&self.stream, current.turn)?;
        let written = answers::written(&folder, skill, &current.answer)
            .inspect_err(|reason| eprintln!("couldn't write the answer: {reason}"))
            .ok()?;
        let path = written.to_string_lossy().into_owned();
        let moved = AnswerMoved {
            turn: current.turn,
            lines: answers::lines_in(&current.answer),
            path: path.clone(),
        };
        log(&self.stream, &moved, None);
        Some(path)
    }

    fn show_answer(&self, path: String) {
        let stream = self.stream.clone();
        mozaic_reactor::spawn(async move {
            drop(mozaic_reactor::request(&stream, &Show { path }).await);
        });
    }

    fn open_places(&mut self, turn: u32) {
        let places = std::mem::take(&mut self.places);
        if places.is_empty() {
            return;
        }
        let stream = self.stream.clone();
        let folder = self.last_cwd.clone();
        mozaic_reactor::spawn(async move {
            let texts: Vec<String> = places.iter().map(|place| place.path.clone()).collect();
            let found = looking::find_closest(&stream, &texts, &folder, turn, &home()).await;
            let mut opened: Vec<Place> = Vec::new();
            for (place, path) in places.into_iter().zip(found) {
                let Some(path) = path else {
                    continue;
                };
                let at = Place {
                    path,
                    line: place.line,
                };
                if !opened.contains(&at) {
                    opened.push(at);
                }
            }
            for Place { path, line } in opened {
                let at = OpenAt { path, line };
                drop(mozaic_reactor::request(&stream, &at).await);
            }
        });
    }

    fn session_update(&self, update: &Value) -> bool {
        match update["sessionUpdate"].as_str() {
            Some("current_mode_update") => {
                let mode = string(&update["currentModeId"]);
                log(&self.stream, &ModeChanged { mode }, None);
                true
            }
            Some("available_commands_update") => {
                let commands = offered(&update["availableCommands"]);
                log(&self.stream, &CommandsOffered { commands }, None);
                true
            }
            Some("config_option_update") => {
                let options = config_options(&update["configOptions"]);
                log(&self.stream, &OptionsChanged { options }, None);
                true
            }
            Some("usage_update") => {
                if let Some(usage) = usage(update) {
                    log(&self.stream, &UsageChanged { usage }, None);
                }
                true
            }
            _ => false,
        }
    }

    fn hear_usage(&self, update: &Value) {
        let found = readings(&update["_meta"][RATE_LIMIT]);
        if !found.is_empty() {
            self.account.heard(found, &self.stream);
        }
    }

    fn remember_run(&self, update: &Value) {
        let tool = format!("mcp__{ACTS}__{TERMINAL_RUN}");
        if let Some((terminal, command)) = ran_in_terminal(update, &tool, &self.stream) {
            let run = Run {
                call: string(&update["toolCallId"]),
                terminal,
                command,
                turn: self.current.as_ref().map(|current| current.turn),
                seen: Instant::now(),
                claimed: false,
            };
            remembered(&mut self.shared.borrow_mut().runs, run);
        }
    }

    async fn dispatch(&mut self, message: Dispatch) -> Acp<()> {
        let on = session_of(&message).unwrap_or_default();
        MatchDispatch::new(message)
            .if_notification(async |notification: SessionNotification| {
                self.update(&on, &wire(&notification.update));
                Ok(())
            })
            .await
            .if_request(
                async |request: RequestPermissionRequest,
                       responder: Responder<RequestPermissionResponse>| {
                    self.ask(&on, &wire(&request), responder)
                },
            )
            .await
            .if_request(
                async |request: CreateElicitationRequest,
                       responder: Responder<CreateElicitationResponse>| {
                    self.elicit(&on, &wire(&request), responder)
                },
            )
            .await
            .otherwise_ignore()
    }

    fn update(&mut self, on: &str, update: &Value) {
        if self.loading {
            return;
        }
        match update["sessionUpdate"].as_str() {
            Some("usage_update") => self.hear_usage(update),
            Some("subagent_update") => return self.subagent_update(on, update),
            Some("session_message") => return self.session_message(on, update),
            _ => {}
        }
        if on != self.session_id {
            return self.child_update(on, update);
        }
        if self.session_update(update) {
            return;
        }
        let Some(turn) = self.turn_for(update) else {
            return;
        };
        self.turn_update(turn, update);
        if self.current.is_none() && self.held.is_some() {
            self.idle_at = Some(Box::pin(mozaic_reactor::sleep(IDLE_MS)));
        }
    }

    fn turn_for(&mut self, update: &Value) -> Option<u32> {
        let kind = update["sessionUpdate"].as_str();
        if kind == Some("tool_call_update")
            && let Some(turn) = self.calls.turn_of(&string(&update["toolCallId"]))
        {
            return Some(turn);
        }
        let active = match (&self.current, &self.held) {
            (Some(current), _) => Some(current.turn),
            (None, Some(held)) => Some(held.turn),
            (None, None) => None,
        };
        let begins = matches!(kind, Some("tool_call" | "agent_message_chunk"));
        active.or_else(|| begins.then(|| self.hold()))
    }

    fn turn_update(&mut self, turn: u32, update: &Value) {
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                let Some(piece) = text(update) else {
                    return;
                };
                self.stream_live(turn, piece);
                if self.pending.push(piece) {
                    self.flush_at = Some(Box::pin(mozaic_reactor::sleep(FLUSH_MS)));
                }
            }
            Some("agent_thought_chunk") => {
                if self.murmur.due(Instant::now()) {
                    log(&self.stream, &ThoughtHeard { turn }, None);
                }
            }
            Some("plan") => self.plan(turn, &update["entries"]),
            Some("tool_call") => {
                self.flush();
                if let Some(current) = &mut self.current {
                    current.answer.clear();
                }
                self.places.clear();
                self.remember_run(update);
                self.plan(turn, &update["rawInput"]["todos"]);
                let tool = self.calls.called(turn, update, &self.last_cwd);
                log(&self.stream, &ToolCalled { turn, tool }, None);
            }
            Some("tool_call_update") => {
                self.remember_run(update);
                self.plan(turn, &update["rawInput"]["todos"]);
                let meta = self.provider.meta.as_ref();
                let (updated, done) = self.calls.updated(turn, update, &self.last_cwd, meta);
                if done {
                    self.flush();
                }
                if worth_logging(&updated) {
                    log(&self.stream, &updated, None);
                }
            }
            _ => {}
        }
    }

    fn go_idle(&mut self) {
        self.idle_at = None;
        self.flush();
        self.release();
    }

    fn plan(&mut self, turn: u32, list: &Value) {
        let Some(entries) = plan_entries(list) else {
            return;
        };
        if entries != self.planned {
            self.planned.clone_from(&entries);
            log(&self.stream, &PlanUpdated { turn, entries }, None);
        }
    }

    fn place(&mut self, on: &str) -> Option<(String, u32)> {
        if on == self.session_id {
            let turn = match (&self.current, &self.held) {
                (Some(current), _) => current.turn,
                (None, Some(held)) => held.turn,
                (None, None) => self.hold(),
            };
            return Some((self.stream.clone(), turn));
        }
        let cwd = self.last_cwd.clone();
        let child = self.children.get_mut(on)?;
        let title = child.title.clone();
        let turn = child.open(title, &cwd);
        Some((child.strm.clone(), turn))
    }

    fn hold(&mut self) -> u32 {
        let turn = self.next;
        self.next += 1;
        let opened = TurnOpened {
            turn,
            cwd: self.last_cwd.clone(),
        };
        log(&self.stream, &opened, None);
        self.held = Some(Held {
            turn,
            started: Instant::now(),
            cancelled: false,
        });
        turn
    }

    fn holds(&self, child: &Child) -> bool {
        let Some(held) = &self.held else {
            return false;
        };
        let in_held = |child: &Child| child.owner == self.stream && child.row == held.turn;
        in_held(child)
            || self
                .children
                .values()
                .any(|parent| parent.strm == child.owner && in_held(parent))
    }

    fn release(&mut self) {
        let Some(held) = &self.held else {
            return;
        };
        let working = self
            .children
            .values()
            .any(|child| child.owner == self.stream && child.row == held.turn && child.working());
        if working || self.calls.running_in(held.turn) {
            return;
        }
        let Some(held) = self.held.take() else {
            return;
        };
        let took = held.started.elapsed();
        let finished = TurnFinished {
            turn: held.turn,
            stop_reason: if held.cancelled {
                "cancelled"
            } else {
                "end_turn"
            }
            .to_owned(),
            duration_ms: U64(u64::try_from(took.as_millis()).unwrap_or(u64::MAX)),
        };
        let cancelled = held.cancelled;
        log(&self.stream, &finished, None);
        if cancelled {
            self.places.clear();
        } else {
            self.open_places(held.turn);
        }
    }

    fn subagent_update(&mut self, on: &str, update: &Value) {
        let id = string(&update["sessionId"]);
        if id.is_empty() || id == self.session_id {
            return;
        }
        if !self.children.contains_key(&id) {
            let Some(placed) = self.place(on) else {
                return;
            };
            self.adopt(&id, placed, update);
        }
        if let Some(state) = given(&update["state"]) {
            self.changed(&id, state);
        }
    }

    fn adopt(&mut self, id: &str, (owner, turn): (String, u32), update: &Value) {
        let strm = format!("{SUBAGENT}:{id}");
        let role = update["description"]
            .as_str()
            .filter(|role| !role.trim().is_empty())
            .map(ToOwned::to_owned);
        let title = subagent_title(update["title"].as_str(), role.as_deref());
        let next = interrupt_running(&strm, CUT_OFF);
        let began = SubagentBegan {
            parent: owner.clone(),
            session_id: id.to_owned(),
            title: title.clone(),
            role: role.clone(),
        };
        log(&strm, &began, None);
        let started = SubagentStarted {
            turn,
            session_id: id.to_owned(),
            strm: strm.clone(),
            title: title.clone(),
            role,
            cwd: update["cwd"].as_str().map(ToOwned::to_owned),
        };
        log(&owner, &started, None);
        self.shared
            .borrow_mut()
            .subagents
            .insert(strm.clone(), id.to_owned());
        let child = Child {
            strm,
            owner,
            row: turn,
            title,
            state: SubagentState::Running,
            turn: None,
            next,
            calls: Calls::default(),
            pending: Pending::default(),
            asks: Vec::new(),
            tools: 0,
            latest: String::new(),
            last_tool: None,
            due: false,
            cost: None,
        };
        self.children.insert(id.to_owned(), child);
    }

    fn changed(&mut self, id: &str, state: &Value) {
        let reported = reported(state);
        let Some(child) = self.children.get_mut(id) else {
            return;
        };
        if child.state != reported.state || reported.reason.is_some() {
            child.state = reported.state;
            let changed = SubagentChanged {
                session_id: id.to_owned(),
                state: reported.state,
                reason: reported.reason,
            };
            log(&child.owner, &changed, None);
        }
        if let Some(ended) = reported.ended {
            self.end_child(id, ended);
        }
        self.release();
    }

    fn end_child(&mut self, id: &str, ended: Ended) {
        let Some(child) = self.children.get_mut(id) else {
            return;
        };
        child.report(id);
        child.close(ended);
        let asks = std::mem::take(&mut child.asks);
        for ask in asks {
            self.answer(&ask, None, None);
        }
    }

    fn end_children(&mut self, reason: &str, spared: Option<u32>) {
        let open: Vec<String> = self
            .children
            .iter()
            .filter(|(_, child)| child.turn.is_some())
            .filter(|(_, child)| spared.is_none() || !self.holds(child))
            .map(|(id, _)| id.clone())
            .collect();
        for id in open {
            self.end_child(&id, Ended::Interrupted(reason.to_owned()));
        }
    }

    fn session_message(&mut self, on: &str, update: &Value) {
        let recipient = string(&update["recipientSessionId"]);
        if recipient != on || string(&update["messageId"]).ends_with(LAUNCHED) {
            return;
        }
        let text = said_text(&update["content"]);
        let sender = string(&update["senderSessionId"]);
        let cwd = self.last_cwd.clone();
        if let Some(child) = self.children.get_mut(&recipient) {
            match &child.turn {
                Some(opened) => {
                    let steered = Steered {
                        turn: opened.turn,
                        text,
                    };
                    log(&child.strm, &steered, None);
                }
                None => {
                    child.open(text, &cwd);
                }
            }
        } else if let Some(child) = self.children.get_mut(&sender) {
            if let Some(pending) = child
                .pending
                .take()
                .filter(|pending| pending.trim() != text.trim())
            {
                child.pending.push(&pending);
                child.flush();
            }
            child.pending.push(&text);
            child.flush();
        }
    }

    fn child_update(&mut self, on: &str, update: &Value) {
        let cwd = self.last_cwd.clone();
        let meta = self.provider.meta.clone();
        let Some(child) = self.children.get_mut(on) else {
            return;
        };
        match update["sessionUpdate"].as_str() {
            Some("usage_update") => {
                if let Some(cost) = usage(update).and_then(|usage| usage.cost)
                    && child.cost != Some(cost.amount.0)
                {
                    child.cost = Some(cost.amount.0);
                    let session_id = on.to_owned();
                    log(&self.stream, &SubagentCost { session_id, cost }, None);
                }
                return;
            }
            Some("agent_message_chunk") => {
                if let Some(piece) = text(update) {
                    child.pending.push(piece);
                }
            }
            Some("tool_call") => {
                child.flush();
                let title = child.title.clone();
                let turn = child.open(title, &cwd);
                let tool = child.calls.called(turn, update, &cwd);
                child.noted(&tool.id, update);
                log(&child.strm, &ToolCalled { turn, tool }, None);
            }
            Some("tool_call_update") => {
                let Some(turn) = child.turn.as_ref().map(|opened| opened.turn) else {
                    return;
                };
                let (updated, _) = child.calls.updated(turn, update, &cwd, meta.as_ref());
                if updated.id == child.latest && updated.title.is_some() {
                    child.noted(&updated.id, update);
                }
                if worth_logging(&updated) {
                    log(&child.strm, &updated, None);
                }
            }
            _ => return,
        }
        self.remember_run(update);
        if child_due(&self.children) && self.progress_at.is_none() {
            self.progress_at = Some(Box::pin(mozaic_reactor::sleep(PROGRESS_MS)));
        }
    }

    fn report_progress(&mut self) {
        self.progress_at = None;
        for (id, child) in &mut self.children {
            child.report(id);
        }
    }

    fn ask(
        &mut self,
        on: &str,
        request: &Value,
        responder: Responder<RequestPermissionResponse>,
    ) -> Acp<()> {
        self.flush();
        let Some(turn) = self.asking_turn(on) else {
            return responder.respond(RequestPermissionResponse::new(
                RequestPermissionOutcome::Cancelled,
            ));
        };
        let child = (on != self.session_id)
            .then(|| self.children.get(on))
            .flatten()
            .map(|child| {
                let opened = child.turn.as_ref().map(|opened| opened.turn);
                (child.strm.clone(), opened, child.title.clone())
            });
        self.asked += 1;
        let ask = format!("{turn}-{}", self.asked);
        let options: Vec<AskOption> = request["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|option| AskOption {
                id: string(&option["optionId"]),
                name: string(&option["name"]),
                kind: string(&option["kind"]),
            })
            .collect();
        self.shared.borrow_mut().asks.insert(
            ask.clone(),
            options.iter().map(|option| option.id.clone()).collect(),
        );
        let tool = &request["toolCall"];
        let cwd = self.last_cwd.clone();
        let preview = previewed(&tool["rawInput"], |path| {
            std::fs::read_to_string(Path::new(&cwd).join(path)).ok()
        });
        let changes = match preview {
            Some(change) => Some(kept(vec![change])),
            None => has_diff(&tool["content"]).then(|| file_changes(&tool["content"])),
        };
        let (shown_on, shown_turn) = match &child {
            Some((strm, opened, _)) => (strm.clone(), *opened),
            None => (self.stream.clone(), Some(turn)),
        };
        if let (Some(changes), Some(shown_turn)) = (changes, shown_turn) {
            let previewed = ToolUpdated {
                turn: shown_turn,
                id: string(&tool["toolCallId"]),
                title: None,
                status: None,
                input: None,
                output: None,
                explanation: None,
                changes: Some(changes),
            };
            log(&shown_on, &previewed, None);
        }
        let asked = match &child {
            Some((_, _, title)) => Ask {
                ask: ask.clone(),
                tool: on.to_owned(),
                title: format!("{title}: {}", string(&tool["title"])),
                options,
            },
            None => Ask {
                ask: ask.clone(),
                tool: string(&tool["toolCallId"]),
                title: string(&tool["title"]),
                options,
            },
        };
        if let Some(child) = self.children.get_mut(on) {
            child.asks.push(ask.clone());
        }
        let raise = approval(&self.stream, &self.provider.name, &asked);
        log(&self.stream, &PermissionAsked { turn, ask: asked }, None);
        mozaic_reactor::spawn(async move {
            drop(mozaic_reactor::request(ATTENTION, &raise).await);
        });
        self.asks.insert(ask, responder);
        Ok(())
    }

    fn answer(&mut self, ask: &str, chosen: Option<String>, request: Option<&str>) {
        let Some(responder) = self.asks.remove(ask) else {
            return;
        };
        self.shared.borrow_mut().asks.remove(ask);
        let clear = Clear {
            key: signal_key(&self.stream, ask),
        };
        mozaic_reactor::spawn(async move {
            drop(mozaic_reactor::request(ATTENTION, &clear).await);
        });
        let outcome = match &chosen {
            Some(option) => {
                RequestPermissionOutcome::Selected(SelectedPermissionOutcome::new(option.clone()))
            }
            None => RequestPermissionOutcome::Cancelled,
        };
        if let Err(error) = responder.respond(RequestPermissionResponse::new(outcome)) {
            eprintln!("couldn't answer {ask}: {error}");
        }
        let Some(turn) = asked_in(ask) else {
            return;
        };
        let answered = PermissionAnswered {
            turn,
            ask: ask.to_owned(),
            chosen,
        };
        log(&self.stream, &answered, request);
    }

    fn asking_turn(&self, on: &str) -> Option<u32> {
        self.children
            .get(on)
            .filter(|child| child.owner == self.stream)
            .map(|child| child.row)
            .or_else(|| self.current.as_ref().map(|current| current.turn))
            .or_else(|| self.held.as_ref().map(|held| held.turn))
    }

    fn cancel_asks(&mut self, spared: Option<u32>) {
        let asks: Vec<String> = self
            .asks
            .keys()
            .filter(|ask| spared.is_none_or(|turn| asked_in(ask) != Some(turn)))
            .cloned()
            .collect();
        for ask in asks {
            self.answer(&ask, None, None);
        }
    }

    fn elicit(
        &mut self,
        on: &str,
        request: &Value,
        responder: Responder<CreateElicitationResponse>,
    ) -> Acp<()> {
        self.flush();
        let turn = self.asking_turn(on);
        let ask = format!("{}-{}", turn.unwrap_or_default(), self.asked + 1);
        let Some(mut fields) = asked_questions(request, &ask) else {
            return responder.respond_with_error(agent_client_protocol::Error::method_not_found());
        };
        if self.children.contains_key(on) {
            for field in &mut fields {
                on.clone_into(&mut field.question.tool);
            }
        }
        let Some(turn) = turn else {
            return responder.respond(CreateElicitationResponse::new(ElicitationAction::Cancel));
        };
        self.asked += 1;
        for Field { question, .. } in &fields {
            self.shared
                .borrow_mut()
                .questions
                .insert(question.question.clone(), question.clone());
            let raise = question_signal(&self.stream, question);
            let asked = QuestionAsked {
                turn,
                question: question.clone(),
            };
            log(&self.stream, &asked, None);
            mozaic_reactor::spawn(async move {
                drop(mozaic_reactor::request(ATTENTION, &raise).await);
            });
        }
        let (watching, unwatched) = oneshot::channel::<()>();
        let cancellation = responder.cancellation();
        let withdrawing = self.withdrawing.clone();
        let withdrawn = ask.clone();
        mozaic_reactor::spawn(async move {
            let cancelled = Box::pin(cancellation.cancelled());
            if let Either::Left(_) = future::select(cancelled, unwatched).await {
                drop(withdrawing.unbounded_send(withdrawn));
            }
        });
        let elicited = Elicited {
            turn,
            responder,
            fields,
            answers: HashMap::new(),
            _watching: watching,
        };
        self.elicited.insert(ask, elicited);
        Ok(())
    }

    fn settle_question(
        &mut self,
        ask: &str,
        question: &str,
        answer: QuestionAnswer,
        caused_by: Option<&str>,
    ) {
        let Some(elicited) = self.elicited.get_mut(ask) else {
            return;
        };
        let first = match elicited.answers.get(question) {
            Some(settled) if *settled == answer => return,
            settled => settled.is_none(),
        };
        elicited.answers.insert(question.to_owned(), answer.clone());
        if first {
            let clear = Clear {
                key: signal_key(&self.stream, question),
            };
            mozaic_reactor::spawn(async move {
                drop(mozaic_reactor::request(ATTENTION, &clear).await);
            });
        }
        let answered = QuestionAnswered {
            turn: elicited.turn,
            question: question.to_owned(),
            answer,
        };
        log(&self.stream, &answered, caused_by);
    }

    fn answer_question(&mut self, question: &str, answer: QuestionAnswer, request: &str) {
        let Some(ask) = self
            .elicited
            .iter()
            .find(|(_, elicited)| {
                elicited
                    .fields
                    .iter()
                    .any(|field| field.question.question == question)
            })
            .map(|(ask, _)| ask.clone())
        else {
            return;
        };
        self.settle_question(&ask, question, answer, Some(request));
        let done = self
            .elicited
            .get(&ask)
            .is_some_and(|elicited| elicited.answers.len() == elicited.fields.len());
        let Some(elicited) = done.then(|| self.elicited.remove(&ask)).flatten() else {
            return;
        };
        self.forget(&elicited);
        let content =
            accepted(elicited.fields.iter().filter_map(|field| {
                Some((field, elicited.answers.get(&field.question.question)?))
            }));
        let content: BTreeMap<String, ElicitationContentValue> =
            serde_json::from_value(Value::Object(content)).unwrap_or_default();
        let action = ElicitationAction::Accept(ElicitationAcceptAction::new().content(content));
        let reply = elicited
            .responder
            .respond(CreateElicitationResponse::new(action));
        if let Err(error) = reply {
            eprintln!("couldn't answer {ask}'s questions: {error}");
        }
    }

    fn withdraw(&mut self, ask: &str) {
        let waiting: Vec<String> = self.elicited.get(ask).map_or_else(Vec::new, |elicited| {
            elicited
                .fields
                .iter()
                .map(|field| field.question.question.clone())
                .filter(|question| !elicited.answers.contains_key(question))
                .collect()
        });
        for question in waiting {
            self.settle_question(ask, &question, QuestionAnswer::Cancelled, None);
        }
        let Some(elicited) = self.elicited.remove(ask) else {
            return;
        };
        self.forget(&elicited);
        let cancelled = CreateElicitationResponse::new(ElicitationAction::Cancel);
        if let Err(error) = elicited.responder.respond(cancelled) {
            eprintln!("couldn't withdraw {ask}'s questions: {error}");
        }
    }

    fn forget(&self, elicited: &Elicited) {
        let mut shared = self.shared.borrow_mut();
        for field in &elicited.fields {
            shared.questions.remove(&field.question.question);
        }
    }

    fn withdraw_all(&mut self, spared: Option<u32>) {
        let asks: Vec<String> = self
            .elicited
            .iter()
            .filter(|(_, elicited)| spared != Some(elicited.turn))
            .map(|(ask, _)| ask.clone())
            .collect();
        for ask in asks {
            self.withdraw(&ask);
        }
    }
}

fn asked_in(ask: &str) -> Option<u32> {
    ask.split('-').next()?.parse().ok()
}

fn child_due(children: &HashMap<String, Child>) -> bool {
    children.values().any(|child| child.due)
}
