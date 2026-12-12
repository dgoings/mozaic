use std::time::Duration;

use mozaic_ui::{
    Action, Badge, BarItem, Block, Grouping, ListEntry, Listing, Popover, Row, RunState, Tone,
};
use mozaic_wit_json::U64;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mozaic_agent::{
    CommandFinished, CommandStarted, PACKAGE, Subagent, SubagentState, Turn, TurnStatus,
};
use crate::stream::subagent_note;

const QUERY: &str = "running";
const SUBAGENTS: &str = "Subagents";
const COMMANDS: &str = "Commands";
const FOOT: &str = "Done and failed items stay until this turn ends.";
const STOPPED_BY_YOU: [i32; 2] = [130, 143];
const INTERRUPT: &str = "\u{3}";
const MARKS: usize = 10;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Ran {
    started: CommandStarted,
    ended: Option<CommandFinished>,
}

impl Ran {
    pub fn started(started: CommandStarted) -> Ran {
        Ran {
            started,
            ended: None,
        }
    }

    pub fn running(&self) -> bool {
        self.ended.is_none()
    }

    pub fn block(&self) -> U64 {
        self.started.block
    }

    pub fn finish(&mut self, finished: CommandFinished) {
        self.ended = Some(finished);
    }

    pub fn turn(&self) -> u32 {
        self.started.turn
    }

    pub fn command(&self) -> &CommandStarted {
        &self.started
    }

    fn state(&self) -> RunState {
        match &self.ended {
            None => RunState::Working,
            Some(ended) => match ended.exit_code {
                Some(0) => RunState::Done,
                Some(code) if STOPPED_BY_YOU.contains(&code) => RunState::Cancelled,
                Some(_) => RunState::Failed,
                None => RunState::Stopped,
            },
        }
    }
}

pub struct Shown<'a> {
    pub folder: Option<&'a str>,
    pub subagents: Vec<&'a Subagent>,
    pub commands: Vec<&'a Ran>,
}

impl<'a> Shown<'a> {
    pub fn of(live: &[&'a Turn], ran: &'a [Ran], running: impl Fn(u32) -> bool) -> Shown<'a> {
        let subagents = live
            .iter()
            .flat_map(|turn| {
                let open = turn.status == TurnStatus::Running;
                turn.subagents
                    .iter()
                    .filter(move |subagent| open || working(subagent.state))
            })
            .collect();
        let commands = ran
            .iter()
            .filter(|each| each.running() || running(each.turn()))
            .collect();
        Shown {
            folder: live.last().map(|turn| folder_of(&turn.cwd)),
            subagents,
            commands,
        }
    }

    fn states(&self) -> impl Iterator<Item = RunState> + '_ {
        self.subagents
            .iter()
            .map(|subagent| subagent_state(subagent))
            .chain(self.commands.iter().map(|ran| ran.state()))
    }

    fn label(&self) -> String {
        match self.folder {
            Some(folder) => format!("Running in {folder}"),
            None => "Running".to_owned(),
        }
    }

    fn tally(&self) -> Vec<String> {
        let mut counts = [0usize; 4];
        for state in self.states() {
            let at = match state {
                RunState::Working | RunState::Waiting => 0,
                RunState::Done => 1,
                RunState::Failed => 2,
                RunState::Idle | RunState::Stopped | RunState::Cancelled => 3,
            };
            counts[at] += 1;
        }
        counts
            .iter()
            .zip(["running", "done", "failed", "stopped"])
            .filter(|(count, _)| **count > 0)
            .map(|(count, said)| format!("{count} {said}"))
            .collect()
    }

    pub fn chip(&self) -> Option<BarItem> {
        let tally = self.tally();
        let text = tally.first()?.clone();
        Some(BarItem {
            key: QUERY.to_owned(),
            block: Block::Popover(Popover {
                text,
                marks: self.states().take(MARKS).collect(),
                label: Some(self.label()),
                detail: Some(tally.join(" · ")),
                query: QUERY.to_owned(),
            }),
        })
    }

    pub fn blocks(&self) -> Vec<Block> {
        let entries: Vec<ListEntry> = self
            .subagents
            .iter()
            .map(|subagent| subagent_entry(subagent))
            .chain(self.commands.iter().map(|ran| command_entry(ran)))
            .collect();
        if entries.is_empty() {
            return Vec::new();
        }
        vec![
            Block::Listing(Listing {
                entries,
                grouping: Grouping::ByGroup,
                fold_in_front: false,
                empty: None,
                reorder: None,
                stacked: None,
            }),
            Block::Text {
                value: FOOT.to_owned(),
            },
        ]
    }
}

fn working(state: SubagentState) -> bool {
    matches!(state, SubagentState::Running | SubagentState::Waiting)
}

fn folder_of(cwd: &str) -> &str {
    cwd.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(cwd)
}

fn subagent_state(subagent: &Subagent) -> RunState {
    match subagent.state {
        SubagentState::Running => RunState::Working,
        SubagentState::Waiting => RunState::Waiting,
        SubagentState::Done => RunState::Done,
        SubagentState::Failed => RunState::Failed,
        SubagentState::Stopped if subagent.reason.is_none() => RunState::Cancelled,
        SubagentState::Stopped => RunState::Stopped,
        SubagentState::Unknown => RunState::Idle,
    }
}

fn badge(state: RunState) -> Option<Badge> {
    let (text, tone) = match state {
        RunState::Working => return None,
        RunState::Waiting => ("waiting on you", Tone::Warn),
        RunState::Done => ("done", Tone::Ok),
        RunState::Failed => ("failed", Tone::Bad),
        RunState::Stopped => ("stopped", Tone::Warn),
        RunState::Cancelled => ("stopped", Tone::Idle),
        RunState::Idle => ("ended", Tone::Idle),
    };
    Some(Badge {
        text: text.to_owned(),
        tone: Some(tone),
        color: None,
    })
}

fn entry(row: Row, state: RunState, stop: Option<Action>, group: &str) -> ListEntry {
    ListEntry {
        row,
        actions: stop.into_iter().collect(),
        key: None,
        glyph: None,
        color: None,
        current: false,
        open: None,
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: None,
        controls: Vec::new(),
        badges: badge(state).into_iter().collect(),
        edge: None,
        tags: Vec::new(),
        group: Some(group.to_owned()),
        mark: Some(state),
    }
}

pub fn listed(row: Row, mark: RunState) -> ListEntry {
    ListEntry {
        badges: Vec::new(),
        group: None,
        ..entry(row, mark, None, "")
    }
}

fn subagent_entry(subagent: &Subagent) -> ListEntry {
    let state = subagent_state(subagent);
    let stop = working(subagent.state).then(|| Action {
        label: "Stop".to_owned(),
        request: format!("{PACKAGE}/cancel"),
        payload: json!({}).to_string(),
        strm: Some(subagent.strm.clone()),
        confirm: None,
    });
    let row = Row {
        tone: None,
        label: subagent.title.clone(),
        detail: subagent_note(subagent),
        panel: None,
        at: None,
    };
    entry(row, state, stop, SUBAGENTS)
}

fn command_entry(ran: &Ran) -> ListEntry {
    let state = ran.state();
    let command = &ran.started;
    let stop = ran.running().then(|| Action {
        label: "Stop".to_owned(),
        request: format!("{}/send-input", mozaic_terminal::PACKAGE),
        payload: json!({ "text": INTERRUPT, "paste": false }).to_string(),
        strm: Some(command.terminal.clone()),
        confirm: Some(format!(
            "Stop `{}`? This presses ⌃C in its terminal.",
            command.command
        )),
    });
    let detail = match &ran.ended {
        None => "ran with terminal_run".to_owned(),
        Some(ended) => {
            let after = mozaic_quote::took(Duration::from_millis(ended.duration_ms.0));
            match ended.exit_code {
                Some(code) => format!("exit {code} after {after}"),
                None => format!("ended after {after}"),
            }
        }
    };
    let row = Row {
        tone: None,
        label: command.command.clone(),
        detail: Some(detail),
        panel: Some(command.terminal.clone()),
        at: None,
    };
    entry(row, state, stop, COMMANDS)
}
