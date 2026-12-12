use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::mozaic_agent::{
    AddToPrompt, AddToPromptReply, AgentListed, AgentWanted, AgentWantedReply, Agents, AgentsReply,
    AnswerAsk, AnswerAskReply, AnswerChanged, AnswerDue, AnswerHeard, AnswerQuestion,
    AnswerQuestionReply, AskAbout, AskAboutCommand, AskAboutCommandReply, AskAboutReply,
    AskInThread, AskInThreadReply, AskedQuestion, Attach, AttachCapture, AttachCaptureReply,
    AttachPicture, AttachPictureReply, AttachReply, AttachedExcerpt, AttachedExcerpts,
    AttachedPicture, AttachedPictures, Attachment, AttachmentsSent, AutomaticPicked,
    AutomaticProvider, Cancel, CancelCarryOn, CancelCarryOnReply, CancelReply, CarryOnCancelled,
    CarryOnDismissed, CarryOnNow, CarryOnNowReply, CarryingOn, ChangeAnswer, ChangeAnswerReply,
    ChooseProvider, ChooseProviderReply, ChosenProvider, ClaudeState, ClaudeTarget,
    ClaudeTargetReply, Claudes, ClaudesReply, ClearOpened, ClearOpenedReply, CommandFinished,
    CommandMenu, CommandMenuReply, CommandStarted, CommandsRunning, ConfigSet, CopyAsContext,
    CopyAsContextReply, CurrentProvider, CurrentSession, DefaultProvider, Detach, DetachReply,
    EndSession, EndSessionReply, Excerpt, ExcerptAttached, ExcerptDetached, LatestSaid,
    LinkTerminal, LinkTerminalReply, LongSkillAnswers, MemoryPressure, MemoryReading,
    MessageAnswered, MessageSent, NoteOpened, NoteOpenedReply, OfferedCommands, OpenSendTo,
    OpenSendToReply, OpenedSeen, PanelOpened, PickSendTo, PickSendToReply, Picture,
    PictureAttached, Prompt, PromptReply, Prompted, Prompts, Provider, ProviderChoices,
    ProviderChoicesReply, ProviderChosen, ProviderPick, ProviderPicks, ProviderPicksReply,
    ProviderReady, ProviderStatuses, ProviderWanted, Providers, ProvidersListed, Question,
    QuestionAnswer, Reactor, RecentPrompts, RecentPromptsReply, ResolvePath, ResolvePathReply,
    ResumeAtStart, ResumeWanted, ResumeWantedReply, RetryStart, RetryStartReply, SaidAt, SendDone,
    SendFromCard, SendFromCardReply, SendOpened, SendPicked, SendTo, SendToAbout, SendToAboutReply,
    SendToReply, SessionDownHow, SessionEnded, SessionMemory, SessionMemoryReply, SessionOptions,
    SessionOptionsReply, SessionStopped, Sessions, SessionsPrinted, SessionsPrintedReply,
    SetOption, SetOptionReply, Settings, SkillMenu, SkillMenuReply, StartFresh, StartFreshReply,
    StartSendTo, StartSendToReply, StopSession, StopSessionReply, StoppedSession, StreamProvider,
    SubagentPart, SubagentText, SubagentTextReply, TellClaude, TellClaudeReply, ThreadAgent,
    ThreadAnswered, ThreadQuestion, ThreadTarget, ThreadTargetReply, ToolLines, ToolText,
    ToolTextReply, TurnFinished, TurnInterrupted, TurnStatus, WhenShellMoves, WouldCutOff,
};
use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use futures::channel::oneshot;
use futures::future::{self, Either};
use futures::{StreamExt, pin_mut};
use mozaic_attention::{Clear, Raise, Severity};
use mozaic_pty::{ContentRef, InputSent, InputWanted, OutputPiped};
use mozaic_reactor::{Restarted, Showing};
use mozaic_terminal::excerpt::{excerpt, page_lines};
use mozaic_terminal::{BlockFinished, BlockStarted, FindBlock, SessionReason};
use mozaic_ui::{Does, Entry, Item, Selection, Sent};
use mozaic_wit_json::{Answer, Event, Request, U64, WitResult};
use mozaic_workspace::{LinkPanel, Links, Workspace, Workspaces};
use serde_json::json;

use crate::account::Account;
use crate::agents::{self, Terminal};
use crate::attaching;
use crate::choosing::{self, Offers};
use crate::claudes::{Holding, Standing, printed};
use crate::excerpt::excerpt_label;
use crate::guard::Guard;
use crate::looking;
use crate::memory::{Known, group_in, groups, pid_file, readings};
use crate::names::{CARD_KEY, claude_in, is_thread};
use crate::questions::turn_of;
use crate::restart::{STARTED, cause};
use crate::session;
use crate::sessions;
use crate::skills::{self, Places};
use crate::stopping::{self, Live, gave_way, give_way, over_cap, refusal, room, working_over};
use crate::turn::{
    Pointed, Run, TERMINAL, again, asked_terminal, attached_key, changed_note, claimed, copied,
    folder_name, holding, looking_at, offered_options, pointed_at, prompted, provider_choices,
    provider_picks, renews, replied, reply_source, reply_text, selected, subagent_said, told,
    tool_text, unavailable,
};

pub const PROVIDERS: &str = crate::mozaic_agent::PACKAGE;
const CLEARED: &str = "the terminal was cleared";
const WORKSPACES: &str = mozaic_workspace::PACKAGE;
const EXCERPT: &str = "excerpt";
const NO_TERMINAL: &str = "There's no terminal in this workspace to ask";
const CLOSED: &str = "the terminal closed";
const SET_WITHIN: Duration = Duration::from_secs(10);
const ENDED: &str = "this terminal's agent session has ended";
const NOT_RESUMED: &str = "it wasn't running when agent restarted";
const PREFIX: &str = "@";
const UNNAMED: &str = "your agent";
const PIPED: &str = "piped-output";
const ASKED_ABOUT: &str = "command-output";
const GONE: &str = "that command is gone from this terminal";
const NO_REPLY: &str = "that reply is gone from this terminal";
const NOTHING: &str = "There's nothing here to point at";
const TOOL_LINES: u32 = 500;
const PS: &str = "/bin/ps";
const PS_ARGS: [&str; 2] = ["-axo", "pgid=,rss="];
const PS_WITHIN_MS: u32 = 5_000;
const YOU_STOPPED: &str = "you stopped it";
const YOU_ENDED: &str = "you ended it";
const STILL_STOPPING: &str =
    "this terminal's agent session is still stopping, so try again in a moment";
const NO_SESSION: &str = "there's no agent session in this terminal";
pub const TOO_MANY: &str = "too many live sessions";
const ATTENTION: &str = mozaic_attention::PACKAGE;
const OVER_CAP: &str = "live-sessions-over";
const GAVE_WAY: &str = "live-sessions-stopped";

pub enum Command {
    Prompt {
        request: String,
        text: String,
        cwd: String,
        attachment: Option<Attachment>,
        excerpts: Vec<Excerpt>,
        pictures: Vec<Picture>,
        from_agent: Option<Sender>,
        settled: oneshot::Sender<Prompted>,
    },
    Cancel,
    CarryOn(u32),
    StopSubagent(String),
    Answer {
        request: String,
        ask: String,
        chosen: Option<String>,
    },
    AnswerQuestion {
        request: String,
        question: String,
        answer: QuestionAnswer,
    },
    SetOption {
        request: String,
        id: String,
        value: ConfigSet,
    },
    Watched(bool),
}

fn settings() -> Settings {
    mozaic_reactor::settings_or(Settings::defaults)
}

pub fn chosen_provider() -> String {
    settings().provider
}

pub fn when_shell_moves() -> WhenShellMoves {
    settings().when_shell_moves
}

pub fn inside_containers() -> bool {
    settings().inside_containers
}

pub fn quiet_reads() -> bool {
    settings().quiet_reads
}

pub fn mozaic_tools() -> bool {
    settings().mozaic_tools
}

pub fn name_opened_panels() -> bool {
    settings().name_opened_panels
}

pub fn open_excerpts() -> bool {
    settings().open_excerpts
}

pub fn carry_on() -> bool {
    settings().carry_on_a_cut_off_turn
}

pub fn carry_on_after() -> Duration {
    Duration::from_secs(u64::from(settings().carry_on_after))
}

pub fn stop_idle_after() -> u32 {
    settings().stop_idle_after
}

pub fn live_sessions() -> u32 {
    settings().live_sessions
}

pub fn stop_under_pressure() -> MemoryPressure {
    settings().stop_under_pressure
}

fn resume_at_start() -> ResumeAtStart {
    settings().resume_at_start
}

fn tell_when_commands_finish() -> bool {
    settings().tell_when_commands_finish
}

pub fn long_answers_in_panels() -> bool {
    settings().long_skill_answers == LongSkillAnswers::InAPanel
}

pub fn answers_folder(stream: &str, turn: u32) -> Option<std::path::PathBuf> {
    let cache = std::env::var("MOZAIC_EXTENSION_CACHE").ok()?;
    let terminal: String = stream
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    Some(
        Path::new(&cache)
            .join("answers")
            .join(format!("{terminal}-{turn}")),
    )
}

pub fn announce_after() -> Duration {
    Duration::from_secs(u64::from(settings().announce_after))
}

#[derive(Default)]
pub enum Phase {
    #[default]
    Starting,
    Ready {
        steering: bool,
    },
    Failed {
        commands: UnboundedReceiver<Command>,
    },
    Ended,
}

struct Handed {
    text: String,
    cwd: String,
    attachment: Option<Attachment>,
    excerpts: Vec<Excerpt>,
    pictures: Vec<Picture>,
    from_agent: Option<Sender>,
}

pub struct Sender {
    pub preface: Option<String>,
    pub terminal: String,
    pub name: String,
    pub reply: bool,
    pub answer: bool,
}

#[derive(Default)]
pub struct Shared {
    pub cwd: String,
    pub phase: Phase,
    pub running: bool,
    pub asks: HashMap<String, Vec<String>>,
    pub questions: HashMap<String, Question>,
    pub ending: Option<String>,
    pub images: Option<bool>,
    pub gone: Option<oneshot::Sender<()>>,
    pub runs: Vec<Run>,
    pub subagents: HashMap<String, String>,
    pub restart: Option<String>,
    pub busy: bool,
    pub resumable: bool,
    pub stopping: Option<String>,
    pub local_only: bool,
    pub idle: bool,
    pub heard: Option<Instant>,
    pub press: Option<UnboundedSender<Nudge>>,
}

pub enum Nudge {
    Pressure,
    Settings,
    GiveWay(u32),
}

impl Shared {
    pub fn live(&self) -> bool {
        matches!(self.phase, Phase::Starting | Phase::Ready { .. })
            && self.stopping.is_none()
            && self.ending.is_none()
            && self.press.as_ref().is_some_and(|press| !press.is_closed())
    }

    pub fn quiet_ms(&self, now: Instant) -> u64 {
        self.heard.map_or(0, |heard| {
            u64::try_from(now.saturating_duration_since(heard).as_millis()).unwrap_or(u64::MAX)
        })
    }
}

struct Stream {
    commands: UnboundedSender<Command>,
    waiting: Option<UnboundedReceiver<Command>>,
    shared: Rc<RefCell<Shared>>,
    wants: String,
    on: Option<Provider>,
}

impl Stream {
    fn alive(&self) -> bool {
        !matches!(self.shared.borrow().phase, Phase::Ended)
    }

    fn send(&self, command: Command) -> Result<(), String> {
        self.commands
            .unbounded_send(command)
            .map_err(|_| ENDED.to_owned())
    }
}

enum Switch {
    Idle,
    Busy,
    Starting,
    Failed,
}

struct Watched {
    claude: String,
    command: String,
    cwd: String,
    block: U64,
    started: Instant,
}

fn ended(watched: &Watched, exit_code: Option<i32>, duration_ms: U64, caused_by: Option<&str>) {
    let finished = CommandFinished {
        block: watched.block,
        exit_code,
        duration_ms,
    };
    if let Err(reason) = mozaic_reactor::emit(&watched.claude, &finished, caused_by) {
        eprintln!("couldn't log a command finishing: {reason}");
    }
}

fn unseen(watched: &Watched, caused_by: &str) {
    let took = u64::try_from(watched.started.elapsed().as_millis()).unwrap_or(u64::MAX);
    ended(watched, None, U64(took), Some(caused_by));
}

struct Retiring {
    gone: oneshot::Receiver<()>,
    stopping: bool,
    shared: Rc<RefCell<Shared>>,
}

#[derive(Default)]
pub struct Agent {
    offers: Offers,
    seeded: bool,
    defaults: HashMap<String, String>,
    listed: HashMap<String, (Vec<ProviderPick>, Option<String>)>,
    streams: HashMap<String, Stream>,
    retiring: HashMap<String, Retiring>,
    last_asked: Option<String>,
    messages: HashMap<String, (u32, u32)>,
    watching: HashMap<String, Watched>,
    account: Option<Account>,
    guard: Guard,
    over: Option<usize>,
}

pub(crate) fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn terminal_cwd(terminal: &str) -> Option<String> {
    mozaic_reactor::query(terminal, &mozaic_terminal::CurrentSession {})
        .ok()
        .flatten()
        .map(|session| session.cwd)
}

fn terminal_name(terminal: &str) -> String {
    terminal_cwd(terminal).map_or_else(|| "terminal".to_owned(), |cwd| folder_name(&cwd, &home()))
}

fn shell_open(terminal: &str) -> bool {
    mozaic_reactor::query(terminal, &mozaic_terminal::CurrentSession {})
        .ok()
        .flatten()
        .is_some_and(|session| !session.ended)
}

pub fn panel_name(terminal: &str) -> String {
    terminal_cwd(terminal).map_or_else(String::new, |cwd| folder_name(&cwd, &home()))
}

pub fn workspace_name(panel: &str) -> String {
    workspace_of(panel).map_or_else(|_| String::new(), |workspace| workspace.name)
}

fn agent_details(terminal: &str) -> Option<Terminal> {
    let folder = terminal_cwd(terminal)?;
    let state = mozaic_reactor::query(terminal, &ClaudeState {})
        .ok()
        .flatten()
        .map(|progress| progress.label);
    Some(Terminal { folder, state })
}

fn agents_near(near: Option<&str>) -> Result<Vec<AgentListed>, String> {
    let workspaces = mozaic_reactor::query(WORKSPACES, &Workspaces {})?;
    Ok(agents::listed(&workspaces, near, &home(), agent_details))
}

fn quoted_text(stream: &str, quote: &str) -> Result<Excerpt, String> {
    let name = agents_near(Some(stream))?
        .into_iter()
        .find(|agent| agent.terminal == stream)
        .map_or_else(
            || "another agent".to_owned(),
            |agent| claude_in(&agent.name),
        );
    Ok(Excerpt {
        path: String::new(),
        first_line: None,
        last_line: None,
        text: Some(mozaic_reactor::content::put(EXCERPT, quote.as_bytes())?),
        source: Some(format!("{name}'s quote")),
    })
}

fn workspace_of(panel: &str) -> Result<Workspace, String> {
    holding(mozaic_reactor::query(WORKSPACES, &Workspaces {})?, panel)
        .ok_or_else(|| NO_TERMINAL.to_owned())
}

fn attach_to(stream: &str, excerpt: Excerpt, caused_by: &str) -> Result<(), String> {
    let attached = ExcerptAttached {
        attached: AttachedExcerpt {
            key: attached_key(&excerpt),
            excerpt,
        },
    };
    mozaic_reactor::emit(stream, &attached, Some(caused_by))
}

fn kept_picture(path: &str, name: Option<&str>) -> Result<Picture, String> {
    let bytes = std::fs::read(path).map_err(|error| format!("Couldn't read {path}: {error}"))?;
    let mime = attaching::vetted(&bytes)?;
    Ok(Picture {
        name: attaching::name_of(path, name),
        mime: mime.to_owned(),
        image: mozaic_reactor::content::put(attaching::KIND, &bytes)?,
    })
}

fn attach_picture_to(stream: &str, picture: Picture, caused_by: &str) -> Result<(), String> {
    let held = mozaic_reactor::query(stream, &AttachedPictures {})?;
    let key = attaching::key_of(&picture);
    if held.iter().any(|each| each.key == key) {
        return Ok(());
    }
    attaching::room_for(
        &held,
        usize::try_from(picture.image.bytes.0).unwrap_or(usize::MAX),
    )?;
    let attached = PictureAttached {
        attached: AttachedPicture { key, picture },
    };
    mozaic_reactor::emit(stream, &attached, Some(caused_by))
}

impl Agent {
    fn account(&mut self) -> Account {
        self.account.get_or_insert_with(Account::start).clone()
    }

    fn shown(&mut self, selection: &Selection) -> Result<(Option<String>, String), String> {
        match pointed_at(selection) {
            Pointed::Here(source) => Ok((source, selection.text.clone())),
            Pointed::Clicked(source) => Ok((Some(source), String::new())),
            Pointed::Nothing => Err(NOTHING.to_owned()),
            Pointed::Command(block) => {
                let found = mozaic_reactor::query(&selection.panel, &FindBlock { block })?
                    .ok_or_else(|| GONE.to_owned())?;
                let source = mozaic_quote::command(&found.command, &found.cwd, found.exit_code);
                Ok((Some(source), trimmed(&found.pages, found.dropped)?.text))
            }
            Pointed::Reply(seq) => {
                let said = mozaic_reactor::query(&selection.panel, &SaidAt { seq: U64(seq) })?
                    .ok_or_else(|| NO_REPLY.to_owned())?;
                let source = reply_source(&self.name(&selection.panel, "the agent"), &said.prompt);
                Ok((Some(source), reply_text(&said.texts)))
            }
        }
    }

    fn stored(&mut self, selection: &Selection) -> Result<Excerpt, String> {
        let (source, text) = self.shown(selection)?;
        let text = if text.is_empty() {
            None
        } else {
            Some(mozaic_reactor::content::put(EXCERPT, text.as_bytes())?)
        };
        Ok(selected(selection, source, text))
    }

    fn end(&mut self, stream: &str, reason: String) {
        self.stopping_by_itself(stream);
        if self.streams.contains_key(stream) {
            self.retire(stream, reason, false);
            self.recount();
        } else if let Some(shared) = self.winding_down(stream) {
            shared.borrow_mut().ending = Some(reason);
        } else if let Err(error) = end_stopped(stream, &reason) {
            eprintln!("couldn't end the stopped session in {stream}: {error}");
        }
    }

    fn retire(&mut self, stream: &str, reason: String, stopping: bool) {
        if let Some(entry) = self.streams.remove(stream) {
            {
                let mut shared = entry.shared.borrow_mut();
                if stopping {
                    shared.stopping = Some(reason);
                } else {
                    shared.ending = Some(reason);
                }
            }
            self.retired(stream, &entry, stopping);
        }
    }

    fn retired(&mut self, stream: &str, entry: &Stream, stopping: bool) {
        let (gone, retired) = oneshot::channel();
        entry.shared.borrow_mut().gone = Some(gone);
        let retiring = Retiring {
            gone: retired,
            stopping,
            shared: Rc::clone(&entry.shared),
        };
        self.retiring.insert(stream.to_owned(), retiring);
    }

    fn stopping_by_itself(&mut self, stream: &str) {
        let stopping = self
            .streams
            .get(stream)
            .is_some_and(|entry| entry.alive() && entry.shared.borrow().stopping.is_some());
        if let Some(entry) = stopping.then(|| self.streams.remove(stream)).flatten() {
            self.retired(stream, &entry, true);
        }
    }

    fn winding_down(&mut self, stream: &str) -> Option<Rc<RefCell<Shared>>> {
        if !self.still_retiring(stream) {
            return None;
        }
        self.retiring
            .get(stream)
            .filter(|retiring| retiring.stopping)
            .map(|retiring| Rc::clone(&retiring.shared))
    }

    fn still_retiring(&mut self, stream: &str) -> bool {
        let pending = self
            .retiring
            .get_mut(stream)
            .is_some_and(|retiring| matches!(retiring.gone.try_recv(), Ok(None)));
        if !pending {
            self.retiring.remove(stream);
        }
        pending
    }

    fn before(&mut self, stream: &str) -> Option<oneshot::Receiver<()>> {
        self.retiring.remove(stream).map(|retiring| retiring.gone)
    }

    fn standing(&self, stream: &str) -> Result<stopping::Standing, String> {
        let entry = self.existing(stream)?;
        let shared = entry.shared.borrow();
        if matches!(shared.phase, Phase::Failed { .. }) {
            return Err(NO_SESSION.to_owned());
        }
        Ok(stopping::Standing {
            starting: matches!(shared.phase, Phase::Starting),
            resumable: shared.resumable,
            running: shared.running,
            busy: shared.busy,
            asking: !shared.asks.is_empty() || !shared.questions.is_empty(),
            watched: self
                .watching
                .values()
                .any(|watched| watched.claude == stream),
        })
    }

    fn stop(&mut self, stream: &str, reason: &str) -> Result<(), String> {
        self.stopping_by_itself(stream);
        if self.still_retiring(stream) {
            return Err(STILL_STOPPING.to_owned());
        }
        let name = self.name(stream, UNNAMED);
        let standing = self.standing(stream)?;
        if let Some(refused) = refusal(&standing, &name) {
            return Err(refused);
        }
        self.retire(stream, reason.to_owned(), true);
        self.recount();
        Ok(())
    }

    fn live_besides(&self, stream: &str) -> Vec<String> {
        self.streams
            .iter()
            .filter(|(strm, entry)| *strm != stream && entry.shared.borrow().live())
            .map(|(strm, _)| strm.clone())
            .collect()
    }

    fn stoppable(&self, stream: &str) -> bool {
        let idle = self
            .streams
            .get(stream)
            .is_some_and(|entry| entry.shared.borrow().idle);
        idle && self
            .standing(stream)
            .is_ok_and(|standing| refusal(&standing, UNNAMED).is_none())
    }

    fn make_room(&mut self, stream: &str) {
        let cap = live_sessions();
        let others = self.live_besides(stream);
        let Some(keep) = room(cap, true).filter(|keep| others.len() > *keep) else {
            return;
        };
        let now = Instant::now();
        let live: Vec<Live> = others
            .iter()
            .map(|strm| Live {
                strm: strm.clone(),
                idle: self.stoppable(strm),
                quiet_ms: self.streams[strm].shared.borrow().quiet_ms(now),
            })
            .collect();
        let picked: Vec<String> = give_way(&live, keep)
            .into_iter()
            .map(ToOwned::to_owned)
            .collect();
        let mut still = others.len();
        for strm in picked {
            if self.stop(&strm, TOO_MANY).is_ok() {
                still -= 1;
                let name = self.name(&strm, UNNAMED);
                tell_gave_way(&strm, &name, cap);
            }
        }
        if still > keep {
            self.over(still + 1, cap);
        }
    }

    fn over(&mut self, live: usize, cap: u32) {
        if self.over == Some(live) {
            return;
        }
        self.over = Some(live);
        raise(OVER_CAP, Severity::Warn, working_over(live, cap), None);
    }

    fn recount(&mut self) {
        if self.over.is_none() {
            return;
        }
        let live = self
            .streams
            .values()
            .filter(|entry| entry.shared.borrow().live())
            .count();
        if over_cap(live, live_sessions()) {
            return;
        }
        self.over = None;
        mozaic_reactor::spawn(async {
            let clear = Clear {
                key: OVER_CAP.to_owned(),
            };
            drop(mozaic_reactor::request(ATTENTION, &clear).await);
        });
    }

    fn ending_session(&mut self, stream: &str, caused_by: &str) -> Result<(), String> {
        self.stopping_by_itself(stream);
        if self.still_retiring(stream) {
            return Err(STILL_STOPPING.to_owned());
        }
        if self.existing(stream).is_ok() {
            self.end(stream, YOU_ENDED.to_owned());
            return Ok(());
        }
        mozaic_reactor::query(stream, &CurrentSession {})?
            .filter(|session| session.ended.is_none())
            .ok_or_else(|| NO_SESSION.to_owned())?;
        let ended = SessionEnded {
            reason: YOU_ENDED.to_owned(),
        };
        mozaic_reactor::emit(stream, &ended, Some(caused_by))?;
        session::log_down(stream, SessionDownHow::Ended, YOU_ENDED);
        Ok(())
    }

    fn measured_sessions(&self) -> Result<Vec<Known>, String> {
        let cache = std::env::var("MOZAIC_EXTENSION_CACHE")
            .map_err(|_| "the daemon gave agent no cache folder".to_owned())?;
        Ok(self
            .streams
            .iter()
            .filter(|(_, entry)| {
                matches!(
                    entry.shared.borrow().phase,
                    Phase::Starting | Phase::Ready { .. }
                ) && entry.waiting.is_none()
            })
            .filter_map(|(strm, entry)| {
                Some(Known {
                    strm: strm.clone(),
                    group: group_in(&pid_file(&cache, strm))?,
                    local_only: entry.shared.borrow().local_only,
                })
            })
            .collect())
    }

    fn renew_if_moved(&mut self, stream: &str, cwd: &str) {
        let moved = self.streams.get(stream).is_some_and(|entry| {
            let shared = entry.shared.borrow();
            renews(when_shell_moves(), &shared.cwd, cwd, shared.running)
        });
        if moved {
            self.end(stream, format!("the shell moved to {cwd}"));
        }
    }

    fn seed(&mut self) {
        if self.seeded {
            return;
        }
        self.seeded = true;
        let current = mozaic_reactor::query(PROVIDERS, &CurrentProvider {})
            .ok()
            .flatten()
            .map(|provider| provider.provider);
        let logged = mozaic_reactor::query(PROVIDERS, &AutomaticProvider {})
            .ok()
            .flatten();
        self.offers.seed(
            mozaic_reactor::query(PROVIDERS, &Providers {}).unwrap_or_default(),
            logged,
            current,
        );
        self.log_automatic(None);
    }

    fn log_automatic(&mut self, caused_by: Option<&str>) {
        let Some(provider) = self.offers.unlogged() else {
            return;
        };
        if let Err(reason) =
            mozaic_reactor::emit(PROVIDERS, &AutomaticPicked { provider }, caused_by)
        {
            eprintln!("couldn't log the provider Automatic picks: {reason}");
        }
    }

    fn choices(&mut self, stream: &str) -> (Option<String>, String) {
        self.seed();
        let ending = self
            .retiring
            .get(stream)
            .is_some_and(|retiring| !retiring.stopping);
        let open = (!ending)
            .then(|| {
                mozaic_reactor::query(stream, &CurrentSession {})
                    .ok()
                    .flatten()
            })
            .flatten()
            .filter(|session| session.ended.is_none())
            .map(|session| session.provider);
        let chosen = mozaic_reactor::query(stream, &ChosenProvider {}).unwrap_or_default();
        (open, chosen)
    }

    fn wants(&mut self, stream: &str) -> String {
        let (open, chosen) = self.choices(stream);
        choosing::wanted(open.as_deref(), &chosen, &chosen_provider())
    }

    fn provider_for(&mut self, stream: &str) -> Option<Provider> {
        let (open, chosen) = self.choices(stream);
        choosing::provider_for(open.as_deref(), &chosen, &chosen_provider(), &self.offers)
    }

    fn list(&mut self, stream: &str) {
        self.seed();
        let listing = self.offers.listing();
        if self.listed.get(stream) == Some(&listing) {
            return;
        }
        let (providers, automatic) = listing.clone();
        let listed = ProvidersListed {
            providers,
            automatic,
        };
        match mozaic_reactor::emit(stream, &listed, None) {
            Ok(()) => {
                self.listed.insert(stream.to_owned(), listing);
            }
            Err(reason) => eprintln!("couldn't log the offered providers: {reason}"),
        }
    }

    fn want(&mut self, stream: &str) {
        let setting = chosen_provider();
        if self.defaults.get(stream) != Some(&setting) {
            let default = DefaultProvider {
                provider: setting.clone(),
            };
            match mozaic_reactor::emit(stream, &default, None) {
                Ok(()) => {
                    self.defaults.insert(stream.to_owned(), setting);
                }
                Err(reason) => eprintln!("couldn't log the default provider: {reason}"),
            }
        }
        let wanted = ProviderWanted {
            strm: stream.to_owned(),
        };
        if let Err(reason) = mozaic_reactor::emit(PROVIDERS, &wanted, None) {
            eprintln!("couldn't ask for a provider: {reason}");
        }
    }

    fn name(&mut self, stream: &str, otherwise: &str) -> String {
        if let Some(provider) = self.provider_for(stream) {
            return provider.name;
        }
        mozaic_reactor::query(PROVIDERS, &ProviderStatuses {})
            .unwrap_or_default()
            .into_iter()
            .next()
            .map_or_else(|| otherwise.to_owned(), |status| status.name)
    }

    fn provider_name(&self, id: &str) -> String {
        if self.offers.get(id).is_some() {
            return self.offers.name(id);
        }
        mozaic_reactor::query(PROVIDERS, &ProviderStatuses {})
            .unwrap_or_default()
            .into_iter()
            .find(|status| !id.is_empty() && status.provider == id)
            .map_or_else(|| self.offers.name(id), |status| status.name)
    }

    fn unavailable(&mut self, stream: &str) -> Option<String> {
        let wants = self.wants(stream);
        if self.offers.get(&wants).is_some() {
            return None;
        }
        let statuses = mozaic_reactor::query(PROVIDERS, &ProviderStatuses {}).unwrap_or_default();
        let never = !wants.is_empty()
            && !statuses.iter().any(|status| status.provider == wants)
            && self
                .streams
                .get(stream)
                .is_some_and(|entry| entry.waiting.is_some() && entry.wants == wants);
        let problem = if never {
            format!(
                "{} isn't available, so this conversation can't continue",
                self.offers.name(&wants)
            )
        } else {
            unavailable(&wants, &statuses)?
        };
        self.want(stream);
        Some(problem)
    }

    fn start(&mut self, stream: &str, provider: Provider, before: Option<oneshot::Receiver<()>>) {
        let account = self.account();
        let Some(entry) = self.streams.get_mut(stream) else {
            return;
        };
        let Some(commands) = entry.waiting.take() else {
            return;
        };
        entry.on = Some(provider.clone());
        let shared = Rc::clone(&entry.shared);
        session::start(
            stream,
            provider,
            Rc::clone(&shared),
            commands,
            before,
            account,
        );
        self.guard.watch(stream, &shared);
        self.tell_if_watched(stream);
    }

    fn switching(&self, stream: &str, wants: &str) -> Option<(String, Switch)> {
        let entry = self.streams.get(stream).filter(|entry| entry.alive())?;
        let on = entry.on.as_ref()?;
        if !self.offers.switches(&on.provider, wants) {
            return None;
        }
        let shared = entry.shared.borrow();
        let switch = match shared.phase {
            Phase::Failed { .. } => Switch::Failed,
            Phase::Starting => Switch::Starting,
            _ if shared.running => Switch::Busy,
            _ => Switch::Idle,
        };
        Some((on.name.clone(), switch))
    }

    fn choosing(&mut self, stream: &str, provider: String, caused_by: &str) -> Result<(), String> {
        let wants = choosing::wanted(None, &provider, &chosen_provider());
        self.seed();
        let switching = self.switching(stream, &wants);
        match &switching {
            Some((name, Switch::Busy)) => return Err(format!("Stop {name}'s turn first")),
            Some((name, Switch::Starting)) => {
                return Err(format!("Wait for {name} to start first"));
            }
            _ => {}
        }
        mozaic_reactor::emit(stream, &ProviderChosen { provider }, Some(caused_by))?;
        if let Some((_, Switch::Idle)) = switching {
            let name = self.provider_name(&wants);
            self.end(stream, format!("switched to {name}"));
            return Ok(());
        }
        self.retarget(stream, wants);
        Ok(())
    }

    fn retarget(&mut self, stream: &str, wants: String) {
        let Some(entry) = self.streams.get_mut(stream).filter(|entry| {
            entry.waiting.is_some() || matches!(entry.shared.borrow().phase, Phase::Failed { .. })
        }) else {
            return;
        };
        entry.wants.clone_from(&wants);
        let waiting = entry.waiting.is_some();
        self.want(stream);
        let Some(ready) = self.offers.get(&wants) else {
            return;
        };
        if waiting {
            let before = self.before(stream);
            self.start(stream, ready, before);
        } else {
            self.revive(stream, ready);
        }
    }

    fn revive(&mut self, stream: &str, provider: Provider) {
        let account = self.account();
        let Some(entry) = self.streams.get_mut(stream) else {
            return;
        };
        let failed = std::mem::take(&mut entry.shared.borrow_mut().phase);
        match failed {
            Phase::Failed { commands } => {
                entry.on = Some(provider.clone());
                let shared = Rc::clone(&entry.shared);
                session::start(
                    stream,
                    provider,
                    Rc::clone(&shared),
                    commands,
                    None,
                    account,
                );
                self.guard.watch(stream, &shared);
            }
            other => entry.shared.borrow_mut().phase = other,
        }
        self.tell_if_watched(stream);
    }

    fn prompting(
        &mut self,
        stream: &str,
        request: String,
        text: String,
        cwd: String,
        attachment: Option<Attachment>,
        excerpts: Vec<Excerpt>,
    ) -> Result<(Prompted, oneshot::Receiver<Prompted>), String> {
        if let Some(problem) = self.unavailable(stream) {
            return Err(problem);
        }
        let attached = mozaic_reactor::query(stream, &AttachedExcerpts {}).unwrap_or_default();
        let held = mozaic_reactor::query(stream, &AttachedPictures {}).unwrap_or_default();
        let keys: Vec<String> = attached
            .iter()
            .map(|each| each.key.clone())
            .chain(held.iter().map(|each| each.key.clone()))
            .collect();
        let excerpts: Vec<Excerpt> = attached
            .into_iter()
            .map(|each| each.excerpt)
            .chain(excerpts)
            .collect();
        let pictures: Vec<Picture> = held.into_iter().map(|each| each.picture).collect();
        self.last_asked = Some(stream.to_owned());
        let caused_by = request.clone();
        let handed = Handed {
            text,
            cwd,
            attachment,
            excerpts,
            pictures,
            from_agent: None,
        };
        let sent = self.dispatch(stream, request, handed)?;
        if !keys.is_empty() {
            mozaic_reactor::emit(stream, &AttachmentsSent { keys }, Some(&caused_by))?;
        }
        Ok(sent)
    }

    fn sending(
        &mut self,
        stream: &str,
        request: String,
        text: String,
        cwd: String,
        attachment: Option<Attachment>,
        excerpts: Vec<Excerpt>,
    ) -> Result<(Prompted, oneshot::Receiver<Prompted>), String> {
        let handed = Handed {
            text,
            cwd,
            attachment,
            excerpts,
            pictures: Vec::new(),
            from_agent: None,
        };
        self.dispatch(stream, request, handed)
    }

    fn dispatch(
        &mut self,
        stream: &str,
        request: String,
        handed: Handed,
    ) -> Result<(Prompted, oneshot::Receiver<Prompted>), String> {
        let Handed {
            text,
            cwd,
            attachment,
            excerpts,
            pictures,
            from_agent,
        } = handed;
        self.renew_if_moved(stream, &cwd);
        let entry = self.ensure(stream, &cwd);
        let decision = {
            let mut shared = entry.shared.borrow_mut();
            let decision = match shared.phase {
                Phase::Ready { steering } => prompted(
                    true,
                    shared.running,
                    steering && attachment.is_none() && from_agent.is_none(),
                ),
                _ => Prompted::Queued,
            };
            if decision == Prompted::Started {
                shared.running = true;
            }
            decision
        };
        let (settled, outcome) = oneshot::channel();
        entry.send(Command::Prompt {
            request,
            text,
            cwd,
            attachment,
            excerpts,
            pictures,
            from_agent,
            settled,
        })?;
        Ok((decision, outcome))
    }

    fn running(&self, stream: &str) -> bool {
        self.streams
            .get(stream)
            .is_some_and(|entry| entry.alive() && entry.shared.borrow().running)
    }

    fn cwd_of(&mut self, stream: &str) -> Result<String, String> {
        let cwd = self
            .streams
            .get(stream)
            .filter(|entry| entry.alive())
            .map(|entry| entry.shared.borrow().cwd.clone())
            .or_else(|| terminal_cwd(stream));
        match cwd {
            Some(cwd) => Ok(cwd),
            None => Err(format!(
                "{} isn't ready for {} yet",
                terminal_name(stream),
                self.name(stream, UNNAMED)
            )),
        }
    }

    fn changing(
        &mut self,
        stream: &str,
        request: String,
        change: ChangeAnswer,
    ) -> Result<(), String> {
        let ChangeAnswer {
            question,
            picked,
            other,
        } = change;
        let waiting = self.existing(stream).ok().and_then(|entry| {
            let asked = entry.shared.borrow().questions.get(&question).cloned();
            Some((entry, asked?))
        });
        if let Some((entry, asked)) = waiting {
            let answer = replied(&asked, picked, &other, false)?;
            return entry.send(Command::AnswerQuestion {
                request,
                question,
                answer,
            });
        }
        let asked = mozaic_reactor::query(
            stream,
            &AskedQuestion {
                question: question.clone(),
            },
        )?
        .ok_or_else(|| format!("`{question}` wasn't asked here"))?;
        let was = asked
            .answer
            .ok_or_else(|| format!("`{question}` isn't waiting for an answer"))?;
        let QuestionAnswer::Answered(now) = replied(&asked.question, picked, &other, false)? else {
            return Ok(());
        };
        if was == QuestionAnswer::Answered(now.clone()) {
            return Ok(());
        }
        let note = changed_note(&asked.question, &was, &now);
        let changed = AnswerChanged {
            turn: turn_of(&question).ok_or_else(|| format!("`{question}` isn't a question"))?,
            question,
            answer: now,
        };
        let cwd = self.cwd_of(stream)?;
        self.sending(stream, request.clone(), note, cwd, None, Vec::new())
            .map(drop)?;
        mozaic_reactor::emit(stream, &changed, Some(&request))
    }

    fn ensure(&mut self, stream: &str, cwd: &str) -> &Stream {
        self.ensure_after(stream, cwd, None)
    }

    fn ensure_after(&mut self, stream: &str, cwd: &str, restart: Option<String>) -> &Stream {
        self.stopping_by_itself(stream);
        if !self.streams.get(stream).is_some_and(Stream::alive) {
            self.make_room(stream);
            let wants = self.wants(stream);
            let (commands, receiver) = mpsc::unbounded();
            let shared = Rc::new(RefCell::new(Shared {
                cwd: cwd.to_owned(),
                restart,
                ..Shared::default()
            }));
            self.streams.insert(
                stream.to_owned(),
                Stream {
                    commands,
                    waiting: Some(receiver),
                    shared,
                    wants: wants.clone(),
                    on: None,
                },
            );
            self.want(stream);
            if let Some(provider) = self.offers.get(&wants) {
                let before = self.before(stream);
                self.start(stream, provider, before);
            }
        }
        self.recount();
        self.guard.arm();
        &self.streams[stream]
    }

    fn resume(&mut self, stream: &str, reason: &str) -> bool {
        let idle = !self.streams.get(stream).is_some_and(Stream::alive)
            && !self.retiring.contains_key(stream);
        let open = idle
            .then(|| {
                mozaic_reactor::query(stream, &CurrentSession {})
                    .ok()
                    .flatten()
            })
            .flatten()
            .filter(|session| session.ended.is_none());
        let stopped = mozaic_reactor::query(stream, &StoppedSession {})
            .ok()
            .flatten()
            .is_some();
        let Some(session) = open.filter(|_| !stopped) else {
            return false;
        };
        if stopping::resumes_at_start(resume_at_start(), cut_off(stream)) {
            self.ensure_after(stream, &session.cwd, Some(reason.to_owned()));
        } else if let Err(error) = left_stopped(stream, reason) {
            eprintln!("couldn't leave the session in {stream} stopped: {error}");
        }
        true
    }

    fn retry(&mut self, stream: &str) -> Result<(), String> {
        let provider = match self.provider_for(stream) {
            Some(provider) => provider,
            None => return Err(format!("{} isn't available", self.name(stream, UNNAMED))),
        };
        if !self.streams.contains_key(stream) {
            return Err(ENDED.to_owned());
        }
        self.revive(stream, provider);
        Ok(())
    }

    fn retrying(&mut self, stream: &str) -> Result<(), String> {
        if self.existing(stream).is_err() {
            let cwd = self.cwd_of(stream)?;
            self.ensure(stream, &cwd);
            return Ok(());
        }
        self.retry(stream)
    }

    fn carrying_on(&mut self, stream: &str, turn: u32) -> Result<(), String> {
        let now = U64(crate::account::now());
        mozaic_reactor::query(stream, &CarryingOn { now })?
            .filter(|offer| offer.turn == turn)
            .ok_or_else(|| "that turn isn't waiting to be carried on".to_owned())?;
        if self.existing(stream).is_err() {
            let cwd = self.cwd_of(stream)?;
            self.ensure(stream, &cwd);
        }
        self.retry(stream)?;
        self.existing(stream)?.send(Command::CarryOn(turn))
    }

    fn starting_fresh(&mut self, stream: &str, turn: u32, caused_by: &str) -> Result<(), String> {
        let failed = self
            .streams
            .get(stream)
            .is_some_and(|entry| matches!(entry.shared.borrow().phase, Phase::Failed { .. }));
        if failed {
            let ended = SessionEnded {
                reason: "you started a new conversation".to_owned(),
            };
            mozaic_reactor::emit(stream, &ended, Some(caused_by))?;
        }
        mozaic_reactor::emit(stream, &CarryOnDismissed { turn }, Some(caused_by))?;
        if failed {
            self.retry(stream)?;
        }
        Ok(())
    }

    fn target(&mut self, panel: &str) -> Result<(String, String), String> {
        let workspace = workspace_of(panel)?;
        let links = mozaic_reactor::query(WORKSPACES, &Links {}).unwrap_or_default();
        let terminal = asked_terminal(panel, &workspace, &links, self.last_asked.as_deref())
            .ok_or_else(|| NO_TERMINAL.to_owned())?;
        let cwd = terminal_cwd(&terminal).ok_or_else(|| {
            format!(
                "{} isn't ready for {} yet",
                terminal_name(&terminal),
                self.name(&terminal, UNNAMED)
            )
        })?;
        Ok((terminal, cwd))
    }

    fn tell<R: Request<Reply = WitResult<String, String>>>(
        &mut self,
        request: String,
        selection: &Selection,
        text: String,
    ) -> Result<Answer<R::Reply>, String> {
        let (terminal, cwd) = self.target(&selection.panel)?;
        let excerpts = match pointed_at(selection) {
            Pointed::Nothing => Vec::new(),
            _ => vec![self.stored(selection)?],
        };
        let running = self.running(&terminal);
        let taken = self.prompting(
            &terminal,
            request.clone(),
            text,
            cwd.clone(),
            None,
            excerpts,
        )?;
        Ok(self.told_when_taken::<R>(
            &terminal,
            request,
            running,
            taken,
            folder_name(&cwd, &home()),
        ))
    }

    fn told_when_taken<R: Request<Reply = WitResult<String, String>>>(
        &mut self,
        terminal: &str,
        request: String,
        running: bool,
        taken: (Prompted, oneshot::Receiver<Prompted>),
        folder: String,
    ) -> Answer<R::Reply> {
        let (decision, outcome) = taken;
        let name = self.name(terminal, "The agent");
        if !running || decision == Prompted::Started {
            return Answer::Now(WitResult::Ok {
                value: told(Prompted::Started, &folder, &name),
            });
        }
        mozaic_reactor::spawn(async move {
            let said = outcome
                .await
                .map(|outcome| told(outcome, &folder, &name))
                .map_err(|_| ENDED.to_owned());
            if let Err(reason) = mozaic_reactor::reply::<R>(&request, &WitResult::from(said)) {
                eprintln!("couldn't answer {request}: {reason}");
            }
        });
        Answer::Later(SET_WITHIN)
    }

    fn hand_over<R: Request<Reply = WitResult<String, String>>>(
        &mut self,
        request: String,
        target: &AgentListed,
        handed: Handed,
    ) -> Result<Answer<R::Reply>, String> {
        if let Some(problem) = self.unavailable(&target.terminal) {
            return Err(problem);
        }
        let running = self.running(&target.terminal);
        let taken = self.dispatch(&target.terminal, request.clone(), handed)?;
        Ok(self.told_when_taken::<R>(
            &target.terminal,
            request,
            running,
            taken,
            target.name.clone(),
        ))
    }

    fn messaging(&mut self, id: &str, stream: &str, payload: SendTo) -> Result<String, String> {
        let SendTo {
            to,
            text,
            quote,
            reply,
        } = payload;
        let excerpts = match quote.filter(|quote| !quote.trim().is_empty()) {
            Some(quote) => vec![quoted_text(stream, &quote)?],
            None => Vec::new(),
        };
        agents::sendable(&text, &excerpts)?;
        let agents = agents_near(Some(stream))?;
        let target = agents::resolve(&agents, &to)?.clone();
        let me = agents
            .iter()
            .find(|agent| agent.terminal == stream)
            .ok_or_else(|| NO_TERMINAL.to_owned())?;
        if target.terminal == stream {
            return Err("That's this terminal; say which other agent to send it to".to_owned());
        }
        let turn = mozaic_reactor::query(stream, &LatestSaid {})
            .ok()
            .flatten()
            .map_or(0, |said| said.turn);
        let counted = agents::counted(self.messages.get(stream).copied(), turn)?;
        if let Some(problem) = self.unavailable(&target.terminal) {
            return Err(problem);
        }
        let wants = reply.unwrap_or(false);
        let handed = Handed {
            text,
            cwd: target.folder.clone(),
            attachment: None,
            excerpts,
            pictures: Vec::new(),
            from_agent: Some(Sender {
                preface: Some(agents::preface(&me.name, &me.folder, wants)),
                terminal: stream.to_owned(),
                name: me.name.clone(),
                reply: wants,
                answer: false,
            }),
        };
        let (decision, _) = self.dispatch(&target.terminal, id.to_owned(), handed)?;
        self.messages.insert(stream.to_owned(), counted);
        let sent = MessageSent {
            turn,
            request: id.to_owned(),
            asked: to,
            terminal: target.terminal.clone(),
            name: target.name.clone(),
            reply: wants,
        };
        mozaic_reactor::emit(stream, &sent, Some(id))?;
        Ok(agents::sent_note(&target, decision, wants))
    }

    fn answering(
        &mut self,
        stream: &str,
        turn: u32,
        at: u64,
        caused_by: &str,
        stopped: bool,
    ) -> Result<(), String> {
        let Some(owed) = mozaic_reactor::query(stream, &AnswerDue { turn })? else {
            return Ok(());
        };
        let said = mozaic_reactor::query(stream, &SaidAt { seq: owed.seq })?;
        let texts = said.map(|said| said.texts).unwrap_or_default();
        let name = terminal_name(stream);
        if is_thread(&owed.terminal) {
            let answered = ThreadAnswered {
                thread: owed.request,
                strm: owed.terminal,
                name: claude_in(&name),
                text: agents::answer_body(&texts, stopped),
            };
            mozaic_reactor::emit(stream, &answered, Some(caused_by))?;
            return mozaic_reactor::emit(stream, &MessageAnswered { turn }, Some(caused_by));
        }
        let took = at.saturating_sub(owed.started_at.0);
        let cwd = terminal_cwd(&owed.terminal).ok_or_else(|| NO_TERMINAL.to_owned())?;
        let handed = Handed {
            text: agents::answer_text(
                &name,
                Duration::from_millis(took),
                &agents::answer_body(&texts, stopped),
            ),
            cwd,
            attachment: None,
            excerpts: Vec::new(),
            pictures: Vec::new(),
            from_agent: Some(Sender {
                preface: None,
                terminal: stream.to_owned(),
                name: name.clone(),
                reply: false,
                answer: true,
            }),
        };
        let _ = self.dispatch(&owed.terminal, caused_by.to_owned(), handed)?;
        mozaic_reactor::emit(stream, &MessageAnswered { turn }, Some(caused_by))?;
        let heard = AnswerHeard {
            request: owed.request,
            name,
            took_ms: U64(took),
        };
        mozaic_reactor::emit(&owed.terminal, &heard, Some(caused_by))
    }

    fn thread_terminal(
        &mut self,
        near: Option<&str>,
        to: Option<&str>,
    ) -> Result<(String, String), String> {
        match (to, near) {
            (Some(to), _) => agents_near(None).and_then(|agents| {
                agents::resolve(&agents, to)
                    .map(|target| (target.terminal.clone(), target.folder.clone()))
            }),
            (None, Some(near)) => {
                let (terminal, _) = self.thread_chosen(near)?;
                let cwd = terminal_cwd(&terminal).ok_or_else(|| {
                    format!(
                        "{} isn't ready for {} yet",
                        terminal_name(&terminal),
                        self.name(&terminal, UNNAMED)
                    )
                })?;
                Ok((terminal, cwd))
            }
            (None, None) => Err(NO_TERMINAL.to_owned()),
        }
    }

    fn thread_chosen(&self, panel: &str) -> Result<(String, Workspace), String> {
        let workspace = workspace_of(panel)?;
        let links = mozaic_reactor::query(WORKSPACES, &Links {}).unwrap_or_default();
        let agents = agents_near(Some(panel)).unwrap_or_default();
        let chosen = agents::thread_chosen(
            panel,
            &workspace,
            &links,
            self.last_asked.as_deref(),
            &agents,
        )
        .ok_or_else(|| NO_TERMINAL.to_owned())?;
        Ok((chosen, workspace))
    }

    fn thread_target_item(&self, panel: &str, everyone: bool) -> Result<Item, String> {
        let (chosen, workspace) = self.thread_chosen(panel)?;
        let menu = if everyone {
            let agents = agents_near(Some(panel))?;
            agents::every_agent_entries(panel, &chosen, &agents)
        } else {
            self.workspace_terminal_entries(panel, &workspace, &chosen)
        };
        Ok(Item {
            text: claude_in(&terminal_name(&chosen)),
            detail: None,
            tone: None,
            menu,
            more: None,
            placing: None,
        })
    }

    fn workspace_terminal_entries(
        &self,
        panel: &str,
        workspace: &Workspace,
        chosen: &str,
    ) -> Vec<Entry> {
        workspace
            .panels
            .iter()
            .filter(|each| each.kind == TERMINAL)
            .map(|each| Entry {
                label: terminal_name(&each.panel),
                description: None,
                current: each.panel == chosen,
                does: Does::Request(Sent {
                    request: "link-terminal".to_owned(),
                    payload: json!({ "panel": panel, "terminal": each.panel }).to_string(),
                }),
                fold: None,
            })
            .collect()
    }

    fn asking_in_thread(
        &mut self,
        question: ThreadQuestion,
        near: Option<&str>,
        to: Option<&str>,
    ) -> Result<ThreadAgent, String> {
        let (terminal, cwd) = self.thread_terminal(near, to)?;
        if let Some(problem) = self.unavailable(&terminal) {
            return Err(problem);
        }
        let handed = Handed {
            text: agents::thread_prompt(&question),
            cwd: cwd.clone(),
            attachment: None,
            excerpts: Vec::new(),
            pictures: Vec::new(),
            from_agent: Some(Sender {
                preface: Some(agents::thread_preface()),
                terminal: question.strm,
                name: question.author,
                reply: true,
                answer: false,
            }),
        };
        let _ = self.dispatch(&terminal, question.thread, handed)?;
        Ok(ThreadAgent {
            name: claude_in(&terminal_name(&terminal)),
            folder: cwd,
            terminal,
        })
    }

    fn open_card(&mut self, excerpt: Option<Excerpt>, near: String) -> Result<(), String> {
        let showing = Showing {
            key: Some(CARD_KEY.to_owned()),
            beside: Some(near.clone()),
            line: None,
        };
        let args = json!({ "excerpt": excerpt, "near": near });
        mozaic_reactor::show_panel(Some(CARD_KEY), &args, showing)
    }

    fn add(&mut self, request: &str, selection: &Selection) -> Result<String, String> {
        let (terminal, cwd) = self.target(&selection.panel)?;
        let excerpt = self.stored(selection)?;
        let label = excerpt_label(&excerpt);
        attach_to(&terminal, excerpt, request)?;
        Ok(format!(
            "Added {label} to {}'s prompt",
            folder_name(&cwd, &home())
        ))
    }

    fn capture(&mut self, request: &str, selection: &Selection) -> Result<String, String> {
        let path = selection
            .picture
            .as_deref()
            .ok_or_else(|| "The window couldn't take a picture of that".to_owned())?;
        let (terminal, cwd) = self.target(&selection.panel)?;
        self.pictures_allowed(&terminal)?;
        let name = attaching::screenshot_name(selection.title.as_deref().unwrap_or_default());
        let picture = kept_picture(path, Some(&name))?;
        attach_picture_to(&terminal, picture, request)?;
        Ok(format!(
            "Attached {name} to {}'s prompt",
            folder_name(&cwd, &home())
        ))
    }

    fn pictures_allowed(&mut self, terminal: &str) -> Result<(), String> {
        let refused = self
            .streams
            .get(terminal)
            .filter(|entry| entry.alive())
            .is_some_and(|entry| entry.shared.borrow().images == Some(false));
        if refused {
            return Err(format!(
                "{} can't take pictures",
                self.name(terminal, UNNAMED)
            ));
        }
        Ok(())
    }

    fn target_item(&mut self, panel: &str) -> Result<Item, String> {
        let workspace = workspace_of(panel)?;
        let links = mozaic_reactor::query(WORKSPACES, &Links {}).unwrap_or_default();
        let chosen = asked_terminal(panel, &workspace, &links, self.last_asked.as_deref())
            .ok_or_else(|| NO_TERMINAL.to_owned())?;
        let menu = self.workspace_terminal_entries(panel, &workspace, &chosen);
        Ok(Item {
            text: format!(
                "{} in {}",
                self.name(&chosen, "Claude"),
                terminal_name(&chosen)
            ),
            detail: None,
            tone: None,
            menu,
            more: None,
            placing: None,
        })
    }

    fn existing(&self, stream: &str) -> Result<&Stream, String> {
        self.streams
            .get(stream)
            .filter(|entry| entry.alive() && entry.shared.borrow().stopping.is_none())
            .ok_or_else(|| "there's no agent session in this terminal".to_owned())
    }

    fn unwatch(&mut self, terminal: &str, caused_by: &str) {
        if let Some(gone) = self.watching.remove(terminal) {
            unseen(&gone, caused_by);
            self.tell_watched(&gone.claude);
        }
    }

    fn tell_if_watched(&self, claude: &str) {
        if self
            .watching
            .values()
            .any(|watched| watched.claude == claude)
        {
            self.tell_watched(claude);
        }
    }

    fn tell_watched(&self, claude: &str) {
        let watched = self
            .watching
            .values()
            .any(|watched| watched.claude == claude);
        if let Some(entry) = self.streams.get(claude) {
            drop(entry.send(Command::Watched(watched)));
        }
    }

    fn rewatch(&mut self, claude: &str) {
        let running = mozaic_reactor::query(claude, &CommandsRunning {}).unwrap_or_default();
        for command in running {
            let found = mozaic_reactor::query(
                &command.terminal,
                &FindBlock {
                    block: command.block,
                },
            )
            .ok()
            .flatten();
            let watched = Watched {
                claude: claude.to_owned(),
                command: command.command,
                cwd: found
                    .as_ref()
                    .map(|block| block.cwd.clone())
                    .unwrap_or_default(),
                block: command.block,
                started: Instant::now(),
            };
            match found {
                Some(block) if !block.finished => {
                    self.watching.insert(command.terminal, watched);
                }
                Some(block) => ended(&watched, block.exit_code, block.duration_ms, None),
                None => ended(&watched, None, U64(0), None),
            }
        }
        self.tell_watched(claude);
    }

    fn running_subagent(&self, strm: &str) -> Option<(&Stream, String)> {
        self.streams
            .values()
            .filter(|entry| entry.alive())
            .find_map(|entry| {
                let session_id = entry.shared.borrow().subagents.get(strm).cloned()?;
                Some((entry, session_id))
            })
    }
}

fn quick_question() -> String {
    settings().quick_question
}

fn trimmed(
    pages: &[ContentRef],
    dropped: u32,
) -> Result<mozaic_terminal::excerpt::Excerpt, String> {
    let mut lines = Vec::new();
    for page in pages {
        let bytes = mozaic_reactor::content::read(page)?;
        lines.extend(page_lines(&bytes).map_err(|error| error.to_string())?);
    }
    Ok(excerpt(&lines, dropped))
}

fn attached(
    kind: &str,
    command: String,
    exit_code: Option<i32>,
    dropped: u32,
    pages: &[ContentRef],
) -> Result<Attachment, String> {
    let excerpt = trimmed(pages, dropped)?;
    let output = mozaic_reactor::content::put(kind, excerpt.text.as_bytes())?;
    Ok(Attachment {
        command,
        exit_code,
        lines: excerpt.lines,
        cut: excerpt.cut,
        output,
    })
}

impl Reactor for Agent {
    fn provider_wanted(&mut self, event: Event<ProviderWanted>) -> Result<(), String> {
        let strm = event.payload.strm;
        let wanted = match self.streams.get(&strm) {
            Some(entry) => entry.wants.clone(),
            None => self.wants(&strm),
        };
        self.offers.asked(event.id, wanted);
        Ok(())
    }

    fn provider_ready(&mut self, event: Event<ProviderReady>) -> Result<(), String> {
        let provider = event.payload.provider;
        self.seed();
        self.offers
            .offer(provider.clone(), event.caused_by.as_deref());
        self.log_automatic(Some(&event.id));
        let listed: Vec<String> = self.listed.keys().cloned().collect();
        for stream in listed {
            self.list(&stream);
        }
        let ready: Vec<(String, Provider)> = self
            .streams
            .iter()
            .filter_map(|(stream, entry)| Some((stream.clone(), self.offers.get(&entry.wants)?)))
            .collect();
        for (stream, ready) in ready {
            if self.streams[&stream].waiting.is_some() {
                let before = self.before(&stream);
                self.start(&stream, ready, before);
            } else if provider.fallback && ready.provider == provider.provider {
                self.revive(&stream, ready);
            }
        }
        Ok(())
    }

    fn input_wanted(&mut self, event: Event<InputWanted>) -> Result<(), String> {
        let InputWanted { prefix, cwd } = event.payload;
        if prefix == PREFIX {
            self.list(&event.stream);
            self.renew_if_moved(&event.stream, &cwd);
            self.ensure(&event.stream, &cwd);
        }
        Ok(())
    }

    fn input_sent(&mut self, event: Event<InputSent>) -> Result<(), String> {
        let InputSent { prefix, text, cwd } = event.payload;
        if prefix != PREFIX {
            return Ok(());
        }
        self.prompting(&event.stream, event.id, text, cwd, None, Vec::new())
            .map(drop)
    }

    fn output_piped(&mut self, event: Event<OutputPiped>) -> Result<(), String> {
        let OutputPiped {
            prefix,
            text,
            command,
            cwd,
            exit_code,
            dropped,
            pages,
        } = event.payload;
        if prefix != PREFIX {
            return Ok(());
        }
        let attachment = attached(PIPED, command, exit_code, dropped, &pages)?;
        self.prompting(
            &event.stream,
            event.id,
            text,
            cwd,
            Some(attachment),
            Vec::new(),
        )
        .map(drop)
    }

    fn block_started(&mut self, event: Event<BlockStarted>) -> Result<(), String> {
        self.unwatch(&event.stream, &event.id);
        let BlockStarted { command, cwd, .. } = event.payload;
        let now = Instant::now();
        let claimed = self.streams.iter().find_map(|(claude, entry)| {
            let mut shared = entry.shared.borrow_mut();
            claimed(&mut shared.runs, &event.stream, &command, now)
                .map(|run| (claude.clone(), run.turn))
        });
        let Some((claude, turn)) = claimed else {
            return Ok(());
        };
        let block = U64(event.seq);
        if let Some(turn) = turn {
            let started = CommandStarted {
                turn,
                terminal: event.stream.clone(),
                block,
                command: command.clone(),
            };
            if let Err(reason) = mozaic_reactor::emit(&claude, &started, Some(&event.id)) {
                eprintln!("couldn't log a command starting: {reason}");
            }
        }
        let watched = Watched {
            claude: claude.clone(),
            command,
            cwd,
            block,
            started: now,
        };
        self.watching.insert(event.stream, watched);
        self.tell_watched(&claude);
        Ok(())
    }

    fn block_finished(&mut self, event: Event<BlockFinished>) -> Result<(), String> {
        let Some(watched) = self.watching.remove(&event.stream) else {
            return Ok(());
        };
        ended(
            &watched,
            event.payload.exit_code,
            event.payload.duration_ms,
            Some(&event.id),
        );
        self.tell_watched(&watched.claude);
        if !tell_when_commands_finish() {
            return Ok(());
        }
        let Some(cwd) = self
            .streams
            .get(&watched.claude)
            .filter(|entry| entry.alive())
            .map(|entry| entry.shared.borrow().cwd.clone())
        else {
            return Ok(());
        };
        let BlockFinished {
            exit_code,
            duration_ms,
            ..
        } = event.payload;
        let note = mozaic_quote::finished(
            &watched.command,
            &folder_name(&watched.cwd, &home()),
            exit_code,
            Duration::from_millis(duration_ms.0),
        );
        self.sending(&watched.claude, event.id, note, cwd, None, Vec::new())
            .map(drop)
    }

    fn terminal_session_started(
        &mut self,
        event: Event<mozaic_terminal::SessionStarted>,
    ) -> Result<(), String> {
        self.unwatch(&event.stream, &event.id);
        if event.payload.reason == SessionReason::Cleared {
            self.end(&event.stream, CLEARED.to_owned());
        }
        Ok(())
    }

    fn terminal_session_ended(
        &mut self,
        event: Event<mozaic_terminal::SessionEnded>,
    ) -> Result<(), String> {
        self.unwatch(&event.stream, &event.id);
        self.end(&event.stream, CLOSED.to_owned());
        self.defaults.remove(&event.stream);
        self.listed.remove(&event.stream);
        Ok(())
    }

    fn agent_wanted(
        &mut self,
        event: Event<AgentWanted>,
    ) -> Result<Answer<AgentWantedReply>, String> {
        self.list(&event.stream);
        self.renew_if_moved(&event.stream, &event.payload.cwd);
        self.ensure(&event.stream, &event.payload.cwd);
        Ok(Answer::Now(AgentWantedReply::Ok { value: () }))
    }

    fn resume_wanted(
        &mut self,
        event: Event<ResumeWanted>,
    ) -> Result<Answer<ResumeWantedReply>, String> {
        self.resume(&event.stream, STARTED);
        Ok(Answer::Now(ResumeWantedReply::Ok { value: () }))
    }

    fn session_options(
        &mut self,
        _event: Event<SessionOptions>,
    ) -> Result<Answer<SessionOptionsReply>, String> {
        let workspaces = mozaic_reactor::query(WORKSPACES, &mozaic_workspace::Workspaces {})?;
        let options = workspaces
            .iter()
            .flat_map(|workspace| &workspace.panels)
            .filter(|panel| panel.kind == TERMINAL)
            .filter_map(|panel| mozaic_reactor::query(&panel.panel, &CurrentSession {}).ok()?)
            .flat_map(|session| session.options);
        Ok(Answer::Now(SessionOptionsReply::Ok {
            value: offered_options(options),
        }))
    }

    fn claudes(&mut self, event: Event<Claudes>) -> Result<Answer<ClaudesReply>, String> {
        if !event.payload.args.is_empty() {
            let value = "mozaic claudes takes no arguments".to_owned();
            return Ok(Answer::Now(ClaudesReply::Err { value }));
        }
        let held = holding_up().map(|held| printed(&held));
        Ok(Answer::Now(WitResult::from(held)))
    }

    fn sessions_printed(
        &mut self,
        event: Event<SessionsPrinted>,
    ) -> Result<Answer<SessionsPrintedReply>, String> {
        let printed = mozaic_reactor::query(PROVIDERS, &Sessions {})
            .and_then(|rows| sessions::printed(&rows, &event.payload.args, crate::account::now()));
        Ok(Answer::Now(WitResult::from(printed)))
    }

    fn stop_session(
        &mut self,
        event: Event<StopSession>,
    ) -> Result<Answer<StopSessionReply>, String> {
        let stopped = self.stop(&event.stream, YOU_STOPPED);
        Ok(Answer::Now(WitResult::from(stopped)))
    }

    fn end_session(&mut self, event: Event<EndSession>) -> Result<Answer<EndSessionReply>, String> {
        let ended = self.ending_session(&event.stream, &event.id);
        Ok(Answer::Now(WitResult::from(ended)))
    }

    fn session_memory(
        &mut self,
        event: Event<SessionMemory>,
    ) -> Result<Answer<SessionMemoryReply>, String> {
        let known = match self.measured_sessions() {
            Ok(known) if known.is_empty() => {
                return Ok(Answer::Now(SessionMemoryReply::Ok { value: Vec::new() }));
            }
            Ok(known) => known,
            Err(value) => return Ok(Answer::Now(SessionMemoryReply::Err { value })),
        };
        let id = event.id;
        mozaic_reactor::spawn(async move {
            let read = WitResult::from(measured(known).await);
            if let Err(reason) = mozaic_reactor::reply::<SessionMemory>(&id, &read) {
                eprintln!("couldn't answer {id}: {reason}");
            }
        });
        Ok(Answer::Later(SET_WITHIN))
    }

    fn provider_choices(
        &mut self,
        _event: Event<ProviderChoices>,
    ) -> Result<Answer<ProviderChoicesReply>, String> {
        let current = mozaic_reactor::query(PROVIDERS, &CurrentProvider {})?;
        let offered = mozaic_reactor::query(PROVIDERS, &Providers {})?;
        let statuses = mozaic_reactor::query(PROVIDERS, &ProviderStatuses {})?;
        Ok(Answer::Now(ProviderChoicesReply::Ok {
            value: provider_choices(current.as_ref(), &offered, &statuses),
        }))
    }

    fn provider_picks(
        &mut self,
        event: Event<ProviderPicks>,
    ) -> Result<Answer<ProviderPicksReply>, String> {
        let current = mozaic_reactor::query(PROVIDERS, &CurrentProvider {})?;
        let offered = mozaic_reactor::query(PROVIDERS, &Providers {})?;
        let statuses = mozaic_reactor::query(PROVIDERS, &ProviderStatuses {})?;
        let in_use = mozaic_reactor::query(&event.stream, &StreamProvider {})?;
        let choices = provider_choices(current.as_ref(), &offered, &statuses);
        Ok(Answer::Now(ProviderPicksReply::Ok {
            value: provider_picks(&in_use, choices),
        }))
    }

    fn recent_prompts(
        &mut self,
        event: Event<RecentPrompts>,
    ) -> Result<Answer<RecentPromptsReply>, String> {
        let stream = &event.stream;
        let prompts = mozaic_reactor::query(stream, &Prompts {})?;
        let cwd = mozaic_reactor::query(stream, &mozaic_terminal::CurrentSession {})?
            .map(|session| session.cwd);
        let entries = cwd.map_or_else(Vec::new, |cwd| {
            again(prompts.iter().map(String::as_str), &cwd)
        });
        Ok(Answer::Now(RecentPromptsReply::Ok { value: entries }))
    }

    fn command_menu(
        &mut self,
        event: Event<CommandMenu>,
    ) -> Result<Answer<CommandMenuReply>, String> {
        let ask = Sent {
            request: "ask-about-command".to_owned(),
            payload: serde_json::json!({ "command": event.payload.id }).to_string(),
        };
        let entry = Entry {
            label: format!(
                "Ask {}: {}",
                self.name(&event.stream, UNNAMED),
                quick_question()
            ),
            description: None,
            current: false,
            does: Does::Request(ask),
            fold: None,
        };
        Ok(Answer::Now(CommandMenuReply::Ok { value: vec![entry] }))
    }

    fn ask_about_command(
        &mut self,
        event: Event<AskAboutCommand>,
    ) -> Result<Answer<AskAboutCommandReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let asked = payload
            .command
            .parse()
            .map_err(|_| format!("`{}` isn't a command id", payload.command))
            .and_then(|block| mozaic_reactor::query(&stream, &FindBlock { block: U64(block) }))
            .and_then(|found| found.ok_or_else(|| GONE.to_owned()))
            .and_then(|block| {
                let attachment = attached(
                    ASKED_ABOUT,
                    block.command,
                    block.exit_code,
                    block.dropped,
                    &block.pages,
                )?;
                self.prompting(
                    &stream,
                    id,
                    quick_question(),
                    block.cwd,
                    Some(attachment),
                    Vec::new(),
                )
            })
            .map(|(decision, _)| decision);
        Ok(Answer::Now(match asked {
            Ok(value) => AskAboutCommandReply::Ok { value },
            Err(value) => AskAboutCommandReply::Err { value },
        }))
    }

    fn prompt(&mut self, event: Event<Prompt>) -> Result<Answer<PromptReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if skills::is_send_to(&payload.text) {
            let opened = self.open_card(None, stream).map(|()| Prompted::Started);
            return Ok(Answer::Now(WitResult::from(opened)));
        }
        let decided = self
            .prompting(
                &stream,
                id,
                payload.text,
                payload.cwd,
                payload.attachment,
                payload.excerpts,
            )
            .map(|(decision, _)| decision);
        Ok(Answer::Now(WitResult::from(decided)))
    }

    fn cancel(&mut self, event: Event<Cancel>) -> Result<Answer<CancelReply>, String> {
        let reply = match (
            self.existing(&event.stream),
            self.running_subagent(&event.stream),
        ) {
            (Err(_), Some((entry, session_id))) => entry.send(Command::StopSubagent(session_id)),
            (existing, _) => existing.and_then(|entry| entry.send(Command::Cancel)),
        };
        Ok(Answer::Now(match reply {
            Ok(()) => CancelReply::Ok { value: () },
            Err(value) => CancelReply::Err { value },
        }))
    }

    fn carry_on_now(
        &mut self,
        event: Event<CarryOnNow>,
    ) -> Result<Answer<CarryOnNowReply>, String> {
        let reply = self.carrying_on(&event.stream, event.payload.turn);
        Ok(Answer::Now(WitResult::from(reply)))
    }

    fn cancel_carry_on(
        &mut self,
        event: Event<CancelCarryOn>,
    ) -> Result<Answer<CancelCarryOnReply>, String> {
        let cancelled = CarryOnCancelled {
            turn: event.payload.turn,
        };
        let reply = mozaic_reactor::emit(&event.stream, &cancelled, Some(&event.id));
        Ok(Answer::Now(WitResult::from(reply)))
    }

    fn start_fresh(&mut self, event: Event<StartFresh>) -> Result<Answer<StartFreshReply>, String> {
        let reply = self.starting_fresh(&event.stream, event.payload.turn, &event.id);
        Ok(Answer::Now(WitResult::from(reply)))
    }

    fn retry_start(&mut self, event: Event<RetryStart>) -> Result<Answer<RetryStartReply>, String> {
        let reply = self.retrying(&event.stream);
        Ok(Answer::Now(WitResult::from(reply)))
    }

    fn resolve_path(
        &mut self,
        event: Event<ResolvePath>,
    ) -> Result<Answer<ResolvePathReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        mozaic_reactor::spawn(async move {
            let ResolvePath { text, folder, turn } = payload;
            let found = looking::find(&stream, &text, &folder, turn, &home()).await;
            if let Err(reason) = mozaic_reactor::reply::<ResolvePath>(&id, &WitResult::from(found))
            {
                eprintln!("couldn't answer {id}: {reason}");
            }
        });
        Ok(Answer::Later(looking::WITHIN))
    }

    fn skill_menu(&mut self, event: Event<SkillMenu>) -> Result<Answer<SkillMenuReply>, String> {
        let SkillMenu { text, cwd } = event.payload;
        let mut commands = mozaic_reactor::query(&event.stream, &OfferedCommands {})?;
        commands.extend(skills::own());
        let home = PathBuf::from(home());
        let exists = |path: &Path| path.exists();
        let places = Places {
            project: skills::project_root(Path::new(&cwd), &home, &exists),
            home: &home,
        };
        let value = skills::menu(&commands, &text, &places, &exists);
        Ok(Answer::Now(SkillMenuReply::Ok { value }))
    }

    fn tool_text(&mut self, event: Event<ToolText>) -> Result<Answer<ToolTextReply>, String> {
        let ToolText { text, part } = event.payload;
        let read = mozaic_reactor::content::read(&text)
            .map_err(|_| "This was cleared from storage.".to_owned())
            .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|error| error.to_string()));
        Ok(Answer::Now(match read {
            Ok(stored) => ToolTextReply::Ok {
                value: tool_text(&stored, part),
            },
            Err(value) => ToolTextReply::Err { value },
        }))
    }

    fn subagent_text(
        &mut self,
        event: Event<SubagentText>,
    ) -> Result<Answer<SubagentTextReply>, String> {
        let SubagentText { strm, part } = event.payload;
        let said = match part {
            SubagentPart::Tools => None,
            SubagentPart::Prompt | SubagentPart::Reply => {
                mozaic_reactor::query(&strm, &LatestSaid {})?
            }
        };
        let tools = match part {
            SubagentPart::Tools => mozaic_reactor::query(&strm, &ToolLines { count: TOOL_LINES })?,
            SubagentPart::Prompt | SubagentPart::Reply => Vec::new(),
        };
        Ok(Answer::Now(SubagentTextReply::Ok {
            value: subagent_said(said.as_ref(), &tools, part),
        }))
    }

    fn attach(&mut self, event: Event<Attach>) -> Result<Answer<AttachReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let attached = self
            .stored(&payload.selection)
            .and_then(|excerpt| attach_to(&stream, excerpt, &id));
        Ok(Answer::Now(WitResult::from(attached)))
    }

    fn attach_picture(
        &mut self,
        event: Event<AttachPicture>,
    ) -> Result<Answer<AttachPictureReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let attached = self
            .pictures_allowed(&stream)
            .and_then(|()| kept_picture(&payload.path, payload.name.as_deref()))
            .and_then(|picture| attach_picture_to(&stream, picture, &id));
        Ok(Answer::Now(WitResult::from(attached)))
    }

    fn attach_capture(
        &mut self,
        event: Event<AttachCapture>,
    ) -> Result<Answer<AttachCaptureReply>, String> {
        let selection = event.payload.selection;
        let taken = self.capture(&event.id, &selection);
        Ok(Answer::Now(WitResult::from(taken)))
    }

    fn detach(&mut self, event: Event<Detach>) -> Result<Answer<DetachReply>, String> {
        let detached = ExcerptDetached {
            key: event.payload.key,
        };
        let sent = mozaic_reactor::emit(&event.stream, &detached, Some(&event.id));
        Ok(Answer::Now(WitResult::from(sent)))
    }

    fn note_opened(&mut self, event: Event<NoteOpened>) -> Result<Answer<NoteOpenedReply>, String> {
        let opened = PanelOpened {
            panel: event.payload.panel,
        };
        let sent = mozaic_reactor::emit(&event.stream, &opened, Some(&event.id));
        Ok(Answer::Now(WitResult::from(sent)))
    }

    fn clear_opened(
        &mut self,
        event: Event<ClearOpened>,
    ) -> Result<Answer<ClearOpenedReply>, String> {
        let seen = OpenedSeen {
            panels: event.payload.panels,
        };
        let sent = mozaic_reactor::emit(&event.stream, &seen, Some(&event.id));
        Ok(Answer::Now(WitResult::from(sent)))
    }

    fn tell_claude(&mut self, event: Event<TellClaude>) -> Result<Answer<TellClaudeReply>, String> {
        let told = self.tell::<TellClaude>(event.id, &event.payload.selection, event.payload.text);
        Ok(told.unwrap_or_else(|value| Answer::Now(WitResult::Err { value })))
    }

    fn ask_about(&mut self, event: Event<AskAbout>) -> Result<Answer<AskAboutReply>, String> {
        let asked = self.tell::<AskAbout>(event.id, &event.payload.selection, quick_question());
        Ok(asked.unwrap_or_else(|value| Answer::Now(WitResult::Err { value })))
    }

    fn add_to_prompt(
        &mut self,
        event: Event<AddToPrompt>,
    ) -> Result<Answer<AddToPromptReply>, String> {
        let added = self.add(&event.id, &event.payload.selection);
        Ok(Answer::Now(WitResult::from(added)))
    }

    fn copy_as_context(
        &mut self,
        event: Event<CopyAsContext>,
    ) -> Result<Answer<CopyAsContextReply>, String> {
        let selection = &event.payload.selection;
        let copy = match pointed_at(selection) {
            Pointed::Clicked(source) => Ok(looking_at(&source)),
            _ => self
                .shown(selection)
                .map(|(source, text)| copied(&selected(selection, source, None), &text)),
        };
        Ok(Answer::Now(WitResult::from(copy)))
    }

    fn send_to_about(
        &mut self,
        event: Event<SendToAbout>,
    ) -> Result<Answer<SendToAboutReply>, String> {
        let selection = event.payload.selection;
        let opened = match pointed_at(&selection) {
            Pointed::Nothing => Ok(None),
            _ => self.stored(&selection).map(Some),
        }
        .and_then(|excerpt| self.open_card(excerpt, selection.panel))
        .map(|()| String::new());
        Ok(Answer::Now(WitResult::from(opened)))
    }

    fn open_send_to(
        &mut self,
        event: Event<OpenSendTo>,
    ) -> Result<Answer<OpenSendToReply>, String> {
        let Some(here) = event.payload.here else {
            return Ok(Answer::Now(WitResult::Err {
                value: NO_TERMINAL.to_owned(),
            }));
        };
        let front = here.panels.iter().find(|panel| panel.front);
        let opened = match (front, here.workspace) {
            (Some(front), _) => {
                let selection = Selection {
                    panel: front.panel.clone(),
                    path: None,
                    first_line: None,
                    last_line: None,
                    text: String::new(),
                    url: None,
                    title: Some(front.title.clone()),
                    entry: None,
                    about: Some(front.kind.clone()),
                    key: None,
                    picture: None,
                };
                self.stored(&selection)
                    .and_then(|excerpt| self.open_card(Some(excerpt), front.panel.clone()))
            }
            (None, Some(workspace)) => self.open_card(None, workspace),
            (None, None) => Err(NO_TERMINAL.to_owned()),
        };
        Ok(Answer::Now(WitResult::from(opened)))
    }

    fn start_send_to(
        &mut self,
        event: Event<StartSendTo>,
    ) -> Result<Answer<StartSendToReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let opened = mozaic_reactor::query(WORKSPACES, &Workspaces {}).and_then(|workspaces| {
            let near = payload.near.as_deref();
            let from = near.and_then(|near| agents::terminal_among(&workspaces, near));
            let agents = agents::listed(&workspaces, near, &home(), agent_details);
            let picked = agents::first_pickable(&agents, from.as_deref());
            let opened = SendOpened {
                excerpt: payload.excerpt,
                origin: from,
                agents,
                picked,
            };
            mozaic_reactor::emit(&stream, &opened, Some(&id))
        });
        Ok(Answer::Now(WitResult::from(opened)))
    }

    fn pick_send_to(
        &mut self,
        event: Event<PickSendTo>,
    ) -> Result<Answer<PickSendToReply>, String> {
        let picked = event
            .payload
            .values
            .into_iter()
            .next()
            .map_or(Ok(()), |terminal| {
                mozaic_reactor::emit(&event.stream, &SendPicked { terminal }, Some(&event.id))
            });
        Ok(Answer::Now(WitResult::from(picked)))
    }

    fn send_to(&mut self, event: Event<SendTo>) -> Result<Answer<SendToReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let sent = self.messaging(&id, &stream, payload);
        Ok(Answer::Now(WitResult::from(sent)))
    }

    fn turn_finished(&mut self, event: Event<TurnFinished>) -> Result<(), String> {
        self.answering(
            &event.stream,
            event.payload.turn,
            event.ts,
            &event.id,
            false,
        )
    }

    fn turn_interrupted(&mut self, event: Event<TurnInterrupted>) -> Result<(), String> {
        self.answering(&event.stream, event.payload.turn, event.ts, &event.id, true)
    }

    fn send_from_card(
        &mut self,
        event: Event<SendFromCard>,
    ) -> Result<Answer<SendFromCardReply>, String> {
        let SendFromCard {
            to,
            excerpt,
            text,
            context,
        } = event.payload;
        let excerpts: Vec<Excerpt> = excerpt
            .into_iter()
            .filter(|_| !context.trim().is_empty())
            .collect();
        let sent = agents::sendable(&text, &excerpts)
            .and_then(|()| agents_near(None))
            .and_then(|agents| agents::resolve(&agents, &to).cloned())
            .and_then(|target| {
                let handed = Handed {
                    text,
                    cwd: target.folder.clone(),
                    attachment: None,
                    excerpts,
                    pictures: Vec::new(),
                    from_agent: None,
                };
                let done = SendDone {
                    text: format!("Sent to {}", claude_in(&target.name)),
                };
                let handed_over =
                    self.hand_over::<SendFromCard>(event.id.clone(), &target, handed)?;
                mozaic_reactor::emit(&event.stream, &done, Some(&event.id))?;
                Ok(handed_over)
            });
        Ok(sent.unwrap_or_else(|value| Answer::Now(WitResult::Err { value })))
    }

    fn ask_in_thread(
        &mut self,
        event: Event<AskInThread>,
    ) -> Result<Answer<AskInThreadReply>, String> {
        let AskInThread { question, near, to } = event.payload;
        let asked = self.asking_in_thread(question, near.as_deref(), to.as_deref());
        Ok(Answer::Now(WitResult::from(asked)))
    }

    fn agents(&mut self, event: Event<Agents>) -> Result<Answer<AgentsReply>, String> {
        Ok(Answer::Now(WitResult::from(agents_near(Some(
            &event.stream,
        )))))
    }

    fn claude_target(
        &mut self,
        event: Event<ClaudeTarget>,
    ) -> Result<Answer<ClaudeTargetReply>, String> {
        Ok(Answer::Now(WitResult::from(
            self.target_item(&event.payload.panel),
        )))
    }

    fn thread_target(
        &mut self,
        event: Event<ThreadTarget>,
    ) -> Result<Answer<ThreadTargetReply>, String> {
        let ThreadTarget { panel, everyone } = event.payload;
        Ok(Answer::Now(WitResult::from(
            self.thread_target_item(&panel, everyone),
        )))
    }

    fn link_terminal(
        &mut self,
        event: Event<LinkTerminal>,
    ) -> Result<Answer<LinkTerminalReply>, String> {
        let Event { id, payload, .. } = event;
        mozaic_reactor::spawn(async move {
            let linked = LinkPanel {
                panel: payload.panel,
                terminal: payload.terminal,
            };
            let done = match mozaic_reactor::request(WORKSPACES, &linked).await {
                Ok(reply) => reply,
                Err(reason) => WitResult::Err { value: reason },
            };
            if let Err(reason) = mozaic_reactor::reply::<LinkTerminal>(&id, &done) {
                eprintln!("couldn't answer {id}: {reason}");
            }
        });
        Ok(Answer::Later(SET_WITHIN))
    }

    fn choose_provider(
        &mut self,
        event: Event<ChooseProvider>,
    ) -> Result<Answer<ChooseProviderReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let chosen = self.choosing(&stream, payload.provider, &id);
        Ok(Answer::Now(WitResult::from(chosen)))
    }

    fn set_option(&mut self, event: Event<SetOption>) -> Result<Answer<SetOptionReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let sent = self.existing(&stream).and_then(|entry| {
            entry.send(Command::SetOption {
                request: id,
                id: payload.id,
                value: payload.value,
            })
        });
        Ok(match sent {
            Ok(()) => Answer::Later(SET_WITHIN),
            Err(value) => Answer::Now(SetOptionReply::Err { value }),
        })
    }

    fn answer_ask(&mut self, event: Event<AnswerAsk>) -> Result<Answer<AnswerAskReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let reply = self.existing(&stream).and_then(|entry| {
            let known = {
                let shared = entry.shared.borrow();
                shared.asks.get(&payload.ask).map(|options| {
                    payload
                        .chosen
                        .as_ref()
                        .is_none_or(|chosen| options.contains(chosen))
                })
            };
            match known {
                None => Err(format!("`{}` isn't waiting for an answer", payload.ask)),
                Some(false) => Err(format!(
                    "`{}` has no option `{}`",
                    payload.ask,
                    payload.chosen.unwrap_or_default()
                )),
                Some(true) => entry.send(Command::Answer {
                    request: id,
                    ask: payload.ask,
                    chosen: payload.chosen,
                }),
            }
        });
        Ok(Answer::Now(match reply {
            Ok(()) => AnswerAskReply::Ok { value: () },
            Err(value) => AnswerAskReply::Err { value },
        }))
    }

    fn answer_question(
        &mut self,
        event: Event<AnswerQuestion>,
    ) -> Result<Answer<AnswerQuestionReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let reply = self.existing(&stream).and_then(|entry| {
            let question = entry
                .shared
                .borrow()
                .questions
                .get(&payload.question)
                .cloned()
                .ok_or_else(|| format!("`{}` isn't waiting for an answer", payload.question))?;
            let answer = replied(&question, payload.picked, &payload.other, payload.skip)?;
            entry.send(Command::AnswerQuestion {
                request: id,
                question: payload.question,
                answer,
            })
        });
        Ok(Answer::Now(WitResult::from(reply)))
    }

    fn change_answer(
        &mut self,
        event: Event<ChangeAnswer>,
    ) -> Result<Answer<ChangeAnswerReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        Ok(Answer::Now(WitResult::from(
            self.changing(&stream, id, payload),
        )))
    }
}

async fn measured(known: Vec<Known>) -> Result<Vec<MemoryReading>, String> {
    let process = mozaic_reactor::Process::start(&mozaic_reactor::Command::new(PS, &PS_ARGS, "/"));
    let listed = process.lines().collect::<Vec<String>>();
    let limit = mozaic_reactor::sleep(PS_WITHIN_MS);
    pin_mut!(listed, limit);
    match future::select(listed, limit).await {
        Either::Left((lines, _)) => Ok(readings(known, &groups(&lines))),
        Either::Right(_) => {
            process.kill();
            Err(format!("ps didn't answer within {} s", PS_WITHIN_MS / 1000))
        }
    }
}

fn cut_off(stream: &str) -> bool {
    let running = mozaic_reactor::query(stream, &LatestSaid {})
        .ok()
        .flatten()
        .is_some_and(|turn| turn.status == TurnStatus::Running);
    running
        || mozaic_reactor::query(stream, &WouldCutOff {})
            .ok()
            .flatten()
            .is_some()
}

pub fn tell_gave_way(stream: &str, name: &str, cap: u32) {
    let told = gave_way(name, &terminal_name(stream), cap);
    raise(GAVE_WAY, Severity::Info, told, Some(stream.to_owned()));
}

fn raise(key: &str, severity: Severity, title: String, panel: Option<String>) {
    let raised = Raise {
        key: key.to_owned(),
        severity,
        title,
        panel,
        workspace: None,
        actions: Vec::new(),
    };
    mozaic_reactor::spawn(async move {
        drop(mozaic_reactor::request(ATTENTION, &raised).await);
    });
}

fn left_stopped(stream: &str, reason: &str) -> Result<(), String> {
    let reason = format!("not resumed when {}", cause(reason).said);
    let stopped = SessionStopped {
        reason: reason.clone(),
    };
    mozaic_reactor::emit(stream, &stopped, None)?;
    session::log_down(stream, SessionDownHow::Stopped, &reason);
    Ok(())
}

fn end_stopped(stream: &str, reason: &str) -> Result<(), String> {
    if mozaic_reactor::query(stream, &StoppedSession {})?.is_none() {
        return Ok(());
    }
    let ended = SessionEnded {
        reason: reason.to_owned(),
    };
    mozaic_reactor::emit(stream, &ended, None)?;
    session::log_down(stream, SessionDownHow::Ended, reason);
    Ok(())
}

fn holding_up() -> Result<Vec<Holding>, String> {
    let workspaces = mozaic_reactor::query(WORKSPACES, &mozaic_workspace::Workspaces {})?;
    let terminals = workspaces.into_iter().flat_map(|workspace| {
        let name = workspace.name;
        workspace
            .panels
            .into_iter()
            .filter(|panel| panel.kind == TERMINAL)
            .map(move |panel| (name.clone(), panel.panel))
    });
    Ok(terminals
        .filter_map(|(name, terminal)| {
            let standing = match mozaic_reactor::query(&terminal, &WouldCutOff {}) {
                Ok(Some(work)) => Standing::Holding(work),
                Ok(None) => return None,
                Err(error) => Standing::Unreadable(error),
            };
            Some(Holding {
                place: format!("{name} · {}", terminal_name(&terminal)),
                standing,
            })
        })
        .collect())
}

impl Restarted for Agent {
    fn restarted(&mut self, reason: &str) -> Result<(), String> {
        self.account();
        let Ok(workspaces) = mozaic_reactor::query(WORKSPACES, &mozaic_workspace::Workspaces {})
        else {
            return Ok(());
        };
        let mut terminals: Vec<String> = workspaces
            .into_iter()
            .flat_map(|workspace| workspace.panels)
            .filter(|panel| panel.kind == TERMINAL)
            .map(|panel| panel.panel)
            .collect();
        let live =
            sessions::live(mozaic_reactor::query(PROVIDERS, &Sessions {}).unwrap_or_default());
        for strm in &live {
            if !terminals.contains(strm) && shell_open(strm) {
                terminals.push(strm.clone());
            }
        }
        let mut kept = Vec::new();
        for terminal in terminals {
            if self.resume(&terminal, reason) {
                kept.push(terminal.clone());
            }
            self.rewatch(&terminal);
        }
        let running = |strm: &str| {
            kept.iter().any(|kept| kept == strm)
                || self.streams.get(strm).is_some_and(Stream::alive)
        };
        for strm in sessions::not_running(&live, running) {
            session::log_down(&strm, SessionDownHow::Ended, NOT_RESUMED);
        }
        Ok(())
    }
}
