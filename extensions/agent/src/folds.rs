use std::borrow::Cow;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

use crate::mozaic_agent::{
    Adapter, Answer, AnswerChanged, AnswerDueReply, AnswerHeard, AnswerMoved, Ask, AskOption,
    AskedQuestionReply, AttachedExcerpt, AttachedExcerptsReply, AttachedPicture,
    AttachedPicturesReply, AttachedReply, Attachment, AttachmentsSent, AutomaticPicked,
    AutomaticProviderReply, BusyReply, CarryOnCancelled, CarryOnDismissed, CarryOnPlanned,
    CarryOnSent, CarryingOnReply, ChosenProviderReply, ClaudeStateReply, ClaudeUsageReply,
    CommandFinished, CommandStarted, CommandsOffered, CommandsRunningReply, ConfigChoice,
    ConfigOption, ConfigSelect, ConfigValue, ContentRef, Cost, CurrentProviderReply,
    CurrentSessionReply, DefaultProvider, Excerpt, ExcerptAttached, ExcerptDetached,
    FieldAttachment, Fold, ItemsReply, LastTurnsReply, LatestSaidReply, LimitRead, LimitReset,
    MessageAnswered, MessageReceived, MessageSent, ModeChanged, OfferedCommand,
    OfferedCommandsReply, OpenedSeen, OptionsChanged, OwedAnswer, PanelOpened, Part,
    PermissionAnswered, PermissionAsked, PictureAttached, PicturesSent, PlanReply, PlanUpdated,
    Prompt, PromptQueued, PromptsReply, Provider, ProviderChanged, ProviderChosen, ProviderPick,
    ProviderReady, ProviderState, ProviderStatus, ProviderStatusesReply, ProviderWanted,
    ProvidersListed, ProvidersReply, QuestionAnswer, QuestionAnswered, QuestionAsked,
    QueuedPromptsReply, RunStepsReply, RunningReply, Said, SaidAtReply, SendCardKeyReply,
    SendCardReply, SendDone, SendOpened, SendPicked, Session, SessionBarReply, SessionDown,
    SessionEnded, SessionFailed, SessionLive, SessionLost, SessionMeta, SessionRestarted,
    SessionRow, SessionStarted, SessionState, SessionStopped, SessionsReply, Steered,
    StoppedSessionReply, StreamProviderReply, Subagent, SubagentBegan, SubagentChanged,
    SubagentCost, SubagentProgressed, SubagentStarted, SubagentState, SubagentsReply, TextAdded,
    ThoughtHeard, Tool, ToolCall, ToolCalled, ToolLinesReply, ToolUpdated, Touched, Turn,
    TurnFilesReply, TurnFinished, TurnInterrupted, TurnOpened, TurnQuestion, TurnStarted,
    TurnStatus, Upcasters, Usage, UsageChanged, UsageLimitsReply, UsageStatusReply, Variable,
    WouldCutOffReply, v0_1_0, v0_2_0, v0_3_0, v0_4_0, v0_5_0, v0_7_0, v0_8_0, v0_9_0, v0_10_0,
    v0_11_0, v0_13_0,
};
use mozaic_ui::Progress;
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::cost::Costs;
use crate::marks::{Mark, Restarts, Told};
use crate::opened::{self, Opened};
use crate::paths::without_line;
use crate::progress::{Pulse, Standing};
use crate::roster::Roster;
use crate::running::{Ran, Shown};
use crate::runs::{Counted, Kept};
use crate::send::{Earlier, Sending};
use crate::stream::StartFailure;
use crate::{bar, excerpt, lines, names, pictures, questions, rail, send, stream};

const REMEMBERED: usize = 50;
const TOUCHED: usize = 200;
const UNTOUCHING: [&str; 3] = ["execute", "fetch", "think"];
const RESTARTED: &str = "its agent session started again before it finished";

#[derive(Default, Serialize, Deserialize)]
pub struct Agent {
    provider: Option<Provider>,
    #[serde(default)]
    providers: Vec<Provider>,
    #[serde(default)]
    statuses: Vec<ProviderStatus>,
    session: Option<Session>,
    turns: Vec<Turn>,
    #[serde(default)]
    attached: Vec<AttachedExcerpt>,
    #[serde(default)]
    pictures: Vec<AttachedPicture>,
    #[serde(default)]
    queued: Vec<String>,
    #[serde(default)]
    tools_at: HashMap<String, usize>,
    #[serde(default)]
    subagents_at: HashMap<String, u32>,
    #[serde(default)]
    began: Option<SubagentBegan>,
    #[serde(default)]
    kept: HashMap<u64, Kept>,
    #[serde(default)]
    usage: rail::Usage,
    #[serde(default)]
    open: Vec<u32>,
    #[serde(default)]
    afloat: Vec<u32>,
    #[serde(default)]
    own: HashSet<u64>,
    #[serde(default)]
    ran: Vec<Ran>,
    #[serde(default)]
    pulse: Pulse,
    #[serde(default)]
    costs: Costs,
    #[serde(default)]
    roster: Roster,
    #[serde(default)]
    opened: Opened,
    #[serde(default)]
    restarts: Restarts,
    #[serde(default)]
    chosen: String,
    #[serde(default)]
    default: String,
    #[serde(default)]
    automatic: Option<String>,
    #[serde(default)]
    failed_start: Option<StartFailure>,
    #[serde(default)]
    listed: Vec<ProviderPick>,
    #[serde(default)]
    listed_automatic: Option<String>,
    #[serde(default)]
    stopped: Option<String>,
    #[serde(default)]
    commands: Vec<OfferedCommand>,
    #[serde(default)]
    moved: Option<u32>,
    changed: stream::Changed,
    #[serde(default)]
    sending: Option<Sending>,
    #[serde(default)]
    due: HashMap<u32, OwedAnswer>,
    #[serde(default)]
    sent: Vec<Earlier>,
}

const UNSEEN_TOOL: &str = "Tool";

fn working(state: SubagentState) -> bool {
    matches!(state, SubagentState::Running | SubagentState::Waiting)
}

fn stop_working(turn: &mut Turn, reason: &str, at: u64) {
    for subagent in turn
        .subagents
        .iter_mut()
        .filter(|subagent| working(subagent.state))
    {
        subagent.state = SubagentState::Stopped;
        subagent.reason = Some(reason.to_owned());
        subagent.ended_at = Some(U64(at));
    }
}

fn begun(turn: u32, event: &Event<impl Sized>, cwd: String) -> Turn {
    Turn {
        turn,
        seq: U64(event.seq),
        prompt: String::new(),
        cwd,
        context_note: None,
        attachment: None,
        excerpts: Vec::new(),
        pictures: Vec::new(),
        sent_by: None,
        parts: Vec::new(),
        tools: Vec::new(),
        asking: Vec::new(),
        questions: Vec::new(),
        subagents: Vec::new(),
        status: TurnStatus::Running,
        stop_reason: None,
        duration_ms: None,
        started_at: U64(event.ts),
    }
}

fn turn_in(turns: &mut [Turn], turn: u32) -> Option<&mut Turn> {
    turns.iter_mut().rev().find(|found| found.turn == turn)
}

impl Agent {
    fn turn(&mut self, turn: u32) -> Option<&mut Turn> {
        turn_in(&mut self.turns, turn)
    }

    fn tool_at(&self, turn: u32, id: &str) -> Option<(usize, usize)> {
        let found = self.turns.iter().rposition(|found| found.turn == turn)?;
        let tools = &self.turns[found].tools;
        let indexed = (found + 1 == self.turns.len())
            .then(|| self.tools_at.get(id).copied())
            .flatten();
        let at = indexed
            .filter(|at| tools.get(*at).is_some_and(|tool| tool.id == id))
            .or_else(|| tools.iter().position(|tool| tool.id == id))?;
        Some((found, at))
    }

    fn tool(&mut self, turn: u32, id: &str) -> Option<&mut Tool> {
        let (found, at) = self.tool_at(turn, id)?;
        Some(&mut self.turns[found].tools[at])
    }

    fn tool_updated_unseen(&mut self, updated: ToolUpdated) -> Result<(), String> {
        let Some(turn) = turn_in(&mut self.turns, updated.turn) else {
            return Ok(());
        };
        let title = updated
            .title
            .or_else(|| updated.explanation.clone())
            .unwrap_or_else(|| UNSEEN_TOOL.to_owned());
        turn.parts.push(Part::Tool {
            value: updated.id.clone(),
        });
        turn.tools.push(Tool {
            id: updated.id,
            title,
            kind: "other".to_owned(),
            status: updated.status.unwrap_or_else(|| "completed".to_owned()),
            locations: Vec::new(),
            input: updated.input,
            output: updated.output,
            explanation: updated.explanation,
            answered: None,
            changes: updated.changes.unwrap_or_default(),
        });
        let at = turn.tools.len() - 1;
        if let Some(kept) = self.kept.get_mut(&turn.seq.0) {
            kept.called(&turn.parts, at, &turn.tools[at]);
        }
        Ok(())
    }

    fn begin(&mut self, turn: Turn) {
        self.tools_at.clear();
        self.pulse.began(turn.started_at.0);
        self.open.push(turn.turn);
        self.turns.push(turn);
        let open = &self.open;
        self.ran
            .retain(|ran| ran.running() || open.contains(&ran.turn()));
    }

    fn turn_running(&self, turn: u32) -> bool {
        self.open.contains(&turn)
            || self
                .turns
                .last()
                .is_some_and(|last| last.turn == turn && last.status == TurnStatus::Running)
    }

    fn shown(&self) -> Shown<'_> {
        let live: Vec<&Turn> = self.live().collect();
        Shown::of(&live, &self.ran, |turn| self.turn_running(turn))
    }

    fn live(&self) -> impl Iterator<Item = &Turn> {
        let last = self.turns.len().checked_sub(1);
        let held = self.afloat.iter().chain(&self.open);
        let open = held.filter_map(move |turn| {
            self.turns
                .iter()
                .enumerate()
                .rev()
                .find(|(_, found)| found.turn == *turn)
                .filter(|(at, _)| Some(*at) != last)
                .map(|(_, found)| found)
        });
        open.chain(self.turns.last())
    }

    fn agent(&self) -> Option<&ProviderPick> {
        let wanted = self.stream_provider();
        let id = Some(wanted.as_str())
            .filter(|wanted| !wanted.is_empty())
            .or(self.listed_automatic.as_deref())?;
        self.listed.iter().find(|pick| pick.provider == id)
    }

    fn agent_name(&self) -> Option<String> {
        self.agent().map(|pick| pick.name.clone())
    }

    fn standing(&self) -> Standing<'_> {
        Standing {
            session: self.session.as_ref(),
            live: self.live().collect(),
            last: self.turns.last(),
            pulse: &self.pulse,
            countdown: self.restarts.countdown(),
            stopped: self.stopped.is_some(),
        }
    }

    fn kept_of<'a>(&'a self, turn: &'a Turn) -> Cow<'a, Kept> {
        self.kept
            .get(&turn.seq.0)
            .map_or_else(|| Cow::Owned(Kept::of(turn)), Cow::Borrowed)
    }

    fn subagent(&mut self, session_id: &str) -> Option<&mut Subagent> {
        let turn = *self.subagents_at.get(session_id)?;
        self.turn(turn)?
            .subagents
            .iter_mut()
            .rev()
            .find(|subagent| subagent.session_id == session_id)
    }

    fn settle(&mut self, session_id: &str) {
        let Some(number) = self.subagents_at.get(session_id).copied() else {
            return;
        };
        let idle = self
            .turns
            .iter()
            .rev()
            .find(|found| found.turn == number)
            .is_none_or(|turn| !turn.subagents.iter().any(|each| working(each.state)));
        if idle {
            self.afloat.retain(|held| *held != number);
        }
    }

    fn end(
        &mut self,
        turn: u32,
        status: TurnStatus,
        stop_reason: String,
        at: u64,
    ) -> Result<(), String> {
        self.open.retain(|open| *open != turn);
        self.pulse.ended();
        let Some(turn) = turn_in(&mut self.turns, turn) else {
            return Ok(());
        };
        if let Some(kept) = self.kept.get_mut(&turn.seq.0) {
            kept.ended();
        }
        let stopped = (status == TurnStatus::Interrupted).then(|| stop_reason.clone());
        turn.status = status;
        turn.stop_reason = Some(stop_reason);
        turn.asking.clear();
        for waiting in turn
            .questions
            .iter_mut()
            .filter(|each| each.answer.is_none())
        {
            waiting.answer = Some(QuestionAnswer::Cancelled);
        }
        let number = turn.turn;
        match stopped {
            Some(reason) => stop_working(turn, &reason, at),
            None if turn
                .subagents
                .iter()
                .any(|subagent| working(subagent.state)) =>
            {
                self.afloat.retain(|held| *held != number);
                self.afloat.push(number);
            }
            None => {}
        }
        Ok(())
    }
}

impl Fold for Agent {
    fn provider_ready(&mut self, event: Event<ProviderReady>) -> Result<(), String> {
        let provider = event.payload.provider;
        self.providers
            .retain(|each| each.provider != provider.provider);
        self.providers.push(provider.clone());
        self.provider = Some(provider);
        Ok(())
    }

    fn provider_changed(&mut self, event: Event<ProviderChanged>) -> Result<(), String> {
        let status = event.payload.status;
        self.statuses
            .retain(|each| each.provider != status.provider);
        self.statuses.push(status);
        Ok(())
    }

    fn provider_chosen(&mut self, event: Event<ProviderChosen>) -> Result<(), String> {
        self.chosen = event.payload.provider;
        self.failed_start = None;
        Ok(())
    }

    fn default_provider(&mut self, event: Event<DefaultProvider>) -> Result<(), String> {
        self.default = event.payload.provider;
        Ok(())
    }

    fn providers_listed(&mut self, event: Event<ProvidersListed>) -> Result<(), String> {
        self.listed = event.payload.providers;
        self.listed_automatic = event.payload.automatic;
        Ok(())
    }

    fn automatic_picked(&mut self, event: Event<AutomaticPicked>) -> Result<(), String> {
        self.automatic = Some(event.payload.provider);
        Ok(())
    }

    fn session_started(&mut self, event: Event<SessionStarted>) -> Result<(), String> {
        let started = event.payload;
        let resumed = self
            .session
            .as_ref()
            .is_some_and(|session| session.session_id == started.session_id);
        self.costs.started(resumed);
        self.session = Some(Session {
            provider: started.provider,
            session_id: started.session_id,
            cwd: started.cwd,
            agent_version: started.agent_version,
            adapter_version: started.adapter_version,
            mode: started.mode,
            modes: started.modes,
            steering: started.steering,
            options: started.options,
            usage: None,
            ended: None,
            place: started.place,
        });
        self.stopped = None;
        self.failed_start = None;
        if !self.restarts.session_started() {
            self.queued.clear();
        }
        for turn in std::mem::take(&mut self.open) {
            self.end(
                turn,
                TurnStatus::Interrupted,
                RESTARTED.to_owned(),
                event.ts,
            )?;
        }
        for turn in std::mem::take(&mut self.afloat) {
            if let Some(turn) = turn_in(&mut self.turns, turn) {
                stop_working(turn, RESTARTED, event.ts);
            }
        }
        Ok(())
    }

    fn session_live(&mut self, event: Event<SessionLive>) -> Result<(), String> {
        let SessionLive {
            strm,
            provider,
            panel,
            workspace,
            ..
        } = event.payload;
        let known = self.providers.iter().find(|each| each.provider == provider);
        self.roster.live(SessionRow {
            strm,
            panel,
            workspace,
            provider_name: known.map_or_else(|| provider.clone(), |each| each.name.clone()),
            place: known.and_then(|each| each.place.clone()),
            provider,
            state: SessionState::Live,
            since: U64(event.ts),
            reason: None,
            cost: None,
        });
        Ok(())
    }

    fn session_down(&mut self, event: Event<SessionDown>) -> Result<(), String> {
        let SessionDown { strm, how, reason } = event.payload;
        self.roster.down(&strm, how, reason, event.ts);
        Ok(())
    }

    fn sessions(&self) -> SessionsReply {
        self.roster.rows()
    }

    fn session_failed(&mut self, event: Event<SessionFailed>) -> Result<(), String> {
        let SessionFailed {
            provider,
            reason,
            name,
            ..
        } = event.payload;
        let restarting = self.restarts.failed(reason.clone());
        self.failed_start = (!restarting).then(|| StartFailure {
            name: name.unwrap_or(provider),
            reason,
            at: event.ts,
        });
        Ok(())
    }

    fn session_restarted(&mut self, event: Event<SessionRestarted>) -> Result<(), String> {
        let SessionRestarted { turn, reason, when } = event.payload;
        let Some(cut) = self.turns.iter().rev().find(|found| found.turn == turn) else {
            return Ok(());
        };
        let helpers: Vec<&Subagent> = self
            .live()
            .flat_map(|live| live.subagents.iter())
            .filter(|subagent| working(subagent.state))
            .collect();
        let told = Told::of(
            cut,
            &helpers,
            |tool| self.pulse.running_since(tool),
            event.ts,
        );
        let mark = Mark {
            turn,
            at: event.ts,
            reason,
            when,
            told,
            ask: None,
            planned: None,
            cancelled: false,
            failure: None,
            settled: false,
        };
        self.restarts
            .restarted(event.ts, self.pulse.last_heard(), mark);
        Ok(())
    }

    fn session_lost(&mut self, event: Event<SessionLost>) -> Result<(), String> {
        self.restarts.lost(event.payload.reason);
        Ok(())
    }

    fn carry_on_planned(&mut self, event: Event<CarryOnPlanned>) -> Result<(), String> {
        self.restarts
            .planned(event.payload.turn, event.payload.send_at.0);
        Ok(())
    }

    fn carry_on_cancelled(&mut self, event: Event<CarryOnCancelled>) -> Result<(), String> {
        self.restarts.cancelled(event.payload.turn);
        Ok(())
    }

    fn carry_on_sent(&mut self, event: Event<CarryOnSent>) -> Result<(), String> {
        self.restarts.sent(event.payload.turn);
        Ok(())
    }

    fn carry_on_dismissed(&mut self, event: Event<CarryOnDismissed>) -> Result<(), String> {
        self.restarts.dismissed(event.payload.turn);
        Ok(())
    }

    fn session_stopped(&mut self, event: Event<SessionStopped>) -> Result<(), String> {
        if self
            .session
            .as_ref()
            .is_some_and(|session| session.ended.is_none())
        {
            self.stopped = Some(event.payload.reason);
        }
        Ok(())
    }

    fn session_ended(&mut self, event: Event<SessionEnded>) -> Result<(), String> {
        if let Some(session) = &mut self.session {
            session.ended = Some(event.payload.reason);
        }
        self.stopped = None;
        self.failed_start = None;
        self.queued.clear();
        Ok(())
    }

    fn mode_changed(&mut self, event: Event<ModeChanged>) -> Result<(), String> {
        if let Some(session) = &mut self.session {
            session.mode = Some(event.payload.mode);
        }
        Ok(())
    }

    fn commands_offered(&mut self, event: Event<CommandsOffered>) -> Result<(), String> {
        self.commands = event.payload.commands;
        Ok(())
    }

    fn usage_changed(&mut self, event: Event<UsageChanged>) -> Result<(), String> {
        let changed = event.payload.usage;
        if let Some(cost) = &changed.cost {
            self.costs.read(cost);
        }
        if let Some(session) = &mut self.session {
            session.usage = Some(Usage {
                cost: self.costs.total(),
                ..changed
            });
        }
        Ok(())
    }

    fn subagent_cost(&mut self, event: Event<SubagentCost>) -> Result<(), String> {
        let spent = event.payload;
        self.costs.read_subagent(&spent.session_id, &spent.cost);
        if let Some(usage) = self
            .session
            .as_mut()
            .and_then(|session| session.usage.as_mut())
        {
            usage.cost = self.costs.total();
        }
        Ok(())
    }

    fn options_changed(&mut self, event: Event<OptionsChanged>) -> Result<(), String> {
        if let Some(session) = &mut self.session {
            session.options = event.payload.options;
        }
        Ok(())
    }

    fn turn_started(&mut self, event: Event<TurnStarted>) -> Result<(), String> {
        if !self.queued.is_empty() {
            self.queued.remove(0);
        }
        let turn = begun(event.payload.turn, &event, String::new());
        let started = event.payload;
        self.opened.seen();
        self.restarts.turn_started(started.turn);
        self.begin(Turn {
            prompt: started.prompt,
            cwd: started.cwd,
            context_note: started.context_note,
            attachment: started.attachment,
            excerpts: started.excerpts,
            ..turn
        });
        Ok(())
    }

    fn message_received(&mut self, event: Event<MessageReceived>) -> Result<(), String> {
        let MessageReceived {
            turn,
            request,
            terminal,
            name,
            reply,
        } = event.payload;
        let Some(started) = self.turn(turn) else {
            return Ok(());
        };
        started.sent_by = Some(names::sender_signed(&terminal, &name));
        let (seq, started_at) = (started.seq, started.started_at);
        if reply {
            self.due.insert(
                turn,
                OwedAnswer {
                    terminal,
                    name,
                    seq,
                    request,
                    started_at,
                },
            );
        }
        Ok(())
    }

    fn message_sent(&mut self, event: Event<MessageSent>) -> Result<(), String> {
        let MessageSent {
            turn,
            request,
            asked,
            ..
        } = event.payload;
        self.sent.push(Earlier {
            turn,
            request,
            asked,
        });
        if self.sent.len() > REMEMBERED {
            self.sent.remove(0);
        }
        Ok(())
    }

    fn answer_heard(&mut self, event: Event<AnswerHeard>) -> Result<(), String> {
        let AnswerHeard {
            request,
            name,
            took_ms,
        } = event.payload;
        let Some(at) = self.sent.iter().position(|sent| sent.request == request) else {
            return Ok(());
        };
        let sent = self.sent.remove(at);
        let titles = [
            names::sent_to_title(&sent.asked, true),
            names::sent_to_title(&sent.asked, false),
        ];
        let sending = self.turn(sent.turn).and_then(|turn| {
            turn.tools.iter_mut().rev().find(|tool| {
                tool.explanation
                    .as_ref()
                    .is_some_and(|said| titles.contains(said))
            })
        });
        if let Some(tool) = sending {
            tool.explanation = Some(send::answered_title(&sent.asked, &name, took_ms.0));
        }
        Ok(())
    }

    fn message_answered(&mut self, event: Event<MessageAnswered>) -> Result<(), String> {
        self.due.remove(&event.payload.turn);
        Ok(())
    }

    fn send_opened(&mut self, event: Event<SendOpened>) -> Result<(), String> {
        let SendOpened {
            excerpt,
            origin,
            agents,
            picked,
        } = event.payload;
        self.sending = Some(Sending {
            excerpt,
            from: origin,
            agents,
            picked,
            done: None,
        });
        Ok(())
    }

    fn send_done(&mut self, event: Event<SendDone>) -> Result<(), String> {
        if let Some(sending) = &mut self.sending {
            sending.done = Some(event.payload.text);
        }
        Ok(())
    }

    fn send_picked(&mut self, event: Event<SendPicked>) -> Result<(), String> {
        if let Some(sending) = &mut self.sending {
            sending.pick(&event.payload.terminal);
        }
        Ok(())
    }

    fn send_card(&self) -> SendCardReply {
        send::card(self.sending.as_ref())
    }

    fn send_card_key(&self) -> SendCardKeyReply {
        self.sending.as_ref().map(|_| names::CARD_KEY.to_owned())
    }

    fn answer_due(&self, turn: u32) -> AnswerDueReply {
        self.due.get(&turn).cloned()
    }

    fn turn_opened(&mut self, event: Event<TurnOpened>) -> Result<(), String> {
        self.own.insert(event.seq);
        let turn = begun(event.payload.turn, &event, event.payload.cwd.clone());
        self.begin(turn);
        Ok(())
    }

    fn text_added(&mut self, event: Event<TextAdded>) -> Result<(), String> {
        let added = event.payload;
        self.pulse.wrote(event.ts);
        let Some(turn) = turn_in(&mut self.turns, added.turn) else {
            return Ok(());
        };
        if let Some(kept) = self.kept.get_mut(&turn.seq.0) {
            kept.wrote(&added.text);
        }
        match turn.parts.last_mut() {
            Some(Part::Text { value }) => value.push_str(&added.text),
            _ => turn.parts.push(Part::Text { value: added.text }),
        }
        Ok(())
    }

    fn steered(&mut self, event: Event<Steered>) -> Result<(), String> {
        let steered = event.payload;
        self.opened.seen();
        if let Some(turn) = self.turn(steered.turn) {
            turn.parts.push(Part::Steered {
                value: steered.text,
            });
        }
        Ok(())
    }

    fn prompt_queued(&mut self, event: Event<PromptQueued>) -> Result<(), String> {
        self.queued.push(event.payload.text);
        Ok(())
    }

    fn tool_called(&mut self, event: Event<ToolCalled>) -> Result<(), String> {
        let ToolCalled { turn, tool: call } = event.payload;
        let latest = self.turns.last().is_some_and(|last| last.turn == turn);
        let id = call.id.clone();
        let label = call.explanation.as_deref().unwrap_or(&call.title);
        self.pulse.called(&id, label, &call.status, event.ts);
        let Some(turn) = turn_in(&mut self.turns, turn) else {
            return Ok(());
        };
        turn.parts.push(Part::Tool { value: id.clone() });
        let at = turn.tools.len();
        turn.tools.push(Tool {
            id: call.id,
            title: call.title,
            kind: call.kind,
            status: call.status,
            locations: call.locations,
            input: call.input,
            output: None,
            explanation: call.explanation,
            answered: None,
            changes: call.changes,
        });
        match self.kept.entry(turn.seq.0) {
            Entry::Occupied(mut kept) => kept.get_mut().called(&turn.parts, at, &turn.tools[at]),
            Entry::Vacant(vacant) => {
                vacant.insert(Kept::of(turn));
            }
        }
        if latest {
            self.tools_at.insert(id, at);
        }
        Ok(())
    }

    fn tool_updated(&mut self, event: Event<ToolUpdated>) -> Result<(), String> {
        let updated = event.payload;
        let label = updated.explanation.as_deref().or(updated.title.as_deref());
        self.pulse
            .updated(&updated.id, label, updated.status.as_deref(), event.ts);
        let Some((found, at)) = self.tool_at(updated.turn, &updated.id) else {
            return self.tool_updated_unseen(updated);
        };
        let turn = &mut self.turns[found];
        let tool = &mut turn.tools[at];
        let before = Counted::of(tool);
        if let Some(status) = updated.status {
            tool.status = status;
        }
        if let Some(title) = updated.title {
            tool.title = title;
        }
        if updated.input.is_some() {
            tool.input = updated.input;
        }
        if updated.output.is_some() {
            tool.output = updated.output;
        }
        if updated.explanation.is_some() {
            tool.explanation = updated.explanation;
        }
        if let Some(changes) = updated.changes {
            tool.changes = changes;
        }
        if let Some(kept) = self.kept.get_mut(&turn.seq.0) {
            kept.updated(at, &before, &Counted::of(tool));
        }
        Ok(())
    }

    fn permission_asked(&mut self, event: Event<PermissionAsked>) -> Result<(), String> {
        let PermissionAsked { turn, ask } = event.payload;
        if let Some(turn) = self.turn(turn) {
            turn.asking.push(ask);
        }
        Ok(())
    }

    fn permission_answered(&mut self, event: Event<PermissionAnswered>) -> Result<(), String> {
        let answered = event.payload;
        let Some(turn) = self.turn(answered.turn) else {
            return Ok(());
        };
        let Some(ask) = turn.asking.iter().find(|ask| ask.ask == answered.ask) else {
            return Ok(());
        };
        let kind = answered.chosen.as_ref().and_then(|chosen| {
            ask.options
                .iter()
                .find(|option| &option.id == chosen)
                .map(|option| option.kind.as_str())
        });
        let answer = match kind {
            None => Answer::Cancelled,
            Some(kind) if kind.starts_with("allow") => Answer::Allowed,
            Some(_) => Answer::Rejected,
        };
        let tool = ask.tool.clone();
        turn.asking.retain(|ask| ask.ask != answered.ask);
        if let Some(tool) = self.tool(answered.turn, &tool) {
            tool.answered = Some(answer);
        }
        Ok(())
    }

    fn question_asked(&mut self, event: Event<QuestionAsked>) -> Result<(), String> {
        let QuestionAsked { turn, question } = event.payload;
        if let Some(turn) = self.turn(turn) {
            turn.questions.push(TurnQuestion {
                question,
                answer: None,
            });
        }
        Ok(())
    }

    fn question_answered(&mut self, event: Event<QuestionAnswered>) -> Result<(), String> {
        let QuestionAnswered {
            turn,
            question,
            answer,
        } = event.payload;
        let Some(found) = self.turn(turn) else {
            return Ok(());
        };
        if let Some(asked) = found
            .questions
            .iter_mut()
            .find(|asked| asked.question.question == question)
        {
            asked.answer = Some(answer);
        }
        Ok(())
    }

    fn answer_changed(&mut self, event: Event<AnswerChanged>) -> Result<(), String> {
        let AnswerChanged {
            turn,
            question,
            answer,
        } = event.payload;
        let Some(found) = self.turn(turn) else {
            return Ok(());
        };
        let was = found
            .questions
            .iter_mut()
            .find(|asked| asked.question.question == question)
            .and_then(|asked| asked.answer.replace(QuestionAnswer::Answered(answer)));
        if let Some(was) = was {
            self.changed.insert(question, was);
        }
        Ok(())
    }

    fn turn_finished(&mut self, event: Event<TurnFinished>) -> Result<(), String> {
        let finished = event.payload;
        self.end(
            finished.turn,
            TurnStatus::Finished,
            finished.stop_reason,
            event.ts,
        )?;
        if let Some(turn) = self.turn(finished.turn) {
            turn.duration_ms = Some(finished.duration_ms);
        }
        Ok(())
    }

    fn turn_interrupted(&mut self, event: Event<TurnInterrupted>) -> Result<(), String> {
        let interrupted = event.payload;
        self.end(
            interrupted.turn,
            TurnStatus::Interrupted,
            interrupted.reason,
            event.ts,
        )
    }

    fn subagent_started(&mut self, event: Event<SubagentStarted>) -> Result<(), String> {
        let SubagentStarted {
            turn,
            session_id,
            strm,
            title,
            role,
            ..
        } = event.payload;
        let at = U64(event.ts);
        let Some(found) = self.turn(turn) else {
            return Ok(());
        };
        if found
            .subagents
            .iter()
            .any(|subagent| subagent.session_id == session_id)
        {
            return Ok(());
        }
        found.parts.push(Part::Subagent {
            value: session_id.clone(),
        });
        found.subagents.push(Subagent {
            session_id: session_id.clone(),
            strm,
            title,
            role,
            state: SubagentState::Running,
            reason: None,
            last_tool: None,
            tools: 0,
            started_at: at,
            active_at: at,
            ended_at: None,
        });
        self.subagents_at.insert(session_id, turn);
        Ok(())
    }

    fn subagent_changed(&mut self, event: Event<SubagentChanged>) -> Result<(), String> {
        let changed = event.payload;
        let at = U64(event.ts);
        self.pulse.heard(event.ts);
        if let Some(subagent) = self.subagent(&changed.session_id) {
            subagent.state = changed.state;
            subagent.reason = changed.reason;
            subagent.active_at = at;
            subagent.ended_at = (!working(changed.state)).then_some(at);
        }
        if !working(changed.state) {
            self.settle(&changed.session_id);
        }
        Ok(())
    }

    fn subagent_progressed(&mut self, event: Event<SubagentProgressed>) -> Result<(), String> {
        let progressed = event.payload;
        let at = U64(event.ts);
        self.pulse.heard(event.ts);
        if let Some(subagent) = self.subagent(&progressed.session_id) {
            subagent.last_tool = Some(progressed.last_tool);
            subagent.tools = progressed.tools;
            subagent.active_at = at;
        }
        Ok(())
    }

    fn subagent_began(&mut self, event: Event<SubagentBegan>) -> Result<(), String> {
        self.began = Some(event.payload);
        Ok(())
    }

    fn plan_updated(&mut self, event: Event<PlanUpdated>) -> Result<(), String> {
        self.pulse.planned(event.payload.entries, event.ts);
        Ok(())
    }

    fn thought_heard(&mut self, event: Event<ThoughtHeard>) -> Result<(), String> {
        self.pulse.thought(event.ts);
        Ok(())
    }

    fn panel_opened(&mut self, event: Event<PanelOpened>) -> Result<(), String> {
        let Some(turn) = self.turns.last() else {
            return Ok(());
        };
        let moved = self.moved.take_if(|moved| *moved == turn.turn);
        let tool = turn
            .tools
            .last()
            .filter(|_| moved.is_none())
            .map(|tool| tool.id.clone());
        self.opened.land(event.payload.panel, turn.turn, tool);
        Ok(())
    }

    fn answer_moved(&mut self, event: Event<AnswerMoved>) -> Result<(), String> {
        let moved = event.payload;
        if let Some(Part::Text { value }) =
            self.turn(moved.turn).and_then(|turn| turn.parts.last_mut())
        {
            *value = lines::first_line(value).to_owned();
        }
        self.moved = Some(moved.turn);
        Ok(())
    }

    fn opened_seen(&mut self, event: Event<OpenedSeen>) -> Result<(), String> {
        self.opened.looked_at(&event.payload.panels);
        Ok(())
    }

    fn command_started(&mut self, event: Event<CommandStarted>) -> Result<(), String> {
        self.ran.push(Ran::started(event.payload));
        Ok(())
    }

    fn command_finished(&mut self, event: Event<CommandFinished>) -> Result<(), String> {
        let finished = event.payload;
        if let Some(ran) = self
            .ran
            .iter_mut()
            .rev()
            .find(|ran| ran.block() == finished.block)
        {
            ran.finish(finished);
        }
        Ok(())
    }

    fn limit_read(&mut self, event: Event<LimitRead>) -> Result<(), String> {
        self.usage.read(event.payload.limit);
        Ok(())
    }

    fn limit_reset(&mut self, event: Event<LimitReset>) -> Result<(), String> {
        self.usage.reset(event.payload.window);
        Ok(())
    }

    fn excerpt_attached(&mut self, event: Event<ExcerptAttached>) -> Result<(), String> {
        let attached = event.payload.attached;
        if self.attached.iter().all(|each| each.key != attached.key) {
            self.attached.push(attached);
        }
        Ok(())
    }

    fn picture_attached(&mut self, event: Event<PictureAttached>) -> Result<(), String> {
        let attached = event.payload.attached;
        if self.pictures.iter().all(|each| each.key != attached.key) {
            self.pictures.push(attached);
        }
        Ok(())
    }

    fn pictures_sent(&mut self, event: Event<PicturesSent>) -> Result<(), String> {
        let PicturesSent { turn, pictures } = event.payload;
        if let Some(found) = self.turns.iter_mut().rev().find(|found| found.turn == turn) {
            found.pictures.extend(pictures);
        }
        Ok(())
    }

    fn excerpt_detached(&mut self, event: Event<ExcerptDetached>) -> Result<(), String> {
        self.attached.retain(|each| each.key != event.payload.key);
        self.pictures.retain(|each| each.key != event.payload.key);
        Ok(())
    }

    fn attachments_sent(&mut self, event: Event<AttachmentsSent>) -> Result<(), String> {
        let sent = event.payload.keys;
        self.attached.retain(|each| !sent.contains(&each.key));
        self.pictures.retain(|each| !sent.contains(&each.key));
        Ok(())
    }

    fn current_provider(&self) -> CurrentProviderReply {
        self.provider.clone()
    }

    fn providers(&self) -> ProvidersReply {
        self.providers.clone()
    }

    fn provider_statuses(&self) -> ProviderStatusesReply {
        self.statuses.clone()
    }

    fn stream_provider(&self) -> StreamProviderReply {
        let open = self
            .session
            .as_ref()
            .filter(|session| session.ended.is_none())
            .map(|session| &session.provider);
        let chosen = Some(&self.chosen).filter(|chosen| !chosen.is_empty());
        open.or(chosen).unwrap_or(&self.default).clone()
    }

    fn chosen_provider(&self) -> ChosenProviderReply {
        self.chosen.clone()
    }

    fn automatic_provider(&self) -> AutomaticProviderReply {
        self.automatic.clone()
    }

    fn current_session(&self) -> CurrentSessionReply {
        self.session.clone()
    }

    fn offered_commands(&self) -> OfferedCommandsReply {
        self.commands.clone()
    }

    fn last_turns(&self, count: u32) -> LastTurnsReply {
        let skip = self.turns.len().saturating_sub(count as usize);
        self.turns[skip..].to_vec()
    }

    fn carrying_on(&self, now: U64) -> CarryingOnReply {
        self.restarts.offer(now.0)
    }

    fn queued_prompts(&self) -> QueuedPromptsReply {
        if self.restarts.keeping() {
            self.queued.clone()
        } else {
            Vec::new()
        }
    }

    fn items(&self, count: u32) -> ItemsReply {
        let skip = self.turns.len().saturating_sub(count as usize);
        let queued: Vec<&str> = self.queued.iter().map(String::as_str).collect();
        let mut items = stream::items(
            &self.turns[skip..],
            |turn| self.kept_of(turn),
            |turn| self.own.contains(&turn.seq.0),
            &queued,
            &self.changed,
            |turn| self.opened.notes(turn.turn).by(self.agent_name()),
            &self.restarts,
        );
        items.extend(self.failed_start.as_ref().map(stream::start_failed));
        items
    }

    fn run_steps(&self, seq: U64, run: u32) -> RunStepsReply {
        let Some(turn) = self.turns.iter().rev().find(|turn| turn.seq == seq) else {
            return Vec::new();
        };
        let kept = self.kept_of(turn);
        kept.runs
            .get(run as usize)
            .map(|found| {
                stream::run_steps(
                    turn,
                    found,
                    &self.opened.notes(turn.turn).by(self.agent_name()),
                )
            })
            .unwrap_or_default()
    }

    fn session_bar(&self) -> SessionBarReply {
        let agent = self.agent();
        bar::led_by(
            bar::provider(
                agent.map(|pick| pick.name.as_str()),
                agent.and_then(|pick| pick.place.as_deref()),
                self.listed.len(),
            ),
            bar::items(
                self.session.as_ref(),
                self.claude_state(),
                self.shown().chip(),
                self.turns
                    .last()
                    .is_some_and(|turn| turn.status == TurnStatus::Running),
                self.costs.lines(),
                self.opened
                    .floating()
                    .map(|block| opened::by(self.agent_name().as_deref(), block)),
            ),
        )
    }

    fn claude_state(&self) -> ClaudeStateReply {
        self.standing().progress().map(|progress| Progress {
            agent_name: self.agent_name(),
            ..progress
        })
    }

    fn stopped_session(&self) -> StoppedSessionReply {
        self.stopped.clone()
    }

    fn would_cut_off(&self) -> WouldCutOffReply {
        self.standing().mid_work()
    }

    fn plan(&self) -> PlanReply {
        self.pulse.blocks()
    }

    fn running(&self) -> RunningReply {
        self.shown().blocks()
    }

    fn commands_running(&self) -> CommandsRunningReply {
        self.ran
            .iter()
            .filter(|ran| ran.running())
            .map(|ran| ran.command().clone())
            .collect()
    }

    fn attached(&self) -> AttachedReply {
        let excerpts = self.attached.iter().map(|each| FieldAttachment {
            key: each.key.clone(),
            label: excerpt::excerpt_label(&each.excerpt),
            image: None,
        });
        let pictures = self.pictures.iter().map(|each| FieldAttachment {
            key: each.key.clone(),
            label: pictures::chip_label(each),
            image: Some(each.picture.image.hash.clone()),
        });
        excerpts.chain(pictures).collect()
    }

    fn attached_excerpts(&self) -> AttachedExcerptsReply {
        self.attached.clone()
    }

    fn attached_pictures(&self) -> AttachedPicturesReply {
        self.pictures.clone()
    }

    fn latest_said(&self) -> LatestSaidReply {
        self.turns.last().map(said)
    }

    fn turn_files(&self, turn: u32) -> TurnFilesReply {
        self.turns
            .iter()
            .rev()
            .find(|found| found.turn == turn)
            .map_or_else(
                || Touched {
                    paths: Vec::new(),
                    inputs: Vec::new(),
                },
                touched,
            )
    }

    fn said_at(&self, seq: U64) -> SaidAtReply {
        self.turns
            .iter()
            .rev()
            .find(|turn| turn.seq == seq)
            .map(said)
    }

    fn subagents(&self) -> SubagentsReply {
        self.live()
            .flat_map(|turn| turn.subagents.iter().cloned())
            .collect()
    }

    fn asked_question(&self, question: String) -> AskedQuestionReply {
        let turn = questions::turn_of(&question)?;
        self.turns
            .iter()
            .rev()
            .find(|found| found.turn == turn)?
            .questions
            .iter()
            .find(|asked| asked.question.question == question)
            .cloned()
    }

    fn tool_lines(&self, count: u32) -> ToolLinesReply {
        let Some(turn) = self.turns.last() else {
            return Vec::new();
        };
        let skip = turn.tools.len().saturating_sub(count as usize);
        turn.tools[skip..].iter().map(stream::tool_line).collect()
    }

    fn usage_limits(&self) -> UsageLimitsReply {
        self.usage.limits()
    }

    fn claude_usage(&self) -> ClaudeUsageReply {
        self.usage.blocks()
    }

    fn usage_status(&self) -> UsageStatusReply {
        Some(self.usage.status())
    }

    fn busy(&self) -> BusyReply {
        !self.open.is_empty()
            || !self.afloat.is_empty()
            || self
                .turns
                .last()
                .is_some_and(|turn| turn.status == TurnStatus::Running)
    }

    fn prompts(&self) -> PromptsReply {
        let mut asked: Vec<String> = Vec::new();
        for turn in self.turns.iter().rev() {
            if self.own.contains(&turn.seq.0) {
                continue;
            }
            if asked.last() != Some(&turn.prompt) {
                asked.push(turn.prompt.clone());
            }
            if asked.len() == REMEMBERED {
                break;
            }
        }
        asked
    }
}

fn touched(turn: &Turn) -> Touched {
    let mut touched = Touched {
        paths: Vec::new(),
        inputs: Vec::new(),
    };
    for tool in &turn.tools {
        let named: Vec<&String> = tool
            .locations
            .iter()
            .chain(tool.changes.iter().map(|change| &change.path))
            .collect();
        if named.is_empty() && !UNTOUCHING.contains(&tool.kind.as_str()) {
            touched.inputs.extend(tool.input.clone());
        }
        for path in named {
            let path = without_line(path);
            if path.starts_with('/') && !touched.paths.iter().any(|seen| seen == path) {
                touched.paths.push(path.to_owned());
            }
        }
        if touched.paths.len() + touched.inputs.len() >= TOUCHED {
            break;
        }
    }
    touched
}

fn said(turn: &Turn) -> Said {
    Said {
        turn: turn.turn,
        seq: turn.seq,
        prompt: turn.prompt.clone(),
        texts: turn
            .parts
            .iter()
            .filter_map(|part| match part {
                Part::Text { value } => Some(value.clone()),
                Part::Tool { .. } | Part::Steered { .. } | Part::Subagent { .. } => None,
            })
            .collect(),
        status: turn.status,
    }
}

fn content_0_1_0(old: Option<v0_1_0::ContentRef>) -> Option<v0_2_0::ContentRef> {
    old.map(|old| v0_2_0::ContentRef {
        hash: old.hash,
        bytes: old.bytes,
    })
}

fn content_0_5_0(old: Option<v0_5_0::ContentRef>) -> Option<ContentRef> {
    old.map(|old| ContentRef {
        hash: old.hash,
        bytes: old.bytes,
    })
}

fn content_0_9_0(old: Option<v0_9_0::ContentRef>) -> Option<ContentRef> {
    old.map(|old| ContentRef {
        hash: old.hash,
        bytes: old.bytes,
    })
}

fn attachment_0_7_0(old: Option<v0_7_0::Attachment>) -> Option<v0_8_0::Attachment> {
    old.map(|old| v0_8_0::Attachment {
        command: old.command,
        exit_code: old.exit_code,
        lines: old.lines,
        cut: old.cut,
        output: ContentRef {
            hash: old.output.hash,
            bytes: old.output.bytes,
        },
    })
}

fn attachment_0_11_0(old: Option<v0_11_0::Attachment>) -> Option<Attachment> {
    old.map(|old| Attachment {
        command: old.command,
        exit_code: old.exit_code,
        lines: old.lines,
        cut: old.cut,
        output: old.output,
    })
}

fn excerpt_0_11_0(old: v0_11_0::Excerpt) -> Excerpt {
    Excerpt {
        path: old.path,
        first_line: old.first_line,
        last_line: old.last_line,
        text: old.text,
        source: None,
    }
}

fn config_option_0_13_0(old: v0_13_0::ConfigOption) -> ConfigOption {
    ConfigOption {
        id: old.id,
        name: old.name,
        description: old.description,
        category: old.category,
        value: match old.value {
            v0_13_0::ConfigValue::Select(select) => ConfigValue::Select(ConfigSelect {
                current: select.current,
                choices: select
                    .choices
                    .into_iter()
                    .map(|choice| ConfigChoice {
                        value: choice.value,
                        name: choice.name,
                        description: choice.description,
                        group: choice.group,
                    })
                    .collect(),
            }),
            v0_13_0::ConfigValue::Boolean { value } => ConfigValue::Boolean { value },
        },
    }
}

impl Upcasters for Agent {
    fn provider_ready_0_8_0(old: v0_8_0::ProviderReady) -> v0_9_0::ProviderReady {
        v0_9_0::ProviderReady {
            name: old.provider.clone(),
            provider: old.provider,
            program: old.program,
            args: old.args,
            env: old
                .env
                .into_iter()
                .map(|variable| v0_9_0::Variable {
                    name: variable.name,
                    value: variable.value,
                })
                .collect(),
            agent_version: old.agent_version,
            adapter_version: old.adapter_version,
            adapter: None,
            meta: None,
            sign_in: None,
            start_mode: old.start_mode,
            fallback: old.fallback,
        }
    }

    fn tool_called_0_1_0(old: v0_1_0::ToolCalled) -> v0_2_0::ToolCalled {
        let tool = old.tool;
        v0_2_0::ToolCalled {
            turn: old.turn,
            tool: v0_2_0::ToolCall {
                id: tool.id,
                title: tool.title,
                kind: tool.kind,
                status: tool.status,
                locations: tool.locations,
                input: content_0_1_0(tool.input),
                explanation: None,
            },
        }
    }

    fn tool_updated_0_1_0(old: v0_1_0::ToolUpdated) -> v0_2_0::ToolUpdated {
        v0_2_0::ToolUpdated {
            turn: old.turn,
            id: old.id,
            title: old.title,
            status: old.status,
            input: content_0_1_0(old.input),
            output: content_0_1_0(old.output),
            explanation: None,
        }
    }

    fn tool_called_0_5_0(old: v0_5_0::ToolCalled) -> ToolCalled {
        let tool = old.tool;
        ToolCalled {
            turn: old.turn,
            tool: ToolCall {
                id: tool.id,
                title: tool.title,
                kind: tool.kind,
                status: tool.status,
                locations: tool.locations,
                input: content_0_5_0(tool.input),
                explanation: tool.explanation,
                changes: Vec::new(),
            },
        }
    }

    fn tool_updated_0_5_0(old: v0_5_0::ToolUpdated) -> ToolUpdated {
        ToolUpdated {
            turn: old.turn,
            id: old.id,
            title: old.title,
            status: old.status,
            input: content_0_5_0(old.input),
            output: content_0_5_0(old.output),
            explanation: old.explanation,
            changes: None,
        }
    }

    fn prompt_0_2_0(old: v0_2_0::Prompt) -> v0_3_0::Prompt {
        v0_3_0::Prompt {
            text: old.text,
            cwd: old.cwd,
            attachment: None,
        }
    }

    fn prompt_0_7_0(old: v0_7_0::Prompt) -> v0_8_0::Prompt {
        v0_8_0::Prompt {
            text: old.text,
            cwd: old.cwd,
            attachment: attachment_0_7_0(old.attachment),
            excerpts: Vec::new(),
        }
    }

    fn session_started_0_3_0(old: v0_3_0::SessionStarted) -> v0_4_0::SessionStarted {
        v0_4_0::SessionStarted {
            provider: old.provider,
            session_id: old.session_id,
            cwd: old.cwd,
            agent_version: old.agent_version,
            adapter_version: old.adapter_version,
            mode: old.mode,
            modes: old.modes,
            steering: old.steering,
            options: Vec::new(),
        }
    }

    fn provider_wanted_0_4_0(old: v0_4_0::ProviderWanted) -> ProviderWanted {
        ProviderWanted { strm: old.stream }
    }

    fn turn_started_0_2_0(old: v0_2_0::TurnStarted) -> v0_3_0::TurnStarted {
        v0_3_0::TurnStarted {
            turn: old.turn,
            prompt: old.prompt,
            cwd: old.cwd,
            context_note: old.context_note,
            attachment: None,
        }
    }

    fn turn_started_0_7_0(old: v0_7_0::TurnStarted) -> v0_8_0::TurnStarted {
        v0_8_0::TurnStarted {
            turn: old.turn,
            prompt: old.prompt,
            cwd: old.cwd,
            context_note: old.context_note,
            attachment: attachment_0_7_0(old.attachment),
            excerpts: Vec::new(),
        }
    }

    fn excerpt_attached_0_9_0(old: v0_9_0::ExcerptAttached) -> v0_10_0::ExcerptAttached {
        let excerpt = old.excerpt;
        v0_10_0::ExcerptAttached {
            attached: v0_10_0::AttachedExcerpt {
                key: old.key,
                excerpt: v0_10_0::Excerpt {
                    path: excerpt.path,
                    first_line: excerpt.first_line,
                    last_line: excerpt.last_line,
                    text: content_0_9_0(excerpt.text),
                },
            },
        }
    }

    fn permission_asked_0_9_0(old: v0_9_0::PermissionAsked) -> PermissionAsked {
        PermissionAsked {
            turn: old.turn,
            ask: Ask {
                ask: old.ask,
                tool: old.tool,
                title: old.title,
                options: old
                    .options
                    .into_iter()
                    .map(|option| AskOption {
                        id: option.id,
                        name: option.name,
                        kind: option.kind,
                    })
                    .collect(),
            },
        }
    }

    fn provider_changed_0_9_0(old: v0_9_0::ProviderChanged) -> ProviderChanged {
        ProviderChanged {
            status: ProviderStatus {
                provider: old.provider,
                name: old.name,
                state: match old.state {
                    v0_9_0::ProviderState::Preparing => ProviderState::Preparing,
                    v0_9_0::ProviderState::Ready => ProviderState::Ready,
                    v0_9_0::ProviderState::Unavailable => ProviderState::Unavailable,
                },
                detail: old.detail,
            },
        }
    }

    fn provider_ready_0_9_0(old: v0_9_0::ProviderReady) -> v0_10_0::ProviderReady {
        v0_10_0::ProviderReady {
            provider: v0_10_0::Provider {
                provider: old.provider,
                name: old.name,
                program: old.program,
                args: old.args,
                env: old
                    .env
                    .into_iter()
                    .map(|variable| v0_10_0::Variable {
                        name: variable.name,
                        value: variable.value,
                    })
                    .collect(),
                agent_version: old.agent_version,
                adapter_version: old.adapter_version,
                adapter: old.adapter.map(|adapter| v0_10_0::Adapter {
                    npm: adapter.npm,
                    version: adapter.version,
                    entry: adapter.entry,
                }),
                meta: old.meta.map(|meta| v0_10_0::SessionMeta {
                    allowed_tools: meta.allowed_tools,
                    tool_response: meta.tool_response,
                }),
                sign_in: old.sign_in,
                start_mode: old.start_mode,
                fallback: old.fallback,
            },
        }
    }

    fn usage_changed_0_9_0(old: v0_9_0::UsageChanged) -> UsageChanged {
        UsageChanged {
            usage: Usage {
                used: old.used,
                size: old.size,
                cost: old.cost.map(|cost| Cost {
                    amount: cost.amount,
                    currency: cost.currency,
                }),
            },
        }
    }

    fn excerpt_attached_0_11_0(old: v0_11_0::ExcerptAttached) -> ExcerptAttached {
        ExcerptAttached {
            attached: AttachedExcerpt {
                key: old.attached.key,
                excerpt: excerpt_0_11_0(old.attached.excerpt),
            },
        }
    }

    fn prompt_0_11_0(old: v0_11_0::Prompt) -> Prompt {
        Prompt {
            text: old.text,
            cwd: old.cwd,
            attachment: attachment_0_11_0(old.attachment),
            excerpts: old.excerpts.into_iter().map(excerpt_0_11_0).collect(),
        }
    }

    fn turn_started_0_11_0(old: v0_11_0::TurnStarted) -> TurnStarted {
        TurnStarted {
            turn: old.turn,
            prompt: old.prompt,
            cwd: old.cwd,
            context_note: old.context_note,
            attachment: attachment_0_11_0(old.attachment),
            excerpts: old.excerpts.into_iter().map(excerpt_0_11_0).collect(),
        }
    }

    fn provider_ready_0_13_0(old: v0_13_0::ProviderReady) -> ProviderReady {
        let old = old.provider;
        ProviderReady {
            provider: Provider {
                provider: old.provider,
                name: old.name,
                program: old.program,
                args: old.args,
                env: old
                    .env
                    .into_iter()
                    .map(|variable| Variable {
                        name: variable.name,
                        value: variable.value,
                    })
                    .collect(),
                agent_version: old.agent_version,
                adapter_version: old.adapter_version,
                adapter: old.adapter.map(|adapter| Adapter {
                    npm: adapter.npm,
                    version: adapter.version,
                    entry: adapter.entry,
                }),
                meta: old.meta.map(|meta| SessionMeta {
                    allowed_tools: meta.allowed_tools,
                    tool_response: meta.tool_response,
                }),
                sign_in: old.sign_in,
                start_mode: old.start_mode,
                fallback: old.fallback,
                folder: None,
                place: None,
            },
        }
    }

    fn session_failed_0_13_0(old: v0_13_0::SessionFailed) -> SessionFailed {
        SessionFailed {
            provider: old.provider,
            fallback: old.fallback,
            reason: old.reason,
            name: None,
        }
    }

    fn session_started_0_13_0(old: v0_13_0::SessionStarted) -> SessionStarted {
        SessionStarted {
            provider: old.provider,
            session_id: old.session_id,
            cwd: old.cwd,
            agent_version: old.agent_version,
            adapter_version: old.adapter_version,
            mode: old.mode,
            modes: old.modes,
            steering: old.steering,
            options: old.options.into_iter().map(config_option_0_13_0).collect(),
            place: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    fn folded() -> Folded<Agent> {
        mozaic_fold::folded!(Agent, crate::mozaic_agent).on("terminal:1")
    }

    trait Turns {
        fn last_turn(&self) -> Value;
        fn start_turn(&mut self, turn: u32);
        fn call_tool(&mut self, turn: u32, id: &str);
    }

    impl Turns for Folded<Agent> {
        fn last_turn(&self) -> Value {
            self.ask("last-turns", json!({"count": 1}))[0].clone()
        }

        fn start_turn(&mut self, turn: u32) {
            self.fold(
                "turn-started",
                json!({"turn": turn, "prompt": "fix it", "cwd": "/repo", "contextNote": null,
                       "excerpts": []}),
            );
        }

        fn call_tool(&mut self, turn: u32, id: &str) {
            self.fold(
                "tool-called",
                json!({"turn": turn, "tool": {
                    "id": id, "title": "Read", "kind": "read", "status": "pending",
                    "locations": ["/repo/a.rs"], "input": null, "explanation": "Read a.rs",
                    "changes": [],
                }}),
            );
        }
    }

    fn start_subagent(folded: &mut Folded<Agent>, turn: u32, id: &str) {
        folded.fold(
            "subagent-started",
            json!({"turn": turn, "sessionId": id, "strm": format!("subagent:{id}"),
                   "title": format!("Look into {id}"), "role": "general-purpose", "cwd": null}),
        );
    }

    fn subagent_states(folded: &Folded<Agent>) -> Vec<(Value, Value)> {
        folded.last_turn()["subagents"]
            .as_array()
            .unwrap()
            .iter()
            .map(|subagent| (subagent["state"].clone(), subagent["reason"].clone()))
            .collect()
    }

    #[test]
    fn a_subagent_is_a_row_in_its_turn_that_follows_its_work() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.fold("text-added", json!({"turn": 1, "text": "Splitting it up."}));
        start_subagent(&mut folded, 1, "a1");
        folded.fold(
            "subagent-progressed",
            json!({"sessionId": "a1", "lastTool": "Read notes.txt", "tools": 3}),
        );
        let turn = folded.last_turn();
        assert_eq!(
            turn["parts"],
            json!([
                {"_tag": "text", "value": "Splitting it up."},
                {"_tag": "subagent", "value": "a1"},
            ])
        );
        let subagent = &turn["subagents"][0];
        assert_eq!(
            (
                &subagent["strm"],
                &subagent["state"],
                &subagent["lastTool"],
                &subagent["tools"],
                &subagent["endedAt"]
            ),
            (
                &json!("subagent:a1"),
                &json!("running"),
                &json!("Read notes.txt"),
                &json!(3),
                &Value::Null
            )
        );
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "waiting", "reason": null}),
        );
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "done", "reason": null}),
        );
        let subagent = folded.last_turn()["subagents"][0].clone();
        assert_eq!(subagent["state"], "done");
        assert!(subagent["endedAt"].is_string(), "{subagent}");
        assert_eq!(
            folded.ask("subagents", json!({}))[0]["sessionId"],
            json!("a1")
        );
        let row = &folded.ask("items", json!({"count": 1}))[0]["body"][1];
        assert_eq!(
            (
                &row["_tag"],
                &row["one"],
                &row["items"][0]["chip"],
                &row["items"][0]["title"]
            ),
            (
                &json!("steps"),
                &json!("subagent"),
                &json!("✓"),
                &json!("Look into a1")
            )
        );
    }

    #[test]
    fn a_turn_stopped_stops_the_subagents_still_working_saying_why() {
        let mut folded = folded();
        folded.start_turn(1);
        for id in ["a1", "a2"] {
            start_subagent(&mut folded, 1, id);
        }
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a2", "state": "done", "reason": null}),
        );
        let cut = "its agent session stopped before the turn finished";
        folded.fold("turn-interrupted", json!({"turn": 1, "reason": cut}));
        assert_eq!(
            subagent_states(&folded),
            [(json!("stopped"), json!(cut)), (json!("done"), Value::Null)]
        );
        assert_eq!(chip(&folded), None);
    }

    fn finish_turn(folded: &mut Folded<Agent>, turn: u32) {
        folded.fold(
            "turn-finished",
            json!({"turn": turn, "stopReason": "end_turn", "durationMs": "900"}),
        );
    }

    fn chip_text(folded: &Folded<Agent>) -> Option<Value> {
        chip(folded).map(|block| block["text"].clone())
    }

    #[test]
    fn a_background_subagent_outlives_its_finished_turn_and_reports_done_later() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        start_subagent(&mut folded, 1, "a1");
        finish_turn(&mut folded, 1);
        folded.start_turn(2);
        finish_turn(&mut folded, 2);
        folded.start_turn(3);
        let first = folded.ask("last-turns", json!({"count": 3}));
        assert_eq!(first[0]["subagents"][0]["state"], "running");
        folded.fold(
            "subagent-progressed",
            json!({"sessionId": "a1", "lastTool": "Read notes.txt", "tools": 4}),
        );
        let turns = folded.ask("last-turns", json!({"count": 3}));
        assert_eq!(turns[0]["subagents"][0]["lastTool"], "Read notes.txt");
        assert_eq!(turns[0]["subagents"][0]["tools"], 4);
        assert_eq!(
            running(&folded)
                .iter()
                .map(|entry| (entry.0.clone(), entry.1.clone()))
                .collect::<Vec<_>>(),
            [(json!("Look into a1"), json!("working"))]
        );
        assert_eq!(chip_text(&folded), Some(json!("1 running")));
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "done", "reason": null}),
        );
        let turns = folded.ask("last-turns", json!({"count": 3}));
        assert_eq!(turns[0]["subagents"][0]["state"], "done");
        assert_eq!(turns[0]["subagents"][0]["reason"], Value::Null);
        assert_eq!(running(&folded), []);
        assert_eq!(chip(&folded), None);
    }

    #[test]
    fn the_running_chip_lists_a_working_subagent_of_an_earlier_turn_until_it_is_done() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        for id in ["a1", "a2"] {
            start_subagent(&mut folded, 1, id);
        }
        finish_turn(&mut folded, 1);
        folded.start_turn(2);
        finish_turn(&mut folded, 2);
        folded.start_turn(3);
        assert_eq!(chip_text(&folded), Some(json!("2 running")));
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "failed", "reason": "it failed"}),
        );
        assert_eq!(
            running(&folded)
                .iter()
                .map(|entry| entry.0.clone())
                .collect::<Vec<_>>(),
            [json!("Look into a2")]
        );
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a2", "state": "done", "reason": null}),
        );
        assert_eq!(chip(&folded), None);
        assert_eq!(folded.ask("running", json!({})), json!([]));
    }

    #[test]
    fn a_new_session_stops_subagents_held_past_their_turns() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        start_subagent(&mut folded, 1, "a1");
        finish_turn(&mut folded, 1);
        folded.start_turn(2);
        finish_turn(&mut folded, 2);
        session_started(&mut folded);
        let turns = folded.ask("last-turns", json!({"count": 2}));
        assert_eq!(
            (
                &turns[0]["subagents"][0]["state"],
                &turns[0]["subagents"][0]["reason"]
            ),
            (
                &json!("stopped"),
                &json!("its agent session started again before it finished")
            )
        );
        assert_eq!(chip(&folded), None);
    }

    #[test]
    fn a_subagent_started_again_moves_to_the_turn_it_started_in_and_one_never_started_changes_nothing()
     {
        let mut folded = folded();
        folded.start_turn(1);
        start_subagent(&mut folded, 1, "a1");
        start_subagent(&mut folded, 1, "a1");
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "done", "reason": null}),
        );
        folded.start_turn(2);
        start_subagent(&mut folded, 2, "a1");
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "gone", "state": "failed", "reason": "it failed"}),
        );
        assert_eq!(subagent_states(&folded), [(json!("running"), Value::Null)]);
        let turns = folded.ask("last-turns", json!({"count": 2}));
        assert_eq!(turns[0]["subagents"].as_array().map(Vec::len), Some(1));
        assert_eq!(turns[0]["subagents"][0]["state"], "done");
    }

    #[test]
    fn a_stopped_session_stays_open_to_resume_until_it_starts_again_or_ends() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.fold("session-stopped", json!({"reason": "you stopped it"}));
        assert_eq!(
            folded.ask("current-session", json!({}))["ended"],
            Value::Null
        );
        assert_eq!(folded.ask("stopped-session", json!({})), "you stopped it");
        let line = folded.ask("claude-state", json!({}));
        assert_eq!(
            (&line["state"], &line["label"]),
            (&json!("idle"), &json!("Stopped, resumes when you type"))
        );
        assert_eq!(folded.ask("would-cut-off", json!({})), Value::Null);
        session_started(&mut folded);
        assert_eq!(folded.ask("stopped-session", json!({})), Value::Null);
        assert_eq!(folded.ask("claude-state", json!({}))["label"], "Idle");
        folded.fold("session-stopped", json!({"reason": "you stopped it"}));
        folded.fold("session-ended", json!({"reason": "you ended it"}));
        folded.fold("session-stopped", json!({"reason": "late"}));
        assert_eq!(
            folded.ask("current-session", json!({}))["ended"],
            "you ended it"
        );
        assert_eq!(folded.ask("stopped-session", json!({})), Value::Null);
    }

    fn session_started(folded: &mut Folded<Agent>) {
        folded.fold(
            "session-started",
            json!({"provider": "claude", "sessionId": "s2", "cwd": "/repo",
                   "agentVersion": "2.1.308", "adapterVersion": "0.94.0",
                   "mode": "default", "modes": ["default"], "steering": true,
                   "options": []}),
        );
    }

    #[test]
    fn a_turn_agent_opened_holds_its_subagents_past_a_prompts_turn_and_reads_on_its_own() {
        let mut folded = folded();
        folded.fold("turn-opened", json!({"turn": 1, "cwd": "/repo"}));
        start_subagent(&mut folded, 1, "a1");
        folded.fold(
            "subagent-progressed",
            json!({"sessionId": "a1", "lastTool": "Read notes.txt", "tools": 1}),
        );
        let entry = &folded.ask("items", json!({"count": 1}))[0];
        assert_eq!(
            (
                &entry["title"],
                &entry["sign"],
                &entry["menu"],
                &entry["chip"]
            ),
            (
                &json!("On its own"),
                &Value::Null,
                &json!([]),
                &json!("working")
            )
        );
        assert_eq!(entry["body"][0]["items"][0]["title"], "Look into a1");
        folded.start_turn(2);
        start_subagent(&mut folded, 2, "b1");
        folded.fold(
            "turn-finished",
            json!({"turn": 2, "stopReason": "end_turn", "durationMs": "900"}),
        );
        let held: Vec<(Value, Value)> = folded
            .ask("subagents", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .map(|subagent| (subagent["sessionId"].clone(), subagent["state"].clone()))
            .collect();
        assert_eq!(
            held,
            [
                (json!("a1"), json!("running")),
                (json!("b1"), json!("running"))
            ]
        );
        assert_eq!(folded.ask("busy", json!({})), json!(true));
        assert_eq!(folded.ask("prompts", json!({})), json!(["fix it"]));
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "done", "reason": null}),
        );
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "4000"}),
        );
        assert_eq!(folded.ask("busy", json!({})), json!(true));
        assert_eq!(folded.ask("subagents", json!({}))[0]["sessionId"], "b1");
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "b1", "state": "done", "reason": null}),
        );
        assert_eq!(folded.ask("busy", json!({})), json!(false));
    }

    fn run_command(folded: &mut Folded<Agent>, turn: u32, block: u64, command: &str) {
        folded.fold(
            "command-started",
            json!({"turn": turn, "terminal": "terminal:b", "block": block.to_string(),
                   "command": command}),
        );
    }

    fn finish_command(folded: &mut Folded<Agent>, block: u64, exit_code: Option<i32>) {
        folded.fold(
            "command-finished",
            json!({"block": block.to_string(), "exitCode": exit_code, "durationMs": "227000"}),
        );
    }

    fn running(folded: &Folded<Agent>) -> Vec<(Value, Value, Value, Value)> {
        let blocks = folded.ask("running", json!({}));
        blocks[0]["entries"]
            .as_array()
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| {
                        (
                            entry["row"]["label"].clone(),
                            entry["mark"].clone(),
                            entry["group"].clone(),
                            entry["actions"][0]["strm"].clone(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn chip(folded: &Folded<Agent>) -> Option<Value> {
        folded
            .ask("session-bar", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["key"] == "running")
            .map(|item| item["block"].clone())
    }

    #[test]
    fn the_running_list_holds_the_turns_subagents_and_commands_until_it_ends() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        assert_eq!(chip(&folded), None);
        assert_eq!(folded.ask("running", json!({})), json!([]));
        for id in ["a1", "a2", "a3"] {
            start_subagent(&mut folded, 1, id);
        }
        run_command(&mut folded, 1, 40, "scripts/build-wasm");
        run_command(&mut folded, 1, 41, "cargo test");
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a2", "state": "done", "reason": null}),
        );
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a3", "state": "stopped", "reason": null}),
        );
        finish_command(&mut folded, 40, Some(0));
        let a1 = json!("subagent:a1");
        let b = json!("terminal:b");
        assert_eq!(
            running(&folded),
            [
                (
                    json!("Look into a1"),
                    json!("working"),
                    json!("Subagents"),
                    a1.clone()
                ),
                (
                    json!("Look into a2"),
                    json!("done"),
                    json!("Subagents"),
                    Value::Null
                ),
                (
                    json!("Look into a3"),
                    json!("cancelled"),
                    json!("Subagents"),
                    Value::Null
                ),
                (
                    json!("scripts/build-wasm"),
                    json!("done"),
                    json!("Commands"),
                    Value::Null
                ),
                (
                    json!("cargo test"),
                    json!("working"),
                    json!("Commands"),
                    b.clone()
                ),
            ]
        );
        let blocks = folded.ask("running", json!({}));
        let stop = &blocks[0]["entries"][0]["actions"][0];
        assert_eq!(
            (&stop["label"], &stop["request"], &stop["confirm"]),
            (&json!("Stop"), &json!("mozaic:agent/cancel"), &Value::Null)
        );
        let ctrl_c = &blocks[0]["entries"][4]["actions"][0];
        assert_eq!(
            (&ctrl_c["request"], &ctrl_c["payload"], &ctrl_c["confirm"]),
            (
                &json!("mozaic:terminal/send-input"),
                &json!(json!({"text": "\u{3}", "paste": false}).to_string()),
                &json!("Stop `cargo test`? This presses ⌃C in its terminal.")
            )
        );
        assert_eq!(
            blocks[0]["entries"][3]["row"]["detail"],
            "exit 0 after 3m 47s"
        );
        assert_eq!(blocks[0]["entries"][1]["badges"][0]["text"], "done");
        assert_eq!(
            blocks[1]["value"],
            "Done and failed items stay until this turn ends."
        );
        assert_eq!(
            chip(&folded),
            Some(json!({
                "_tag": "popover",
                "text": "2 running",
                "marks": ["working", "done", "cancelled", "done", "working"],
                "label": "Running in repo",
                "detail": "2 running · 2 done · 1 stopped",
                "query": "running",
            }))
        );
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "9000"}),
        );
        assert_eq!(
            running(&folded),
            [
                (
                    json!("Look into a1"),
                    json!("working"),
                    json!("Subagents"),
                    a1
                ),
                (json!("cargo test"), json!("working"), json!("Commands"), b)
            ],
            "a command and a background subagent still running from an earlier turn stay until they finish"
        );
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "done", "reason": null}),
        );
        folded.start_turn(2);
        finish_command(&mut folded, 41, Some(101));
        assert_eq!(chip(&folded), None);
        folded.fold("turn-opened", json!({"turn": 3, "cwd": "/repo"}));
        start_subagent(&mut folded, 3, "c1");
        assert_eq!(
            chip(&folded).map(|chip| chip["text"].clone()),
            Some(json!("1 running"))
        );
    }

    #[test]
    fn a_command_stopped_with_ctrl_c_is_marked_stopped_by_you_and_one_that_failed_failed() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        run_command(&mut folded, 1, 40, "make");
        run_command(&mut folded, 1, 41, "make test");
        finish_command(&mut folded, 40, Some(130));
        finish_command(&mut folded, 41, Some(2));
        let marks: Vec<Value> = running(&folded)
            .into_iter()
            .map(|(_, mark, _, _)| mark)
            .collect();
        assert_eq!(marks, [json!("cancelled"), json!("failed")]);
        assert_eq!(
            folded.ask("commands-running", json!({})),
            json!([]),
            "nothing left to watch"
        );
        run_command(&mut folded, 1, 42, "make lint");
        assert_eq!(
            folded.ask("commands-running", json!({}))[0]["block"],
            json!("42")
        );
    }

    #[test]
    fn a_new_session_ends_the_turns_still_open_saying_why() {
        let mut folded = folded();
        folded.fold("turn-opened", json!({"turn": 1, "cwd": "/repo"}));
        start_subagent(&mut folded, 1, "a1");
        folded.start_turn(2);
        session_started(&mut folded);
        let turns = folded.ask("last-turns", json!({"count": 2}));
        let ended: Vec<(&Value, &Value)> = turns
            .as_array()
            .unwrap()
            .iter()
            .map(|turn| (&turn["status"], &turn["stopReason"]))
            .collect();
        let restarted = json!("its agent session started again before it finished");
        assert_eq!(
            ended,
            [
                (&json!("interrupted"), &restarted),
                (&json!("interrupted"), &restarted)
            ]
        );
        assert_eq!(turns[0]["subagents"][0]["reason"], restarted);
        assert_eq!(folded.ask("busy", json!({})), json!(false));
    }

    #[test]
    fn a_subagents_stream_logs_its_turns_as_a_terminals_and_lists_its_tool_calls() {
        let mut folded = mozaic_fold::folded!(Agent, crate::mozaic_agent).on("subagent:a1");
        folded.fold(
            "subagent-began",
            json!({"parent": "terminal:1", "sessionId": "a1", "title": "Read the notes",
                   "role": "general-purpose"}),
        );
        assert_eq!(folded.ask("tool-lines", json!({"count": 5})), json!([]));
        folded.start_turn(1);
        for id in ["t1", "t2", "t3"] {
            folded.call_tool(1, id);
        }
        folded.fold(
            "tool-updated",
            json!({"turn": 1, "id": "t1", "title": null, "status": "completed",
                   "input": null, "output": null, "explanation": null}),
        );
        folded.fold(
            "text-added",
            json!({"turn": 1, "text": "first line of notes"}),
        );
        assert_eq!(
            folded.ask("tool-lines", json!({"count": 2})),
            json!(["· Read", "· Read"])
        );
        assert_eq!(
            folded.ask("tool-lines", json!({"count": 5}))[0],
            json!("✓ Read")
        );
        assert_eq!(
            folded.ask("latest-said", json!({}))["texts"],
            json!(["first line of notes"])
        );
    }

    #[test]
    fn a_turns_runs_are_kept_as_its_tool_calls_arrive_and_one_opens_to_its_calls() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.call_tool(1, "a");
        folded.call_tool(1, "b");
        folded.fold("text-added", json!({"turn": 1, "text": "Next."}));
        folded.call_tool(1, "c");
        let update = |folded: &mut Folded<Agent>, id: &str, status: &str| {
            folded.fold(
                "tool-updated",
                json!({"turn": 1, "id": id, "title": null, "status": status,
                       "input": null, "output": null, "explanation": null}),
            );
        };
        update(&mut folded, "a", "completed");
        let body =
            |folded: &Folded<Agent>| folded.ask("items", json!({"count": 1}))[0]["body"].clone();
        let running = body(&folded);
        assert_eq!(running[0]["folded"]["summary"], "Read 1 file");
        let shown: Vec<&Value> = running[0]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|step| &step["id"])
            .collect();
        assert_eq!(shown, [&json!("b")]);
        update(&mut folded, "b", "failed");
        let seq = folded.last_turn()["seq"].clone();
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "900"}),
        );
        let finished = body(&folded);
        assert_eq!(finished[0]["folded"]["summary"], "Read 1 file · 1 failed");
        assert_eq!(finished[0]["items"], json!([]));
        assert_eq!(finished[1]["text"], "Next.");
        assert_eq!(finished[2]["items"][0]["id"], "c");
        let opened = |run: u32| {
            folded
                .ask("run-steps", json!({"seq": seq, "run": run}))
                .as_array()
                .unwrap()
                .iter()
                .map(|step| (step["id"].clone(), step["chip"].clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            opened(0),
            [(json!("a"), json!("✓")), (json!("b"), json!("failed"))]
        );
        assert_eq!(opened(1), [(json!("c"), json!("stopped"))]);
        assert!(opened(2).is_empty());
        assert_eq!(
            folded.ask("run-steps", json!({"seq": "999", "run": 0})),
            json!([])
        );
    }

    fn open_panel(folded: &mut Folded<Agent>, panel: &str) {
        folded.fold("panel-opened", json!({"panel": panel}));
    }

    fn notices(folded: &Folded<Agent>) -> Vec<Value> {
        folded.ask("items", json!({"count": 1}))[0]["body"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|block| block.get("panels").is_some())
            .cloned()
            .collect()
    }

    fn bar_notices(folded: &Folded<Agent>) -> Vec<Value> {
        folded
            .ask("session-bar", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .filter(|item| item["key"] == "opened")
            .cloned()
            .collect()
    }

    #[test]
    fn a_panel_opened_marks_the_call_that_opened_it_and_says_so_in_the_turn_until_seen() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.call_tool(1, "show");
        open_panel(&mut folded, "panel:a");
        let body = folded.ask("items", json!({"count": 1}))[0]["body"].clone();
        assert_eq!(body[0]["items"][0]["opened"], json!(["panel:a"]));
        let notice = notices(&folded);
        assert_eq!(notice.len(), 1);
        assert_eq!(notice[0]["panels"], json!(["panel:a"]));
        assert_eq!(notice[0]["floating"], json!(false));
        assert_eq!(notice[0]["style"], json!("opened-notice"));
        assert_eq!(notice[0]["seen"]["request"], json!("clear-opened"));
        assert_eq!(bar_notices(&folded).len(), 1);
        folded.fold("opened-seen", json!({"panels": ["panel:a"]}));
        assert!(notices(&folded).is_empty());
        assert!(bar_notices(&folded).is_empty());
        let body = folded.ask("items", json!({"count": 1}))[0]["body"].clone();
        assert_eq!(body[0]["items"][0]["opened"], json!(["panel:a"]));
    }

    #[test]
    fn several_panels_opened_make_one_notice_and_your_next_prompt_clears_it() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.call_tool(1, "one");
        open_panel(&mut folded, "panel:a");
        folded.call_tool(1, "two");
        open_panel(&mut folded, "panel:b");
        let notice = notices(&folded);
        assert_eq!(notice.len(), 1);
        assert_eq!(notice[0]["panels"], json!(["panel:a", "panel:b"]));
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "900"}),
        );
        assert_eq!(notices(&folded).len(), 1);
        folded.start_turn(2);
        assert!(bar_notices(&folded).is_empty());
        let earlier = folded.ask("items", json!({"count": 2}))[0]["body"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|block| block.get("panels").is_some())
            .count();
        assert_eq!(earlier, 0);
    }

    #[test]
    fn a_tool_update_finds_its_tool_by_id_in_the_latest_turn_and_in_earlier_ones() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.call_tool(1, "early");
        folded.start_turn(2);
        for call in 0..2_000 {
            folded.call_tool(2, &format!("t{call}"));
        }
        let finish = |folded: &mut Folded<Agent>, turn: u32, id: &str| {
            folded.fold(
                "tool-updated",
                json!({"turn": turn, "id": id, "title": null, "status": "completed",
                       "input": null, "output": null, "explanation": null}),
            );
        };
        finish(&mut folded, 2, "t1999");
        finish(&mut folded, 2, "t0");
        finish(&mut folded, 1, "early");
        let turns = folded.ask("last-turns", json!({"count": 2}));
        assert_eq!(turns[0]["tools"][0]["status"], "completed");
        let tools = turns[1]["tools"].as_array().unwrap();
        assert_eq!(
            (
                &tools[0]["status"],
                &tools[1]["status"],
                &tools[1999]["status"]
            ),
            (&json!("completed"), &json!("pending"), &json!("completed"))
        );
    }

    #[test]
    fn attachments_wait_for_the_next_prompt_once_each() {
        let mut folded = folded();
        let attach = |folded: &mut Folded<Agent>, key: &str, path: &str| {
            folded
                .fold(
                    "excerpt-attached",
                    json!({"attached": {"key": key, "excerpt": {"path": path, "firstLine": 3, "lastLine": 9, "text": null}}}),
                );
        };
        attach(&mut folded, "a", "/repo/src/app.rs");
        attach(&mut folded, "a", "/repo/src/app.rs");
        attach(&mut folded, "b", "");
        assert_eq!(
            folded.ask("attached", json!({})),
            json!([
                {"key": "a", "label": "lines 3–9 of app.rs", "image": null},
                {"key": "b", "label": "selected text", "image": null},
            ])
        );
        folded.fold("excerpt-detached", json!({"key": "b"}));
        attach(&mut folded, "c", "/repo/README.md");
        folded.fold("attachments-sent", json!({"keys": ["a"]}));
        let left = folded.ask("attached-excerpts", json!({}));
        assert_eq!(left.as_array().map(Vec::len), Some(1));
        assert_eq!(left[0]["key"], "c");
    }

    fn picture_json(name: &str, hash: &str) -> Value {
        json!({"name": name, "mime": "image/png", "image": {"hash": hash, "bytes": "9"}})
    }

    fn attach_picture(folded: &mut Folded<Agent>, name: &str, hash: &str) {
        folded.fold(
            "picture-attached",
            json!({"attached": {"key": format!("picture:{hash}"), "picture": picture_json(name, hash)}}),
        );
    }

    #[test]
    fn a_picture_sits_in_the_field_as_a_chip_with_its_thumbnail_after_the_excerpts() {
        let mut folded = folded();
        attach_picture(&mut folded, "Screenshot of Extensions", "h1");
        folded.fold(
            "excerpt-attached",
            json!({"attached": {"key": "a", "excerpt": {"path": "/repo/src/app.rs", "firstLine": 3, "lastLine": 9, "text": null}}}),
        );
        assert_eq!(
            folded.ask("attached", json!({})),
            json!([
                {"key": "a", "label": "lines 3–9 of app.rs", "image": null},
                {"key": "picture:h1", "label": "Screenshot of Extensions", "image": "h1"},
            ])
        );
    }

    #[test]
    fn a_picture_attached_twice_is_one_chip() {
        let mut folded = folded();
        attach_picture(&mut folded, "Pasted picture", "h1");
        attach_picture(&mut folded, "Pasted picture", "h1");
        attach_picture(&mut folded, "bug.png", "h2");
        let held = folded.ask("attached-pictures", json!({}));
        assert_eq!(held.as_array().map(Vec::len), Some(2));
        assert_eq!(held[1]["picture"]["name"], "bug.png");
    }

    #[test]
    fn removing_a_picture_takes_it_out_of_the_field() {
        let mut folded = folded();
        attach_picture(&mut folded, "Pasted picture", "h1");
        attach_picture(&mut folded, "bug.png", "h2");
        folded.fold("excerpt-detached", json!({"key": "picture:h1"}));
        let held = folded.ask("attached-pictures", json!({}));
        assert_eq!(held.as_array().map(Vec::len), Some(1));
        assert_eq!(held[0]["key"], "picture:h2");
    }

    #[test]
    fn pictures_go_with_the_prompt_once() {
        let mut folded = folded();
        attach_picture(&mut folded, "Pasted picture", "h1");
        attach_picture(&mut folded, "bug.png", "h2");
        folded.fold("attachments-sent", json!({"keys": ["picture:h1"]}));
        let held = folded.ask("attached-pictures", json!({}));
        assert_eq!(held.as_array().map(Vec::len), Some(1));
        assert_eq!(held[0]["key"], "picture:h2");
    }

    #[test]
    fn a_turn_keeps_the_pictures_it_was_shown_and_draws_them_before_the_answer() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.fold(
            "pictures-sent",
            json!({"turn": 1, "pictures": [picture_json("Screenshot of Extensions", "h1")]}),
        );
        folded.fold("text-added", json!({"turn": 1, "text": "The test failed."}));
        let turns = folded.ask("last-turns", json!({"count": 1}));
        assert_eq!(turns[0]["pictures"][0]["name"], "Screenshot of Extensions");
        let entry = &folded.ask("items", json!({"count": 1}))[0];
        assert_eq!(
            entry["about"],
            json!(["showed the agent: a screenshot of Extensions"])
        );
        assert_eq!(entry["body"][0]["_tag"], "image");
        assert_eq!(entry["body"][0]["content"], "h1");
        assert_eq!(entry["body"][0]["format"], "png");
        assert_eq!(entry["body"][0]["width"], 220);
        assert_eq!(entry["body"][1]["_tag"], "prose");
    }

    #[test]
    fn excerpts_and_pictures_are_named_together_under_a_turn() {
        let mut folded = folded();
        folded.fold(
            "turn-started",
            json!({"turn": 1, "prompt": "why?", "cwd": "/repo", "contextNote": null,
                   "attachment": null,
                   "excerpts": [{"path": "/repo/src/app.rs", "firstLine": 3, "lastLine": 9, "text": null, "source": null}]}),
        );
        folded.fold(
            "pictures-sent",
            json!({"turn": 1, "pictures": [picture_json("Pasted picture", "h1"), picture_json("bug.png", "h2")]}),
        );
        let entry = &folded.ask("items", json!({"count": 1}))[0];
        assert_eq!(
            entry["about"],
            json!(["showed the agent: lines 3–9 of app.rs, a pasted picture, bug.png"])
        );
    }

    #[test]
    fn turns_answer_the_terminals_stream_as_entries_oldest_first() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "900"}),
        );
        folded.start_turn(2);
        let items = folded.ask("items", json!({"count": 5}));
        let titles: Vec<(&str, &str, &str)> = items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| {
                (
                    item["_tag"].as_str().unwrap(),
                    item["chip"].as_str().unwrap(),
                    item["opens"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            titles,
            [("entry", "✓", "asLeft"), ("entry", "working", "atFirst")]
        );
        assert_eq!(items[0]["title"], "fix it");
        assert_eq!(items[0]["body"][0]["_tag"], "steps");
        assert_eq!(
            folded
                .ask("items", json!({"count": 1}))
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn a_prompt_queued_behind_a_turn_waits_at_its_end_until_it_starts_the_next() {
        let mut folded = folded();
        let waiting = |folded: &Folded<Agent>| -> Vec<Value> {
            folded
                .ask("items", json!({"count": 5}))
                .as_array()
                .unwrap()
                .iter()
                .map(|item| {
                    item["body"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .filter(|block| block["_tag"] == "text")
                        .map(|block| block["value"].clone())
                        .collect()
                })
                .collect()
        };
        folded.start_turn(1);
        folded.fold("prompt-queued", json!({"text": "check the README too"}));
        folded.fold("prompt-queued", json!({"text": "and the changelog"}));
        assert_eq!(
            waiting(&folded),
            [json!([
                "@ check the README too · queued until this turn ends",
                "@ and the changelog · queued until this turn ends",
            ])]
        );
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "900"}),
        );
        folded.start_turn(2);
        assert_eq!(
            waiting(&folded),
            [
                json!([]),
                json!(["@ and the changelog · queued until this turn ends"])
            ]
        );
        folded.fold(
            "session-ended",
            json!({"reason": "the terminal was cleared"}),
        );
        assert_eq!(waiting(&folded), [json!([]), json!([])]);
    }

    #[test]
    fn the_latest_provider_is_the_current_one() {
        let mut folded = folded();
        assert_eq!(folded.ask("current-provider", json!({})), Value::Null);
        for (adapter, fallback) in [("0.94.0", false), ("0.94.0", true)] {
            folded.fold(
                "provider-ready",
                json!({"provider": {
                    "provider": "claude", "name": "Claude", "program": "node",
                    "args": ["index.js"],
                    "env": [{"name": "CLAUDE_CODE_EXECUTABLE", "value": "/bin/claude"}],
                    "agentVersion": "2.1.308", "adapterVersion": adapter, "adapter": null,
                    "meta": null, "signIn": null, "startMode": "auto", "fallback": fallback,
                }}),
            );
        }
        let provider = folded.ask("current-provider", json!({}));
        assert_eq!(provider["fallback"], true);
        assert_eq!(
            provider["env"],
            json!([{"name": "CLAUDE_CODE_EXECUTABLE", "value": "/bin/claude"}])
        );
    }

    fn stream_provider(folded: &Folded<Agent>) -> Value {
        folded.ask("stream-provider", json!({}))
    }

    #[test]
    fn a_terminals_provider_is_its_choice_else_the_default_and_empty_for_automatic() {
        let mut folded = folded();
        assert_eq!(stream_provider(&folded), json!(""));
        folded.fold("default-provider", json!({"provider": "claude"}));
        assert_eq!(stream_provider(&folded), json!("claude"));
        folded.fold("provider-chosen", json!({"provider": "fixture-b"}));
        assert_eq!(stream_provider(&folded), json!("fixture-b"));
        assert_eq!(folded.ask("chosen-provider", json!({})), json!("fixture-b"));
        folded.fold("provider-chosen", json!({"provider": ""}));
        assert_eq!(stream_provider(&folded), json!("claude"));
        folded.fold("default-provider", json!({"provider": ""}));
        assert_eq!(stream_provider(&folded), json!(""));
    }

    #[test]
    fn the_automatic_pick_is_the_one_logged_last() {
        let mut folded = folded();
        assert_eq!(folded.ask("automatic-provider", json!({})), Value::Null);
        folded.fold("automatic-picked", json!({"provider": "codex"}));
        folded.fold("automatic-picked", json!({"provider": "claude"}));
        assert_eq!(folded.ask("automatic-provider", json!({})), json!("claude"));
    }

    #[test]
    fn an_open_session_answers_its_own_provider_until_it_ends() {
        let mut folded = folded();
        folded.fold("provider-chosen", json!({"provider": "fixture-b"}));
        session_started(&mut folded);
        assert_eq!(stream_provider(&folded), json!("claude"));
        folded.fold("session-ended", json!({"reason": "switched to Fixture B"}));
        assert_eq!(stream_provider(&folded), json!("fixture-b"));
    }

    fn listed(folded: &mut Folded<Agent>, picks: &[(&str, &str)], automatic: &str) {
        let providers: Vec<Value> = picks
            .iter()
            .map(|(id, name)| json!({"provider": id, "name": name, "place": null}))
            .collect();
        folded.fold(
            "providers-listed",
            json!({"providers": providers, "automatic": automatic}),
        );
    }

    fn provider_item(folded: &Folded<Agent>) -> Option<Value> {
        folded
            .ask("session-bar", json!({}))
            .as_array()?
            .iter()
            .find(|item| item["key"] == "provider")
            .map(|item| item["block"].clone())
    }

    #[test]
    fn the_bar_names_the_terminals_provider_only_when_several_are_offered() {
        let mut folded = folded();
        assert_eq!(provider_item(&folded), None);
        listed(&mut folded, &[("claude", "Claude")], "claude");
        assert_eq!(provider_item(&folded), None);
        listed(
            &mut folded,
            &[("claude", "Claude"), ("fixture-b", "Fixture B")],
            "claude",
        );
        let automatic = provider_item(&folded).unwrap();
        assert_eq!(
            (automatic["text"].clone(), automatic["more"].clone()),
            (json!("Claude"), json!("provider-picks"))
        );
        folded.fold("provider-chosen", json!({"provider": "fixture-b"}));
        assert_eq!(provider_item(&folded).unwrap()["text"], json!("Fixture B"));
    }

    #[test]
    fn the_line_and_the_notice_carry_the_providers_name_and_say_nothing_without_one() {
        let mut folded = folded();
        session_started(&mut folded);
        let state =
            |folded: &Folded<Agent>| folded.ask("claude-state", json!({}))["agentName"].clone();
        assert_eq!(state(&folded), Value::Null);
        listed(
            &mut folded,
            &[("claude", "Claude"), ("fixture-b", "Fixture B")],
            "claude",
        );
        assert_eq!(state(&folded), json!("Claude"));
        folded.fold("session-ended", json!({"reason": "switched"}));
        folded.fold("provider-chosen", json!({"provider": "fixture-b"}));
        assert_eq!(state(&folded), json!("Fixture B"));
    }

    #[test]
    fn text_between_tools_stays_in_order_and_batches_join_up() {
        let mut folded = folded();
        folded.start_turn(1);
        for text in ["Let me ", "look."] {
            folded.fold("text-added", json!({"turn": 1, "text": text}));
        }
        folded.call_tool(1, "toolu_1");
        folded.fold("steered", json!({"turn": 1, "text": "use pnpm"}));
        folded.fold("text-added", json!({"turn": 1, "text": "Done."}));
        assert_eq!(
            folded.last_turn()["parts"],
            json!([
                {"_tag": "text", "value": "Let me look."},
                {"_tag": "tool", "value": "toolu_1"},
                {"_tag": "steered", "value": "use pnpm"},
                {"_tag": "text", "value": "Done."},
            ])
        );
    }

    #[test]
    fn a_tool_update_changes_status_and_keeps_what_it_does_not_mention() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        folded
            .fold(
                "tool-updated",
                json!({"turn": 1, "id": "toolu_1", "title": null, "status": "completed",
                       "input": null, "output": {"hash": "ab", "bytes": "12"}, "explanation": null}),
            );
        let tool = &folded.last_turn()["tools"][0];
        assert_eq!(
            (
                &tool["title"],
                &tool["status"],
                &tool["output"],
                &tool["explanation"]
            ),
            (
                &json!("Read"),
                &json!("completed"),
                &json!({"hash": "ab", "bytes": "12"}),
                &json!("Read a.rs")
            )
        );
    }

    #[test]
    fn an_update_for_a_call_never_seen_is_drawn_as_a_call_of_its_own() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        folded.fold(
            "tool-updated",
            json!({"turn": 1, "id": "toolu_9", "title": null, "status": "completed", "input": null,
                   "output": {"hash": "ab", "bytes": "12"}, "explanation": "make check"}),
        );
        folded.fold(
            "tool-updated",
            json!({"turn": 1, "id": "toolu_9", "title": null, "status": null, "input": null,
                   "output": null, "explanation": null}),
        );
        let turn = folded.last_turn();
        let tools = turn["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 2);
        assert_eq!(
            (
                &tools[1]["id"],
                &tools[1]["title"],
                &tools[1]["status"],
                &tools[1]["output"]
            ),
            (
                &json!("toolu_9"),
                &json!("make check"),
                &json!("completed"),
                &json!({"hash": "ab", "bytes": "12"})
            )
        );
        assert_eq!(
            turn["parts"].as_array().unwrap().last().unwrap(),
            &json!({"_tag": "tool", "value": "toolu_9"})
        );
    }

    #[test]
    fn the_rest_of_a_stream_reads_after_an_update_for_a_call_never_seen() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.fold(
            "tool-updated",
            json!({"turn": 1, "id": "toolu_9", "title": null, "status": "completed", "input": null,
                   "output": null, "explanation": null}),
        );
        folded.call_tool(1, "toolu_2");
        folded.fold("text-added", json!({"turn": 1, "text": "Done."}));
        let turn = folded.last_turn();
        assert_eq!(turn["tools"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn an_ask_waits_until_answered_and_a_finished_turn_asks_nothing() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        for ask in ["ask-1", "ask-2"] {
            folded
                .fold(
                    "permission-asked",
                    json!({"turn": 1, "ask": {"ask": ask, "tool": "toolu_1", "title": "Run npm test",
                           "options": [{"id": "reject", "name": "Reject", "kind": "reject_once"}]}}),
                );
        }
        folded.fold(
            "permission-answered",
            json!({"turn": 1, "ask": "ask-1", "chosen": "reject"}),
        );
        let turn = folded.last_turn();
        assert_eq!(turn["asking"][0]["ask"], "ask-2");
        assert_eq!(turn["tools"][0]["answered"], "rejected");
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "900"}),
        );
        let turn = folded.last_turn();
        assert_eq!(
            (
                &turn["status"],
                &turn["stopReason"],
                &turn["durationMs"],
                &turn["asking"]
            ),
            (
                &json!("finished"),
                &json!("end_turn"),
                &json!("900"),
                &json!([])
            )
        );
    }

    #[test]
    fn the_terminal_is_busy_while_a_turn_runs_and_not_once_it_finishes_or_is_interrupted() {
        let mut folded = folded();
        assert_eq!(folded.ask("busy", json!({})), json!(false));
        folded.start_turn(1);
        assert_eq!(folded.ask("busy", json!({})), json!(true));
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "900"}),
        );
        assert_eq!(folded.ask("busy", json!({})), json!(false));
        folded.start_turn(2);
        assert_eq!(folded.ask("busy", json!({})), json!(true));
        folded.fold(
            "turn-interrupted",
            json!({"turn": 2, "reason": "the terminal closed"}),
        );
        assert_eq!(folded.ask("busy", json!({})), json!(false));
    }

    #[test]
    fn the_terminal_is_busy_while_a_finished_turns_background_subagent_still_works() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        start_subagent(&mut folded, 1, "a1");
        finish_turn(&mut folded, 1);
        assert_eq!(folded.ask("busy", json!({})), json!(true));
        folded.start_turn(2);
        finish_turn(&mut folded, 2);
        assert_eq!(folded.ask("busy", json!({})), json!(true));
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "done", "reason": null}),
        );
        assert_eq!(folded.ask("busy", json!({})), json!(false));
    }

    #[test]
    fn an_interrupted_turn_says_why_and_an_ended_session_keeps_its_details() {
        let mut folded = folded();
        folded.fold(
            "session-started",
            json!({"provider": "claude", "sessionId": "s1", "cwd": "/repo",
                       "agentVersion": "2.1.308", "adapterVersion": "0.94.0",
                       "mode": "default", "modes": ["default", "auto"], "steering": true,
                       "options": []}),
        );
        folded.fold("mode-changed", json!({"mode": "auto"}));
        folded.start_turn(1);
        folded.fold(
            "turn-interrupted",
            json!({"turn": 1, "reason": "mozaicd stopped"}),
        );
        folded.fold("session-ended", json!({"reason": "mozaicd stopped"}));
        let session = folded.ask("current-session", json!({}));
        assert_eq!(
            (&session["mode"], &session["ended"]),
            (&json!("auto"), &json!("mozaicd stopped"))
        );
        let turn = folded.last_turn();
        assert_eq!(
            (&turn["status"], &turn["stopReason"]),
            (&json!("interrupted"), &json!("mozaicd stopped"))
        );
    }

    #[test]
    fn a_fact_for_a_turn_that_never_started_changes_nothing() {
        let mut folded = folded();
        folded.start_turn(1);
        let before = folded.last_turn();
        for (fact, payload) in [
            ("text-added", json!({"turn": 3, "text": "hi"})),
            (
                "tool-updated",
                json!({"turn": 3, "id": "toolu_9", "title": null, "status": "failed", "input": null,
                       "output": null, "explanation": null}),
            ),
            (
                "turn-finished",
                json!({"turn": 3, "stopReason": "end_turn", "durationMs": "5"}),
            ),
            ("turn-interrupted", json!({"turn": 3, "reason": "stopped"})),
        ] {
            folded.try_fold(fact, payload).unwrap();
        }
        assert_eq!(folded.last_turn(), before);
    }

    #[test]
    fn what_was_said_in_a_turn_leaves_out_its_tool_calls_and_is_found_by_where_it_started() {
        let mut folded = folded();
        assert_eq!(folded.ask("latest-said", json!({})), json!(null));
        folded.start_turn(1);
        folded.fold("text-added", json!({"turn": 1, "text": "Looking."}));
        folded.call_tool(1, "t1");
        folded.fold("text-added", json!({"turn": 1, "text": "Found it."}));
        folded.start_turn(2);
        let first = json!({"turn": 1, "seq": "1", "prompt": "fix it",
                           "texts": ["Looking.", "Found it."], "status": "running"});
        assert_eq!(folded.ask("said-at", json!({"seq": "1"})), first);
        assert_eq!(folded.ask("said-at", json!({"seq": "2"})), json!(null));
        assert_eq!(
            folded.ask("latest-said", json!({})),
            json!({"turn": 2, "seq": "5", "prompt": "fix it", "texts": [], "status": "running"})
        );
    }

    #[test]
    fn the_commands_claude_last_offered_are_kept_as_listed() {
        let mut folded = folded();
        assert_eq!(folded.ask("offered-commands", json!({})), json!([]));
        folded.fold(
            "commands-offered",
            json!({"commands": [
                {"name": "compact", "description": "Free up context", "hint": null},
                {"name": "pr-tour", "description": "Explain a pull request", "hint": "[PR]"},
            ]}),
        );
        folded.fold(
            "commands-offered",
            json!({"commands": [{"name": "init", "description": "Write a CLAUDE.md", "hint": null}]}),
        );
        assert_eq!(
            folded.ask("offered-commands", json!({})),
            json!([{"name": "init", "description": "Write a CLAUDE.md", "hint": null}])
        );
    }

    #[test]
    fn a_moved_answer_leaves_its_first_line_and_a_notice_after_it() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.call_tool(1, "read");
        folded.fold(
            "text-added",
            json!({"turn": 1, "text": "Seven changes this week.\n- one\n- two"}),
        );
        folded.fold(
            "answer-moved",
            json!({"turn": 1, "lines": 46, "path": "/cache/release-notes.md"}),
        );
        open_panel(&mut folded, "panel:notes");
        let turn = folded.last_turn();
        assert_eq!(
            turn["parts"].as_array().and_then(|parts| parts.last()),
            Some(&json!({"_tag": "text", "value": "Seven changes this week."}))
        );
        let body = folded.ask("items", json!({"count": 1}))[0]["body"].clone();
        assert_eq!(body[0]["items"][0]["opened"], json!(null));
        assert_eq!(notices(&folded).len(), 1);
    }

    #[test]
    fn a_turn_knows_where_it_started_in_the_log() {
        let mut folded = folded();
        folded.fold("mode-changed", json!({"mode": "auto"}));
        folded.start_turn(1);
        assert_eq!(folded.last_turn()["seq"], "2");
    }

    #[test]
    fn an_allowed_or_cancelled_ask_is_noted_on_its_tool() {
        let mut folded = folded();
        folded.start_turn(1);
        for (id, ask) in [("toolu_1", "ask-1"), ("toolu_2", "ask-2")] {
            folded.call_tool(1, id);
            folded.fold(
                "permission-asked",
                json!({"turn": 1, "ask": {"ask": ask, "tool": id, "title": "Run it",
                           "options": [{"id": "yes", "name": "Allow", "kind": "allow_once"}]}}),
            );
        }
        for (ask, chosen) in [("ask-1", json!("yes")), ("ask-2", Value::Null)] {
            folded.fold(
                "permission-answered",
                json!({"turn": 1, "ask": ask, "chosen": chosen}),
            );
        }
        let tools = folded.last_turn()["tools"].clone();
        assert_eq!(
            (&tools[0]["answered"], &tools[1]["answered"]),
            (&json!("allowed"), &json!("cancelled"))
        );
    }

    #[test]
    fn a_sessions_usage_follows_the_agent_and_keeps_its_last_cost() {
        let mut folded = folded();
        folded.fold(
            "session-started",
            json!({"provider": "claude", "sessionId": "s1", "cwd": "/repo",
                       "agentVersion": "2.1.308", "adapterVersion": "0.94.0",
                       "mode": "default", "modes": ["default"], "steering": true,
                       "options": []}),
        );
        assert_eq!(
            folded.ask("current-session", json!({}))["usage"],
            Value::Null
        );
        let cost = json!({"amount": 0.42, "currency": "USD"});
        folded.fold(
            "usage-changed",
            json!({"usage": {"used": "1000", "size": "1000000", "cost": cost}}),
        );
        folded.fold(
            "usage-changed",
            json!({"usage": {"used": "180000", "size": "1000000", "cost": null}}),
        );
        assert_eq!(
            folded.ask("current-session", json!({}))["usage"],
            json!({"used": "180000", "size": "1000000", "cost": cost})
        );
    }

    #[test]
    fn a_sessions_options_follow_the_agent_and_one_from_0_3_0_has_none() {
        let mut folded = folded();
        let started = json!({"provider": "claude", "sessionId": "s1", "cwd": "/repo",
                             "agentVersion": "2.1.308", "adapterVersion": "0.94.0",
                             "mode": "default", "modes": ["default"], "steering": true});
        folded.fold_at("session-started", "0.3.0", started.clone());
        assert_eq!(
            folded.ask("current-session", json!({}))["options"],
            json!([])
        );
        let fast = |on: bool| {
            json!([{"id": "fast", "name": "Fast mode", "description": null, "category": null,
                    "value": {"_tag": "boolean", "value": on}}])
        };
        let mut current = started;
        current["options"] = fast(false);
        folded.fold("session-started", current);
        folded.fold("options-changed", json!({"options": fast(true)}));
        assert_eq!(
            folded.ask("current-session", json!({}))["options"],
            fast(true)
        );
    }

    #[test]
    fn a_turn_started_by_0_2_0_has_no_attachment_and_one_from_a_pipe_keeps_it() {
        let mut folded = folded();
        folded.fold_at(
            "turn-started",
            "0.2.0",
            json!({"turn": 1, "prompt": "why?", "cwd": "/repo", "contextNote": null}),
        );
        assert_eq!(folded.last_turn()["attachment"], Value::Null);
        let attachment = json!({"command": "make", "exitCode": 2, "lines": 40, "cut": 0,
                                "output": {"hash": "abc", "bytes": "900"}});
        folded.fold(
            "turn-started",
            json!({"turn": 2, "prompt": "why?", "cwd": "/repo", "contextNote": null,
                       "attachment": attachment, "excerpts": []}),
        );
        assert_eq!(folded.last_turn()["attachment"], attachment);
    }

    #[test]
    fn a_provider_wanted_by_0_4_0_names_its_stream_as_strm() {
        let upcast = crate::mozaic_agent::upcast::<Agent>(
            "mozaic:agent/provider-wanted",
            "0.4.0",
            json!({"stream": "terminal:1"}).to_string(),
        )
        .unwrap();
        let upcast: Value = serde_json::from_str(&upcast).unwrap();
        assert_eq!(upcast, json!({"strm": "terminal:1"}));
    }

    #[test]
    fn facts_logged_by_0_9_0_hold_their_records() {
        let upcast = |name: &str, payload: Value| -> Value {
            let upcast = crate::mozaic_agent::upcast::<Agent>(
                &format!("mozaic:agent/{name}"),
                "0.9.0",
                payload.to_string(),
            )
            .unwrap();
            serde_json::from_str(&upcast).unwrap()
        };
        let provider = json!({
            "provider": "claude", "name": "Claude", "program": "node", "args": ["index.js"],
            "env": [{"name": "CLAUDE_CODE_EXECUTABLE", "value": "/bin/claude"}],
            "agentVersion": "2.1.308", "adapterVersion": "0.94.0",
            "adapter": {"npm": "@zed-industries/claude-code-acp", "version": "0.94.0", "entry": "dist/index.js"},
            "meta": {"allowedTools": ["claudeCode"], "toolResponse": ["claudeCode"]},
            "signIn": null, "startMode": "auto", "fallback": false,
        });
        let mut placed = provider.clone();
        placed["folder"] = Value::Null;
        placed["place"] = Value::Null;
        assert_eq!(
            upcast("provider-ready", provider),
            json!({"provider": placed})
        );
        let status = json!({"provider": "claude", "name": "Claude", "state": "unavailable",
                            "detail": "node isn't installed"});
        assert_eq!(
            upcast("provider-changed", status.clone()),
            json!({"status": status})
        );
        let usage = json!({"used": "1000", "size": "1000000",
                           "cost": {"amount": 0.42, "currency": "USD"}});
        assert_eq!(
            upcast("usage-changed", usage.clone()),
            json!({"usage": usage})
        );
        let ask = json!({"ask": "1-1", "tool": "toolu_1", "title": "Run npm test",
                         "options": [{"id": "allow", "name": "Allow once", "kind": "allow_once"}]});
        let mut asked = ask.clone();
        asked["turn"] = json!(1);
        assert_eq!(
            upcast("permission-asked", asked),
            json!({"turn": 1, "ask": ask})
        );
        let excerpt = json!({"path": "/repo/src/app.rs", "firstLine": 3, "lastLine": 9,
                             "text": {"hash": "abc", "bytes": "12"}});
        let mut sourced = excerpt.clone();
        sourced["source"] = Value::Null;
        assert_eq!(
            upcast("excerpt-attached", json!({"key": "a", "excerpt": excerpt})),
            json!({"attached": {"key": "a", "excerpt": sourced}})
        );
    }

    #[test]
    fn facts_logged_by_0_13_0_read_with_nothing_said_of_where_they_run() {
        let upcast = |name: &str, payload: &Value| -> Value {
            let upcast = crate::mozaic_agent::upcast::<Agent>(
                &format!("mozaic:agent/{name}"),
                "0.13.0",
                payload.to_string(),
            )
            .unwrap();
            serde_json::from_str(&upcast).unwrap()
        };
        let provider = json!({
            "provider": "claude", "name": "Claude", "program": "node", "args": ["index.js"],
            "env": [], "agentVersion": "2.1.308", "adapterVersion": "0.94.0", "adapter": null,
            "meta": null, "signIn": null, "startMode": null, "fallback": false,
        });
        let mut placed = provider.clone();
        placed["folder"] = Value::Null;
        placed["place"] = Value::Null;
        assert_eq!(
            upcast("provider-ready", &json!({"provider": provider})),
            json!({"provider": placed})
        );
        let started = json!({"provider": "claude", "sessionId": "s1", "cwd": "/repo",
                             "agentVersion": "2.1.308", "adapterVersion": "0.94.0",
                             "mode": "default", "modes": ["default"], "steering": true,
                             "options": [{"id": "model", "name": "Model", "description": null,
                                          "category": "model",
                                          "value": {"_tag": "select", "current": "opus",
                                              "choices": [{"value": "opus", "name": "Opus",
                                                           "description": null, "group": null}]}}]});
        let mut now = started.clone();
        now["place"] = Value::Null;
        let read = upcast("session-started", &started);
        assert_eq!(read, now);
        let failed = json!({"provider": "claude", "fallback": true, "reason": "exit 1"});
        let mut named = failed.clone();
        named["name"] = Value::Null;
        assert_eq!(upcast("session-failed", &failed), named);
        let mut folded = folded();
        folded.fold("session-started", read);
        let session = folded.ask("current-session", json!({}));
        assert_eq!(session["sessionId"], "s1");
        assert_eq!(session["options"], started["options"]);
        assert_eq!(session["place"], Value::Null);
    }

    #[test]
    fn excerpts_logged_by_0_11_0_name_no_source() {
        let upcast = |name: &str, payload: Value| -> Value {
            let upcast = crate::mozaic_agent::upcast::<Agent>(
                &format!("mozaic:agent/{name}"),
                "0.11.0",
                payload.to_string(),
            )
            .unwrap();
            serde_json::from_str(&upcast).unwrap()
        };
        let excerpt = json!({"path": "/repo/src/app.rs", "firstLine": 3, "lastLine": 9,
                             "text": null});
        let mut sourced = excerpt.clone();
        sourced["source"] = Value::Null;
        assert_eq!(
            upcast(
                "excerpt-attached",
                json!({"attached": {"key": "a", "excerpt": excerpt}})
            ),
            json!({"attached": {"key": "a", "excerpt": sourced}})
        );
        let started = upcast(
            "turn-started",
            json!({"turn": 1, "prompt": "why?", "cwd": "/repo", "contextNote": null,
                   "attachment": null, "excerpts": [excerpt]}),
        );
        assert_eq!(started["excerpts"], json!([sourced]));
        let prompt = upcast(
            "prompt",
            json!({"text": "why?", "cwd": "/repo", "attachment": null, "excerpts": [excerpt]}),
        );
        assert_eq!(prompt["excerpts"], json!([sourced]));
    }

    #[test]
    fn a_turns_files_are_the_full_paths_its_tool_calls_touched_once_each() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.start_turn(2);
        for (turn, id, location) in [
            (1, "a", "/tmp/mozaic-wt-x/src/a.rs:12"),
            (1, "b", "/tmp/mozaic-wt-x/src/a.rs"),
            (1, "c", "src/relative.rs"),
            (2, "d", "/repo/other.rs"),
        ] {
            folded.fold(
                "tool-called",
                json!({"turn": turn, "tool": {
                    "id": id, "title": "Edit", "kind": "edit", "status": "pending",
                    "locations": [location], "input": null, "explanation": null,
                    "changes": [],
                }}),
            );
        }
        let files = |turn: u32| folded.ask("turn-files", json!({"turn": turn}))["paths"].clone();
        assert_eq!(files(1), json!(["/tmp/mozaic-wt-x/src/a.rs"]));
        assert_eq!(files(2), json!(["/repo/other.rs"]));
        assert_eq!(files(9), json!([]));
    }

    #[test]
    fn a_call_that_names_no_path_offers_its_input_unless_it_ran_a_command() {
        let mut folded = folded();
        folded.start_turn(1);
        let input = json!({"hash": "h", "bytes": "4"});
        for (id, kind) in [("a", "read"), ("b", "execute")] {
            folded.fold(
                "tool-called",
                json!({"turn": 1, "tool": {
                    "id": id, "title": "T", "kind": kind, "status": "pending",
                    "locations": [], "input": input, "explanation": null,
                    "changes": [],
                }}),
            );
        }
        let touched = folded.ask("turn-files", json!({"turn": 1}));
        assert_eq!(touched["inputs"], json!([input]));
        assert_eq!(touched["paths"], json!([]));
    }

    #[test]
    fn a_tool_call_logged_by_0_1_0_reads_as_one_with_no_explanation() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.fold_at(
            "tool-called",
            "0.1.0",
            json!({"turn": 1, "tool": {
                "id": "toolu_1", "title": "Bash", "kind": "execute", "status": "pending",
                "locations": [], "input": null, "output": null,
            }}),
        );
        folded.fold_at(
            "tool-updated",
            "0.1.0",
            json!({"turn": 1, "id": "toolu_1", "title": null, "status": "completed",
                       "input": null, "output": null}),
        );
        let tool = &folded.last_turn()["tools"][0];
        assert_eq!(
            (&tool["status"], &tool["explanation"], &tool["answered"]),
            (&json!("completed"), &Value::Null, &Value::Null)
        );
    }

    #[test]
    fn the_fields_history_is_what_you_asked_newest_first_without_repeats_in_a_row() {
        let mut folded = folded();
        for (turn, prompt) in [(1, "why?"), (2, "why?"), (3, "fix it"), (4, "why?")] {
            folded.fold(
                "turn-started",
                json!({"turn": turn, "prompt": prompt, "cwd": "/repo", "contextNote": null,
                           "excerpts": []}),
            );
        }
        assert_eq!(
            folded.ask("prompts", json!({})),
            json!(["why?", "fix it", "why?"])
        );
    }

    #[test]
    fn a_question_waits_in_its_turn_until_settled_and_an_ended_turn_cancels_the_rest() {
        let mut folded = folded();
        folded.start_turn(1);
        for (index, text) in ["Which database?", "Which checks?"].iter().enumerate() {
            folded.fold(
                "question-asked",
                json!({"turn": 1, "question": {
                    "question": format!("1-1-{index}"), "tool": "toolu_ask", "header": "",
                    "text": text, "many": index == 1,
                    "options": [{"label": "Postgres", "description": null}],
                }}),
            );
        }
        folded.fold(
            "question-answered",
            json!({"turn": 1, "question": "1-1-0",
                   "answer": {"_tag": "answered", "picked": ["Postgres"], "other": null}}),
        );
        let answers = |folded: &Folded<Agent>| -> Vec<Value> {
            folded.last_turn()["questions"]
                .as_array()
                .unwrap()
                .iter()
                .map(|asked| asked["answer"].clone())
                .collect()
        };
        assert_eq!(
            answers(&folded),
            [
                json!({"_tag": "answered", "picked": ["Postgres"], "other": null}),
                Value::Null
            ]
        );
        assert_eq!(
            folded.ask("items", json!({"count": 1}))[0]["chip"],
            "waiting"
        );
        folded.fold(
            "turn-interrupted",
            json!({"turn": 1, "reason": "cancelled"}),
        );
        assert_eq!(answers(&folded)[1], json!({"_tag": "cancelled"}));
    }

    #[test]
    fn a_changed_answer_replaces_the_one_claude_heard_and_the_card_shows_what_it_replaced() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.fold(
            "question-asked",
            json!({"turn": 1, "question": {
                "question": "1-1-0", "tool": "toolu_ask", "header": "Where",
                "text": "Where should answers show?", "many": false,
                "options": [
                    {"label": "Diffs", "description": null},
                    {"label": "Claude's messages", "description": null},
                ],
            }}),
        );
        let reply = |picked: &str| json!({"_tag": "answered", "picked": [picked], "other": null});
        folded.fold(
            "question-answered",
            json!({"turn": 1, "question": "1-1-0", "answer": reply("Diffs")}),
        );
        folded.fold(
            "question-answered",
            json!({"turn": 1, "question": "1-1-0", "answer": reply("Claude's messages")}),
        );
        let row = |folded: &Folded<Agent>| -> (Value, Value) {
            let body = folded.ask("items", json!({"count": 1}))[0]["body"].clone();
            let card = body
                .as_array()
                .unwrap()
                .iter()
                .find(|block| block["_tag"] == "facts")
                .cloned()
                .unwrap_or_default();
            let fact = &card["facts"][0];
            (fact["value"].clone(), fact["was"].clone())
        };
        assert_eq!(row(&folded), (json!("Claude's messages"), Value::Null));
        folded.fold(
            "answer-changed",
            json!({"turn": 1, "question": "1-1-0", "answer": {"picked": ["Diffs"], "other": null}}),
        );
        assert_eq!(folded.last_turn()["questions"][0]["answer"], reply("Diffs"));
        assert_eq!(row(&folded), (json!("Diffs"), json!("Claude's messages")));
        assert_eq!(
            folded.ask("asked-question", json!({"question": "1-1-0"}))["answer"],
            reply("Diffs")
        );
        assert_eq!(
            folded.ask("asked-question", json!({"question": "2-1-0"})),
            Value::Null
        );
    }

    fn limit(window: &str, status: &str, used: u8, warned: Option<&str>, resets: &str) -> Value {
        json!({"limit": {
            "window": window, "status": status, "used": used,
            "resetsAt": "1796239800000", "resets": resets, "warned": warned,
            "terminal": "terminal:1", "readAt": "1796230000000", "read": "11:46am",
        }})
    }

    fn account() -> Folded<Agent> {
        mozaic_fold::folded!(Agent, crate::mozaic_agent).on("mozaic:agent")
    }

    fn status(folded: &Folded<Agent>) -> (Value, Value, Value) {
        let item = folded.ask("usage-status", json!({}));
        (
            item["text"].clone(),
            item["tone"].clone(),
            item["detail"].clone(),
        )
    }

    #[test]
    fn the_usage_button_shows_its_percent_only_from_the_warning_and_reads_out_every_limit() {
        let mut folded = account();
        assert_eq!(
            status(&folded),
            (
                json!(""),
                Value::Null,
                json!("Claude usage: no reading yet")
            )
        );
        folded.fold(
            "limit-read",
            limit("fiveHour", "allowed", 41, None, "2:30pm"),
        );
        folded.fold(
            "limit-read",
            limit("sevenDay", "allowed", 28, None, "Mon 9:00am"),
        );
        assert_eq!(
            status(&folded),
            (
                json!(""),
                Value::Null,
                json!(
                    "Claude usage: 5-hour limit 41%, resets 2:30pm; weekly limit 28%, resets Mon 9:00am"
                )
            )
        );
        folded.fold(
            "limit-read",
            limit("fiveHour", "allowed", 78, Some("first"), "2:30pm"),
        );
        assert_eq!(status(&folded).0, json!("78%"));
        assert_eq!(status(&folded).1, json!("warn"));
        folded.fold(
            "limit-read",
            limit("fiveHour", "warning", 93, Some("again"), "2:30pm"),
        );
        assert_eq!(
            (status(&folded).0, status(&folded).1),
            (json!("93%"), json!("bad"))
        );
        folded.fold(
            "limit-read",
            limit("fiveHour", "reached", 100, Some("again"), "2:30pm"),
        );
        assert_eq!(
            status(&folded),
            (
                json!("100%"),
                json!("bad"),
                json!(
                    "Claude usage: 5-hour limit reached, resets 2:30pm; weekly limit 28%, resets Mon 9:00am"
                )
            )
        );
        folded.fold(
            "limit-read",
            limit("sevenDay", "allowed", 97, Some("again"), "Mon 9:00am"),
        );
        assert_eq!(status(&folded).0, json!("100%"));
    }

    #[test]
    fn a_reset_limit_is_gone_from_the_button_until_its_read_again() {
        let mut folded = account();
        folded.fold(
            "limit-read",
            limit("fiveHour", "reached", 100, Some("again"), "2:30pm"),
        );
        folded.fold("limit-reset", json!({"window": "fiveHour"}));
        assert_eq!(
            status(&folded),
            (
                json!(""),
                Value::Null,
                json!("Claude usage: 5-hour limit reset at 2:30pm")
            )
        );
        assert_eq!(folded.ask("usage-limits", json!({})), json!([]));
        folded.fold("limit-reset", json!({"window": "sevenDay"}));
        folded.fold(
            "limit-read",
            limit("fiveHour", "allowed", 2, None, "7:30pm"),
        );
        assert_eq!(status(&folded).0, json!(""));
        assert_eq!(folded.ask("usage-limits", json!({}))[0]["used"], json!(2));
    }

    #[test]
    fn the_usage_popover_lists_each_limit_with_where_it_was_read_and_a_banner_while_one_is_reached()
    {
        let mut folded = account();
        let empty = folded.ask("claude-usage", json!({}));
        assert_eq!(
            empty[0],
            json!({"_tag": "text", "value": "No reading yet."})
        );
        folded.fold(
            "limit-read",
            limit("sevenDay", "allowed", 28, None, "Mon 9:00am"),
        );
        folded.fold(
            "limit-read",
            limit("fiveHour", "reached", 100, Some("again"), "2:30pm"),
        );
        let blocks = folded.ask("claude-usage", json!({}));
        let tags: Vec<&str> = blocks
            .as_array()
            .unwrap()
            .iter()
            .map(|block| block["_tag"].as_str().unwrap())
            .collect();
        assert_eq!(tags, ["banner", "bar", "bar", "row", "text"]);
        assert_eq!(
            (&blocks[0]["tone"], &blocks[0]["title"]),
            (
                &json!("bad"),
                &json!("5-hour limit reached · resets 2:30pm")
            )
        );
        let rows: Vec<(Value, Value, Value, Value)> = blocks.as_array().unwrap()[1..4]
            .iter()
            .map(|row| {
                (
                    row["label"].clone(),
                    row["percent"].clone(),
                    row["detail"].clone(),
                    row["panel"].clone(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    json!("5-hour limit"),
                    json!(100),
                    json!("reached · resets 2:30pm"),
                    Value::Null
                ),
                (
                    json!("Weekly limit"),
                    json!(28),
                    json!("resets Mon 9:00am"),
                    Value::Null
                ),
                (
                    json!("Read at 11:46am"),
                    Value::Null,
                    Value::Null,
                    json!("terminal:1")
                ),
            ]
        );
        assert_eq!(
            (&blocks[1]["tone"], &blocks[2]["tone"]),
            (&json!("bad"), &json!("ok"))
        );
    }

    #[test]
    fn usage_limits_live_on_the_account_stream_and_a_terminal_hears_none() {
        let mut folded = folded();
        assert_eq!(folded.ask("usage-limits", json!({})), json!([]));
        folded.start_turn(1);
        assert_eq!(folded.ask("usage-status", json!({}))["text"], json!(""));
    }

    const BASE: u64 = 1_700_000_000_000;

    fn standing(folded: &Folded<Agent>) -> Value {
        folded.ask("claude-state", json!({}))
    }

    fn standing_in(folded: &Folded<Agent>) -> (Value, Value) {
        let now = standing(folded);
        (now["state"].clone(), now["doing"].clone())
    }

    fn update_tool(folded: &mut Folded<Agent>, id: &str, status: &str) {
        folded.fold(
            "tool-updated",
            json!({"turn": 1, "id": id, "title": null, "status": status, "input": null,
                   "output": null, "explanation": null, "changes": null}),
        );
    }

    #[test]
    fn claude_has_no_state_before_a_session_and_is_idle_once_it_has_one() {
        let mut folded = folded();
        assert_eq!(standing(&folded), Value::Null);
        session_started(&mut folded);
        let now = standing(&folded);
        assert_eq!(
            (&now["state"], &now["label"], &now["since"], &now["doing"]),
            (&json!("idle"), &json!("Idle"), &Value::Null, &Value::Null)
        );
        folded.start_turn(1);
        finish_turn(&mut folded, 1);
        assert_eq!(standing(&folded)["state"], "idle");
    }

    #[test]
    fn a_working_turn_says_what_claude_is_doing_and_when_it_last_said_anything() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        let now = standing(&folded);
        assert_eq!(
            (
                &now["state"],
                &now["label"],
                &now["doing"],
                &now["quietAfter"]
            ),
            (
                &json!("working"),
                &json!("Working"),
                &json!("Thinking"),
                &json!("no-activity-after")
            )
        );
        assert_eq!(now["since"], json!((BASE + 2).to_string()));
        assert_eq!(now["heard"], json!(BASE.to_string()));
        folded.call_tool(1, "toolu_1");
        assert_eq!(standing_in(&folded), (json!("working"), json!("Read a.rs")));
        update_tool(&mut folded, "toolu_1", "in_progress");
        assert_eq!(standing_in(&folded).1, json!("Read a.rs"));
        update_tool(&mut folded, "toolu_1", "completed");
        assert_eq!(standing_in(&folded).1, json!("Thinking"));
        folded.fold("text-added", json!({"turn": 1, "text": "Found it."}));
        assert_eq!(standing_in(&folded).1, json!("Writing"));
        folded.fold("thought-heard", json!({"turn": 1}));
        assert_eq!(standing_in(&folded).1, json!("Thinking"));
        finish_turn(&mut folded, 1);
        let now = standing(&folded);
        assert_eq!(
            (&now["state"], &now["since"], &now["doing"], &now["heard"]),
            (&json!("idle"), &Value::Null, &Value::Null, &Value::Null)
        );
    }

    #[test]
    fn the_last_update_is_given_to_the_whole_second() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        for _ in 0..1_500 {
            folded.fold("thought-heard", json!({"turn": 1}));
        }
        assert_eq!(
            standing(&folded)["heard"],
            json!((BASE + 1_000).to_string())
        );
    }

    #[test]
    fn a_turn_waiting_on_you_says_what_it_waits_for() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        folded.fold(
            "permission-asked",
            json!({"turn": 1, "ask": {"ask": "ask-1", "tool": "toolu_1", "title": "Run npm test",
                   "options": [{"id": "reject", "name": "Reject", "kind": "reject_once"}]}}),
        );
        assert_eq!(
            standing_in(&folded),
            (json!("waiting"), json!("Run npm test"))
        );
        assert_eq!(standing(&folded)["label"], "Waiting on you");
        folded.fold(
            "permission-answered",
            json!({"turn": 1, "ask": "ask-1", "chosen": "reject"}),
        );
        assert_eq!(standing_in(&folded).0, json!("working"));
    }

    fn would_cut_off(folded: &Folded<Agent>) -> Value {
        folded.ask("would-cut-off", json!({}))
    }

    #[test]
    fn nothing_would_be_cut_off_before_a_session_while_idle_or_while_only_writing_and_thinking() {
        let mut folded = folded();
        assert_eq!(would_cut_off(&folded), Value::Null);
        session_started(&mut folded);
        assert_eq!(would_cut_off(&folded), Value::Null);
        folded.start_turn(1);
        assert_eq!(would_cut_off(&folded), Value::Null);
        folded.fold("text-added", json!({"turn": 1, "text": "Found it."}));
        assert_eq!(would_cut_off(&folded), Value::Null);
        folded.call_tool(1, "toolu_1");
        update_tool(&mut folded, "toolu_1", "completed");
        assert_eq!(would_cut_off(&folded), Value::Null);
    }

    #[test]
    fn a_running_tool_would_be_cut_off_until_it_finishes() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        let held = would_cut_off(&folded);
        assert_eq!(
            (
                &held["tool"],
                &held["subagents"],
                &held["asking"],
                &held["carryingOn"]
            ),
            (&json!("Read a.rs"), &json!(0), &Value::Null, &json!(false))
        );
        update_tool(&mut folded, "toolu_1", "completed");
        assert_eq!(would_cut_off(&folded), Value::Null);
    }

    #[test]
    fn working_and_waiting_subagents_would_be_cut_off_until_they_are_done() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        start_subagent(&mut folded, 1, "a1");
        start_subagent(&mut folded, 1, "a2");
        finish_turn(&mut folded, 1);
        assert_eq!(would_cut_off(&folded)["subagents"], json!(2));
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "waiting", "reason": null}),
        );
        assert_eq!(would_cut_off(&folded)["subagents"], json!(2));
        for id in ["a1", "a2"] {
            folded.fold(
                "subagent-changed",
                json!({"sessionId": id, "state": "done", "reason": null}),
            );
        }
        assert_eq!(would_cut_off(&folded), Value::Null);
    }

    #[test]
    fn a_question_waiting_on_you_would_be_cut_off_until_it_is_answered() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        folded.fold(
            "permission-asked",
            json!({"turn": 1, "ask": {"ask": "ask-1", "tool": "toolu_1", "title": "Run npm test",
                   "options": [{"id": "reject", "name": "Reject", "kind": "reject_once"}]}}),
        );
        assert_eq!(would_cut_off(&folded)["asking"], json!("Run npm test"));
        folded.fold(
            "permission-answered",
            json!({"turn": 1, "ask": "ask-1", "chosen": "reject"}),
        );
        assert_eq!(would_cut_off(&folded)["asking"], Value::Null);
    }

    #[test]
    fn a_countdown_to_carrying_on_would_be_cut_off_until_it_is_cancelled_or_sent() {
        let mut folded = cut_off_turn();
        assert_eq!(would_cut_off(&folded), Value::Null);
        folded.fold(
            "carry-on-planned",
            json!({"turn": 1, "sendAt": "1700000005000"}),
        );
        assert_eq!(would_cut_off(&folded)["carryingOn"], json!(true));
        folded.fold("carry-on-cancelled", json!({"turn": 1}));
        assert_eq!(would_cut_off(&folded), Value::Null);
    }

    #[test]
    fn nothing_would_be_cut_off_in_a_session_that_ended() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.call_tool(1, "toolu_1");
        folded.fold("session-ended", json!({"reason": "the agent crashed"}));
        assert_eq!(would_cut_off(&folded), Value::Null);
    }

    #[test]
    fn a_session_that_ended_or_a_turn_cut_off_is_stopped_with_why() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.fold(
            "turn-interrupted",
            json!({"turn": 1, "reason": "its agent session stopped before the turn finished"}),
        );
        let now = standing(&folded);
        assert_eq!(
            (&now["state"], &now["label"], &now["reason"]),
            (
                &json!("stopped"),
                &json!("Stopped"),
                &json!("its agent session stopped before the turn finished")
            )
        );
        folded.start_turn(2);
        assert_eq!(standing(&folded)["state"], "working");
        folded.fold("session-ended", json!({"reason": "the agent crashed"}));
        let now = standing(&folded);
        assert_eq!(
            (&now["state"], &now["reason"]),
            (&json!("stopped"), &json!("the agent crashed"))
        );
        let bar = folded.ask("session-bar", json!({}));
        assert_eq!(bar.as_array().map(Vec::len), Some(1));
        assert_eq!(bar[0]["block"]["_tag"], "progress");
    }

    #[test]
    fn a_cancelled_turn_leaves_claude_idle_not_stopped() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "cancelled", "durationMs": "900"}),
        );
        assert_eq!(standing(&folded)["state"], "idle");
    }

    #[test]
    fn a_background_subagent_keeps_claude_working_after_its_turn_finished() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        start_subagent(&mut folded, 1, "a1");
        finish_turn(&mut folded, 1);
        let now = standing(&folded);
        assert_eq!(
            (&now["state"], &now["doing"]),
            (&json!("working"), &json!("1 subagent working"))
        );
        assert_eq!(now["since"], json!((BASE + 3).to_string()));
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "waiting", "reason": null}),
        );
        assert_eq!(standing(&folded)["state"], "waiting");
        folded.fold(
            "subagent-changed",
            json!({"sessionId": "a1", "state": "done", "reason": null}),
        );
        assert_eq!(standing(&folded)["state"], "idle");
    }

    fn plan(folded: &mut Folded<Agent>, steps: &[(&str, &str)]) {
        let entries: Vec<Value> = steps
            .iter()
            .map(|(content, status)| json!({"content": content, "status": status}))
            .collect();
        folded.fold("plan-updated", json!({"turn": 1, "entries": entries}));
    }

    #[test]
    fn claudes_plan_names_the_step_it_is_on_and_lists_every_step() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        assert_eq!(standing(&folded)["step"], Value::Null);
        assert_eq!(standing(&folded)["plan"], Value::Null);
        plan(
            &mut folded,
            &[
                ("Read the config", "completed"),
                ("Run the tests", "inProgress"),
                ("Fix what fails", "pending"),
            ],
        );
        let now = standing(&folded);
        assert_eq!(
            (&now["step"], &now["plan"]),
            (&json!("Step 2 of 3: Run the tests"), &json!("plan"))
        );
        let blocks = folded.ask("plan", json!({}));
        let rows: Vec<(Value, Value)> = blocks[0]["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| (entry["row"]["label"].clone(), entry["mark"].clone()))
            .collect();
        assert_eq!(
            rows,
            [
                (json!("Read the config"), json!("done")),
                (json!("Run the tests"), json!("working")),
                (json!("Fix what fails"), json!("idle")),
            ]
        );
        plan(
            &mut folded,
            &[
                ("Read the config", "completed"),
                ("Run the tests", "completed"),
            ],
        );
        assert_eq!(standing(&folded)["step"], "All 2 steps done");
        finish_turn(&mut folded, 1);
        let idle = standing(&folded);
        assert_eq!((&idle["step"], &idle["plan"]), (&Value::Null, &Value::Null));
        folded.start_turn(2);
        assert_eq!(folded.ask("plan", json!({})), json!([]));
    }

    #[test]
    fn the_session_bar_leads_with_the_line() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        let bar = folded.ask("session-bar", json!({}));
        assert_eq!(bar[0]["key"], "progress");
        assert_eq!(bar[0]["block"]["_tag"], "progress");
        assert_eq!(bar[0]["block"]["state"], "working");
    }

    fn start_session(folded: &mut Folded<Agent>, id: &str) {
        folded.fold(
            "session-started",
            json!({"provider": "claude", "sessionId": id, "cwd": "/repo",
                   "agentVersion": "2.1.308", "adapterVersion": "0.94.0",
                   "mode": "default", "modes": ["default"], "steering": true,
                   "options": []}),
        );
    }

    fn spend(folded: &mut Folded<Agent>, amount: f64) {
        folded.fold(
            "usage-changed",
            json!({"usage": {"used": "1000", "size": "1000000",
                             "cost": {"amount": amount, "currency": "USD"}}}),
        );
    }

    fn subagent_spent(folded: &mut Folded<Agent>, id: &str, amount: f64) {
        folded.fold(
            "subagent-cost",
            json!({"sessionId": id, "cost": {"amount": amount, "currency": "USD"}}),
        );
    }

    fn total(folded: &Folded<Agent>) -> f64 {
        folded.ask("current-session", json!({}))["usage"]["cost"]["amount"]
            .as_f64()
            .unwrap()
    }

    fn meter_lines(folded: &Folded<Agent>) -> Value {
        let bar = folded.ask("session-bar", json!({}));
        bar.as_array()
            .unwrap()
            .iter()
            .find(|item| item["key"] == "cost")
            .map(|item| item["block"]["breakdown"].clone())
            .unwrap()
    }

    #[test]
    fn a_subagents_cost_adds_to_the_total_and_follows_its_own_updates() {
        let mut folded = folded();
        start_session(&mut folded, "s1");
        spend(&mut folded, 1.0);
        subagent_spent(&mut folded, "a1", 0.5);
        subagent_spent(&mut folded, "a2", 0.25);
        assert!((total(&folded) - 1.75).abs() < 1e-9);
        subagent_spent(&mut folded, "a1", 0.75);
        spend(&mut folded, 1.5);
        assert!((total(&folded) - 2.5).abs() < 1e-9);
    }

    #[test]
    fn a_subagents_cost_before_the_main_session_reports_one_still_counts() {
        let mut folded = folded();
        start_session(&mut folded, "s1");
        subagent_spent(&mut folded, "a1", 0.5);
        folded.fold(
            "usage-changed",
            json!({"usage": {"used": "10", "size": "1000000", "cost": null}}),
        );
        assert!((total(&folded) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn a_resumed_sessions_cost_adds_to_what_was_spent_before_its_restart() {
        let mut folded = folded();
        start_session(&mut folded, "s1");
        spend(&mut folded, 2.0);
        subagent_spent(&mut folded, "a1", 0.5);
        start_session(&mut folded, "s1");
        spend(&mut folded, 0.25);
        assert!((total(&folded) - 2.75).abs() < 1e-9);
        start_session(&mut folded, "s1");
        spend(&mut folded, 0.5);
        assert!((total(&folded) - 3.25).abs() < 1e-9);
    }

    #[test]
    fn a_resume_that_replays_the_cost_so_far_is_not_counted_twice() {
        let mut folded = folded();
        start_session(&mut folded, "s1");
        spend(&mut folded, 2.0);
        start_session(&mut folded, "s1");
        spend(&mut folded, 2.0);
        assert!((total(&folded) - 2.0).abs() < 1e-9);
        spend(&mut folded, 2.5);
        assert!((total(&folded) - 2.5).abs() < 1e-9);
    }

    #[test]
    fn a_new_conversation_starts_from_nothing() {
        let mut folded = folded();
        start_session(&mut folded, "s1");
        spend(&mut folded, 2.0);
        subagent_spent(&mut folded, "a1", 0.5);
        start_session(&mut folded, "s9");
        spend(&mut folded, 0.1);
        assert!((total(&folded) - 0.1).abs() < 1e-9);
        assert_eq!(meter_lines(&folded), Value::Null);
    }

    #[test]
    fn the_meter_breaks_the_total_down_by_session_subagents_and_earlier_runs() {
        let mut folded = folded();
        start_session(&mut folded, "s1");
        spend(&mut folded, 2.0);
        assert_eq!(meter_lines(&folded), Value::Null);
        start_session(&mut folded, "s1");
        spend(&mut folded, 0.5);
        subagent_spent(&mut folded, "a1", 0.25);
        subagent_spent(&mut folded, "a2", 0.5);
        let usd = |amount: f64| json!({"amount": amount, "currency": "USD"});
        assert_eq!(
            meter_lines(&folded),
            json!([
                {"label": "This session", "cost": usd(0.5)},
                {"label": "2 subagents", "cost": usd(0.75)},
                {"label": "Earlier runs", "cost": usd(2.0)},
            ])
        );
    }

    fn restart(folded: &mut Folded<Agent>, turn: u32, reason: &str) {
        folded.fold(
            "session-restarted",
            json!({"turn": turn, "reason": reason, "when": "10:42am"}),
        );
        folded.fold(
            "turn-interrupted",
            json!({"turn": turn, "reason": "cut off when agent was reloaded"}),
        );
    }

    fn cut_off_turn() -> Folded<Agent> {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.fold("text-added", json!({"turn": 1, "text": "Splitting it up."}));
        folded.call_tool(1, "t1");
        start_subagent(&mut folded, 1, "a1");
        folded.fold(
            "subagent-progressed",
            json!({"sessionId": "a1", "lastTool": "Bash: cargo test", "tools": 18}),
        );
        restart(&mut folded, 1, "it was reloaded");
        folded
    }

    fn stream_items(folded: &Folded<Agent>) -> Vec<Value> {
        folded
            .ask("items", json!({"count": 10}))
            .as_array()
            .unwrap()
            .clone()
    }

    fn button_labels(entry: &Value) -> Vec<Value> {
        entry["buttons"]
            .as_array()
            .unwrap()
            .iter()
            .map(|button| button["label"].clone())
            .collect()
    }

    #[test]
    fn a_turn_a_restart_cut_off_is_marked_with_why_and_offers_continue() {
        let folded = cut_off_turn();
        let items = stream_items(&folded);
        assert_eq!(items.len(), 2);
        let (turn, mark) = (&items[0], &items[1]);
        assert_eq!(turn["chip"], "cut off");
        assert!(
            turn["note"]
                .as_str()
                .unwrap()
                .starts_with("cut off by the restart after")
        );
        assert_eq!(button_labels(turn), [json!("Continue")]);
        assert_eq!(mark["_tag"], "divider");
        assert_eq!(mark["label"], "↻ Claude restarted: agent was reloaded");
        assert_eq!(mark["tone"], "warn");
        assert!(mark["hover"].as_str().unwrap().contains("reloaded"));
    }

    #[test]
    fn a_crash_and_a_daemon_restart_read_in_the_mark() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        restart(
            &mut folded,
            1,
            "ran out of fuel: its budget of 100 is the default",
        );
        let items = stream_items(&folded);
        assert_eq!(
            items[1]["label"],
            "↻ Claude restarted: agent crashed: ran out of fuel"
        );
        assert_eq!(
            items[1]["hover"],
            "ran out of fuel: its budget of 100 is the default"
        );
        let mut folded = self::folded();
        session_started(&mut folded);
        folded.start_turn(1);
        restart(&mut folded, 1, "Mozaic started");
        assert_eq!(
            stream_items(&folded)[1]["label"],
            "↻ Claude restarted: Mozaic restarted"
        );
    }

    #[test]
    fn the_carry_on_prompt_says_why_when_and_what_didnt_finish() {
        let folded = cut_off_turn();
        let offer = folded.ask("carrying-on", json!({"now": "1700000000100"}));
        assert_eq!(offer["turn"], 1);
        assert_eq!(offer["byItself"], true);
        let prompt = offer["prompt"].as_str().unwrap();
        assert!(prompt.starts_with(
            "Your session was restarted at 10:42am because the agent extension was reloaded, which cut off your last turn before it finished."
        ));
        assert!(prompt.contains("Read a.rs (`Read`) was stopped after"));
        assert!(prompt.contains(
            "Your subagent was stopped too: “Look into a1” after 18 tool calls (last: `Bash: cargo test`). Their edits so far are on disk. Start again the ones you still need."
        ));
        assert!(prompt.ends_with("Carry on where you left off."));
    }

    #[test]
    fn a_planned_carry_on_is_a_card_with_a_countdown_until_it_is_sent_or_cancelled() {
        let mut folded = cut_off_turn();
        folded.fold(
            "carry-on-planned",
            json!({"turn": 1, "sendAt": "1700000005000"}),
        );
        let items = stream_items(&folded);
        assert_eq!(items.len(), 3);
        assert_eq!(button_labels(&items[0]), Vec::<Value>::new());
        let card = &items[2];
        assert_eq!(card["title"], "Carry on where you left off");
        assert_eq!(card["sign"], "Mozaic");
        assert_eq!(card["countsTo"], "1700000005000");
        assert_eq!(button_labels(card), [json!("Send now"), json!("Cancel")]);
        folded.fold("carry-on-cancelled", json!({"turn": 1}));
        let items = stream_items(&folded);
        assert_eq!(items.len(), 2);
        assert_eq!(button_labels(&items[0]), [json!("Continue")]);
        let offer = folded.ask("carrying-on", json!({"now": "1700000000100"}));
        assert_eq!(offer["byItself"], false);
    }

    #[test]
    fn the_status_line_says_restarted_and_counts_to_the_cards_moment_then_falls_back_or_works() {
        let mut folded = cut_off_turn();
        let before = standing(&folded);
        assert_eq!(
            (&before["state"], &before["label"], &before["countsTo"]),
            (&json!("stopped"), &json!("Stopped"), &Value::Null)
        );
        folded.fold(
            "carry-on-planned",
            json!({"turn": 1, "sendAt": "1700000005000"}),
        );
        let counting = standing(&folded);
        assert_eq!(
            (
                &counting["state"],
                &counting["label"],
                &counting["reason"],
                &counting["countsTo"]
            ),
            (
                &json!("idle"),
                &json!("Restarted"),
                &json!("agent was reloaded"),
                &json!("1700000005000")
            )
        );
        let bar = folded.ask("session-bar", json!({}));
        assert_eq!(bar[0]["block"]["_tag"], "progress");
        assert_eq!(stream_items(&folded)[2]["countsTo"], counting["countsTo"]);
        folded.fold("carry-on-cancelled", json!({"turn": 1}));
        assert_eq!(standing(&folded), before);
        folded.fold(
            "carry-on-planned",
            json!({"turn": 1, "sendAt": "1700000005000"}),
        );
        folded.fold("carry-on-sent", json!({"turn": 1}));
        assert_eq!(standing(&folded)["label"], "Stopped");
        folded.fold(
            "turn-started",
            json!({"turn": 2, "prompt": "Your session was restarted", "cwd": "/repo",
                   "contextNote": null, "excerpts": []}),
        );
        let working = standing(&folded);
        assert_eq!(
            (&working["state"], &working["countsTo"]),
            (&json!("working"), &Value::Null)
        );
    }

    #[test]
    fn a_carry_on_that_was_sent_starts_a_turn_drawn_as_mozaics_and_settles_the_mark() {
        let mut folded = cut_off_turn();
        folded.fold(
            "carry-on-planned",
            json!({"turn": 1, "sendAt": "1700000005000"}),
        );
        folded.fold("carry-on-sent", json!({"turn": 1}));
        folded.fold(
            "turn-started",
            json!({"turn": 2, "prompt": "Your session was restarted", "cwd": "/repo",
                   "contextNote": null, "excerpts": []}),
        );
        let items = stream_items(&folded);
        assert_eq!(items.len(), 3);
        assert_eq!(button_labels(&items[0]), Vec::<Value>::new());
        let carried = &items[2];
        assert_eq!(carried["sign"], "Mozaic");
        assert_eq!(carried["title"], "Carry on where you left off");
        assert_eq!(carried["body"][0]["value"], "Your session was restarted");
        assert_eq!(
            folded.ask("carrying-on", json!({"now": "1700000000100"})),
            Value::Null
        );
    }

    #[test]
    fn a_second_restart_that_cuts_the_carry_on_off_asks_instead_of_looping() {
        let mut folded = cut_off_turn();
        folded.fold("carry-on-sent", json!({"turn": 1}));
        folded.fold(
            "turn-started",
            json!({"turn": 2, "prompt": "carry on", "cwd": "/repo",
                   "contextNote": null, "excerpts": []}),
        );
        restart(&mut folded, 2, "it was reloaded");
        let offer = folded.ask("carrying-on", json!({"now": "1700000000100"}));
        assert_eq!(offer["turn"], 2);
        assert_eq!(offer["byItself"], false);
        let items = stream_items(&folded);
        assert_eq!(button_labels(&items[2]), [json!("Continue")]);
    }

    #[test]
    fn a_new_prompt_settles_the_mark_so_continue_goes() {
        let mut folded = cut_off_turn();
        folded.start_turn(2);
        let items = stream_items(&folded);
        assert_eq!(button_labels(&items[0]), Vec::<Value>::new());
        assert_eq!(
            folded.ask("carrying-on", json!({"now": "1700000000100"})),
            Value::Null
        );
    }

    #[test]
    fn a_lost_conversation_turns_the_mark_red_and_adds_a_banner_with_continue_and_start_fresh() {
        let mut folded = cut_off_turn();
        folded.fold(
            "session-lost",
            json!({"reason": "it couldn't be resumed: no such session"}),
        );
        session_started(&mut folded);
        let items = stream_items(&folded);
        assert_eq!(items[1]["tone"], "bad");
        assert!(
            items[1]["label"]
                .as_str()
                .unwrap()
                .starts_with("✕ Claude restarted")
        );
        let banner = items[0]["body"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(banner["_tag"], "banner");
        assert_eq!(banner["primary"]["label"], "Continue");
        assert_eq!(banner["actions"][0]["label"], "Start fresh");
        let offer = folded.ask("carrying-on", json!({"now": "1700000000100"}));
        assert_eq!(offer["byItself"], false);
        let prompt = offer["prompt"].as_str().unwrap();
        assert!(prompt.contains("You were asked: “fix it”."));
        assert!(prompt.contains("The last thing you said was: “Splitting it up.”"));
        assert!(prompt.ends_with("Carry on from there."));
        folded.fold("carry-on-dismissed", json!({"turn": 1}));
        let items = stream_items(&folded);
        assert_eq!(button_labels(&items[0]), Vec::<Value>::new());
        assert!(
            items[0]["body"]
                .as_array()
                .unwrap()
                .iter()
                .all(|block| block["_tag"] != "banner")
        );
    }

    #[test]
    fn an_adapter_that_failed_after_a_restart_shows_the_banner_too() {
        let mut folded = cut_off_turn();
        folded.fold(
            "session-failed",
            json!({"provider": "claude", "fallback": false, "reason": "exit 1"}),
        );
        let items = stream_items(&folded);
        let banner = items[0]["body"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(banner["title"], "Claude couldn't start again");
        assert_eq!(banner["output"], "exit 1");
    }

    #[test]
    fn the_restart_banner_names_the_provider_the_terminal_runs() {
        let mut folded = cut_off_turn();
        listed(
            &mut folded,
            &[("claude", "Codex"), ("fixture-b", "Fixture B")],
            "claude",
        );
        folded.fold(
            "session-failed",
            json!({"provider": "claude", "fallback": false, "reason": "exit 1"}),
        );
        let items = stream_items(&folded);
        let banner = items[0]["body"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(banner["title"], "Codex couldn't start again");
        assert!(
            banner["detail"]
                .as_str()
                .unwrap()
                .starts_with("The Codex adapter")
        );
    }

    #[test]
    fn a_failure_with_no_restart_waiting_marks_nothing() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.fold(
            "turn-finished",
            json!({"turn": 1, "stopReason": "end_turn", "durationMs": "900"}),
        );
        folded.fold(
            "session-failed",
            json!({"provider": "claude", "fallback": false, "reason": "exit 1"}),
        );
        let items = stream_items(&folded);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1]["title"], "claude couldn't start: exit 1");
    }

    #[test]
    fn a_session_that_couldnt_start_says_so_with_retry_until_one_starts() {
        let mut folded = folded();
        folded.fold(
            "session-failed",
            json!({"provider": "fixture-b", "fallback": false, "reason": "no such program",
                   "name": "Fixture B"}),
        );
        let items = stream_items(&folded);
        assert_eq!(items.len(), 1);
        let line = &items[0];
        assert_eq!(line["title"], "Fixture B couldn't start: no such program");
        assert_eq!(line["tone"], "bad");
        assert_eq!(button_labels(line), [json!("Retry")]);
        assert_eq!(line["buttons"][0]["does"]["request"], "retry-start");
        session_started(&mut folded);
        assert!(stream_items(&folded).is_empty());
    }

    #[test]
    fn choosing_another_provider_drops_the_line_about_the_one_that_couldnt_start() {
        let mut folded = folded();
        folded.fold(
            "session-failed",
            json!({"provider": "fixture-b", "fallback": false, "reason": "no such program",
                   "name": "Fixture B"}),
        );
        assert_eq!(stream_items(&folded).len(), 1);
        folded.fold("provider-chosen", json!({"provider": "claude"}));
        assert!(stream_items(&folded).is_empty());
    }

    #[test]
    fn an_idle_session_says_where_it_runs() {
        let mut folded = folded();
        folded.fold(
            "session-started",
            json!({"provider": "ds9", "sessionId": "s1", "cwd": "/repo",
                   "agentVersion": "1", "adapterVersion": null, "mode": null, "modes": [],
                   "steering": false, "options": [], "place": "sandbox ds9-x, cloud"}),
        );
        assert_eq!(
            folded.ask("current-session", json!({}))["place"],
            "sandbox ds9-x, cloud"
        );
        let now = standing(&folded);
        assert_eq!(now["label"], "Idle");
        assert_eq!(now["doing"], "sandbox ds9-x, cloud");
    }

    #[test]
    fn prompts_queued_behind_a_cut_off_turn_survive_the_restart_for_the_new_session() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.fold("prompt-queued", json!({"text": "and the changelog"}));
        assert_eq!(folded.ask("queued-prompts", json!({})), json!([]));
        restart(&mut folded, 1, "it was reloaded");
        assert_eq!(
            folded.ask("queued-prompts", json!({})),
            json!(["and the changelog"])
        );
        session_started(&mut folded);
        assert_eq!(folded.state.queued, ["and the changelog"]);
        assert_eq!(folded.ask("queued-prompts", json!({})), json!([]));
        folded.start_turn(2);
        assert!(folded.state.queued.is_empty());
    }

    #[test]
    fn a_session_started_without_a_restart_still_drops_what_was_queued() {
        let mut folded = folded();
        session_started(&mut folded);
        folded.start_turn(1);
        folded.fold("prompt-queued", json!({"text": "and the changelog"}));
        session_started(&mut folded);
        assert!(folded.state.queued.is_empty());
    }

    fn live(folded: &mut Folded<Agent>, strm: &str) {
        folded.fold(
            "session-live",
            json!({"strm": strm, "provider": "claude", "cwd": "/work/mozaic",
                   "panel": "mozaic", "workspace": "Build"}),
        );
    }

    fn down(folded: &mut Folded<Agent>, strm: &str, how: &str, reason: &str) {
        folded.fold(
            "session-down",
            json!({"strm": strm, "how": how, "reason": reason}),
        );
    }

    fn sessions(folded: &Folded<Agent>) -> Vec<Value> {
        folded
            .ask("sessions", json!({}))
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    fn states(rows: &[Value]) -> Vec<(String, String)> {
        rows.iter()
            .map(|row| {
                (
                    row["strm"].as_str().unwrap_or_default().to_owned(),
                    row["state"].as_str().unwrap_or_default().to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn a_session_is_live_until_it_goes_down_and_then_says_how_and_why() {
        let mut folded = account();
        folded.fold(
            "provider-ready",
            json!({"provider": {
                "provider": "claude", "name": "Claude", "program": "node", "args": [],
                "env": [], "agentVersion": "2.1.308", "adapterVersion": null, "adapter": null,
                "meta": null, "signIn": null, "startMode": null, "fallback": false,
                "folder": null, "place": "sandbox ds9-x, cloud",
            }}),
        );
        live(&mut folded, "terminal:1");
        let rows = sessions(&folded);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["state"], "live");
        assert_eq!(rows[0]["providerName"], "Claude");
        assert_eq!(rows[0]["place"], "sandbox ds9-x, cloud");
        assert_eq!(rows[0]["panel"], "mozaic");
        assert_eq!(rows[0]["workspace"], "Build");
        assert_eq!(rows[0]["reason"], Value::Null);
        let started = rows[0]["since"].clone();
        down(
            &mut folded,
            "terminal:1",
            "failed",
            "the process exited with 1",
        );
        let rows = sessions(&folded);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["state"], "failed");
        assert_eq!(rows[0]["reason"], "the process exited with 1");
        assert_ne!(rows[0]["since"], started);
        live(&mut folded, "terminal:1");
        assert_eq!(
            states(&sessions(&folded)),
            [("terminal:1".into(), "live".into())]
        );
        down(&mut folded, "terminal:1", "stopped", "");
        assert_eq!(sessions(&folded)[0]["state"], "stopped");
        assert_eq!(sessions(&folded)[0]["reason"], Value::Null);
    }

    #[test]
    fn the_newest_change_comes_first_and_an_unknown_provider_is_named_by_its_id() {
        let mut folded = account();
        live(&mut folded, "terminal:1");
        live(&mut folded, "terminal:2");
        live(&mut folded, "terminal:3");
        down(&mut folded, "terminal:1", "ended", "it ended");
        assert_eq!(
            states(&sessions(&folded)),
            [
                ("terminal:1".into(), "ended".into()),
                ("terminal:3".into(), "live".into()),
                ("terminal:2".into(), "live".into()),
            ]
        );
        assert_eq!(sessions(&folded)[0]["providerName"], "claude");
    }

    #[test]
    fn a_log_from_before_sessions_were_listed_lists_none_and_a_stray_down_invents_none() {
        let mut folded = account();
        folded.fold("automatic-picked", json!({"provider": "claude"}));
        assert_eq!(sessions(&folded), Vec::<Value>::new());
        down(&mut folded, "terminal:9", "ended", "it ended");
        assert_eq!(sessions(&folded), Vec::<Value>::new());
    }

    #[test]
    fn many_sessions_starting_and_ending_leave_the_list_within_its_cap_keeping_the_newest() {
        let mut folded = account();
        let total = crate::roster::KEPT + 150;
        for index in 0..total {
            let strm = format!("terminal:{index}");
            live(&mut folded, &strm);
            down(&mut folded, &strm, "ended", "it ended");
        }
        let rows = sessions(&folded);
        assert_eq!(rows.len(), crate::roster::KEPT);
        assert_eq!(rows[0]["strm"], format!("terminal:{}", total - 1));
        assert_eq!(
            rows[rows.len() - 1]["strm"],
            format!("terminal:{}", total - crate::roster::KEPT)
        );
        assert!(rows.iter().all(|row| row["state"] == "ended"));
    }

    #[test]
    fn a_full_list_drops_the_oldest_session_that_isnt_live_and_never_a_live_one() {
        let mut folded = account();
        live(&mut folded, "terminal:live");
        for index in 0..crate::roster::KEPT {
            let strm = format!("terminal:{index}");
            live(&mut folded, &strm);
            down(&mut folded, &strm, "ended", "it ended");
        }
        let rows = sessions(&folded);
        assert_eq!(rows.len(), crate::roster::KEPT);
        assert!(rows.iter().any(|row| row["strm"] == "terminal:live"));
        assert!(rows.iter().all(|row| row["strm"] != "terminal:0"));
    }

    fn agent_listed(terminal: &str, name: &str, here: bool, state: &str) -> Value {
        json!({"terminal": terminal, "name": name, "folder": format!("/work/{name}"),
               "workspace": if here { "w:m" } else { "w:jis" },
               "workspaceName": if here { "Mozaic" } else { "JIS" },
               "here": here, "state": state})
    }

    fn send_opened(folded: &mut Folded<Agent>) {
        folded.fold(
            "send-opened",
            json!({"excerpt": {"path": "", "firstLine": null, "lastLine": null, "text": null,
                               "source": "Claude's answer in mozaic"},
                   "origin": "t:mozaic",
                   "agents": [agent_listed("t:mozaic", "mozaic", true, "Idle"),
                              agent_listed("t:explorer", "explorer", true, "Working"),
                              agent_listed("t:finance", "finance-ui", false, "Idle")],
                   "picked": "t:explorer"}),
        );
    }

    #[test]
    fn a_send_card_is_empty_until_it_opens_then_lists_agents_and_keeps_the_pick() {
        let mut folded = folded();
        assert_eq!(folded.ask("send-card-key", json!({})), Value::Null);
        assert_eq!(folded.ask("send-card", json!({}))[0]["value"], "Opening…");
        send_opened(&mut folded);
        assert_eq!(folded.ask("send-card-key", json!({})), json!("send-to"));
        let blocks = folded.ask("send-card", json!({}));
        let here: Vec<&Value> = blocks[1]["picks"]["options"]
            .as_array()
            .unwrap()
            .iter()
            .collect();
        assert_eq!(here.len(), 1);
        assert_eq!(here[0]["value"], "t:explorer");
        assert_eq!(blocks[1]["chosen"], json!(["t:explorer"]));
        folded.fold("send-picked", json!({"terminal": "t:finance"}));
        let blocks = folded.ask("send-card", json!({}));
        assert_eq!(blocks[1]["chosen"], json!([]));
        assert_eq!(blocks[3]["chosen"], json!(["t:finance"]));
        let form = blocks.as_array().unwrap().last().unwrap();
        assert_eq!(form["fields"][0]["input"]["_tag"], "removable");
        assert_eq!(form["fields"][0]["value"], "Claude's answer in mozaic");
        assert_eq!(form["buttons"][0]["label"], "Send to finance-ui");
        folded.fold("send-picked", json!({"terminal": "t:mozaic"}));
        assert_eq!(
            folded.ask("send-card", json!({}))[3]["chosen"],
            json!(["t:finance"])
        );
    }

    #[test]
    fn a_turn_another_claude_started_is_signed_with_its_name_and_owes_an_answer_only_when_asked() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.fold(
            "message-received",
            json!({"turn": 1, "request": "r1", "terminal": "t:mozaic", "name": "mozaic",
                   "reply": true}),
        );
        assert_eq!(folded.last_turn()["sentBy"], "Claude in mozaic");
        let items = stream_items(&folded);
        assert_eq!(items[0]["sign"], "mozaic");
        assert_eq!(items[0]["title"], "fix it");
        assert_eq!(items[0]["about"][0], "from Claude in mozaic");
        assert_eq!(items[0]["menu"], json!([]));
        let owed = folded.ask("answer-due", json!({"turn": 1}));
        assert_eq!(owed["terminal"], "t:mozaic");
        assert_eq!(owed["request"], "r1");
        folded.fold("message-answered", json!({"turn": 1}));
        assert_eq!(folded.ask("answer-due", json!({"turn": 1})), Value::Null);
        folded.start_turn(2);
        folded.fold(
            "message-received",
            json!({"turn": 2, "request": "r2", "terminal": "t:mozaic", "name": "mozaic",
                   "reply": false}),
        );
        assert_eq!(folded.ask("answer-due", json!({"turn": 2})), Value::Null);
        assert_eq!(stream_items(&folded)[1]["sign"], "mozaic");
    }

    #[test]
    fn a_turn_a_thread_started_is_signed_with_who_said_it_and_owes_its_answer_to_the_thread() {
        let mut folded = folded();
        folded.start_turn(1);
        folded.fold(
            "message-received",
            json!({"turn": 1, "request": "thread1", "terminal": "thread:mozaic:file|/a.rs",
                   "name": "Autumn", "reply": true}),
        );
        assert_eq!(folded.last_turn()["sentBy"], "Autumn");
        assert_eq!(stream_items(&folded)[0]["sign"], "Autumn");
        let owed = folded.ask("answer-due", json!({"turn": 1}));
        assert_eq!(owed["terminal"], "thread:mozaic:file|/a.rs");
        assert_eq!(owed["request"], "thread1");
    }

    #[test]
    fn a_turn_you_typed_is_signed_as_you_and_owes_no_answer() {
        let mut folded = folded();
        folded.start_turn(1);
        assert_eq!(folded.last_turn()["sentBy"], Value::Null);
        assert_eq!(stream_items(&folded)[0]["sign"], "@");
        assert_eq!(folded.ask("answer-due", json!({"turn": 1})), Value::Null);
    }

    fn call_send_to(folded: &mut Folded<Agent>, turn: u32, id: &str, done: bool) {
        folded.fold(
            "tool-called",
            json!({"turn": turn, "tool": {
                "id": id, "title": "mcp__mozaic-act__agent_send_to", "kind": "other",
                "status": "pending", "locations": [], "input": null,
                "explanation": "Send to Claude in explorer", "changes": [],
            }}),
        );
        if done {
            folded.fold(
                "tool-updated",
                json!({"turn": turn, "id": id, "title": null, "status": "completed",
                       "input": null, "output": null,
                       "explanation": "Sent to Claude in explorer", "changes": null}),
            );
        }
    }

    #[test]
    fn the_senders_tool_row_gains_who_answered_and_how_long_it_took_once_the_answer_comes() {
        let mut folded = folded();
        folded.start_turn(1);
        call_send_to(&mut folded, 1, "t1", true);
        folded.fold(
            "message-sent",
            json!({"turn": 1, "request": "r1", "asked": "explorer", "terminal": "t:explorer",
                   "name": "explorer", "reply": true}),
        );
        assert_eq!(
            folded.last_turn()["tools"][0]["explanation"],
            "Sent to Claude in explorer"
        );
        folded.fold(
            "answer-heard",
            json!({"request": "r1", "name": "explorer", "tookMs": "130000"}),
        );
        assert_eq!(
            folded.last_turn()["tools"][0]["explanation"],
            "Sent to Claude in explorer · explorer answered · 2m 10s"
        );
        folded.fold(
            "answer-heard",
            json!({"request": "r1", "name": "explorer", "tookMs": "5000"}),
        );
        assert_eq!(
            folded.last_turn()["tools"][0]["explanation"],
            "Sent to Claude in explorer · explorer answered · 2m 10s"
        );
    }

    #[test]
    fn an_answer_for_a_message_nobody_remembers_changes_nothing() {
        let mut folded = folded();
        folded.start_turn(1);
        call_send_to(&mut folded, 1, "t1", true);
        folded.fold(
            "answer-heard",
            json!({"request": "nope", "name": "explorer", "tookMs": "1000"}),
        );
        assert_eq!(
            folded.last_turn()["tools"][0]["explanation"],
            "Sent to Claude in explorer"
        );
    }
}
