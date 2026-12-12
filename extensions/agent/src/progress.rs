use mozaic_ui::{Block, Grouping, Listing, Progress, Row, RunState};
use mozaic_wit_json::U64;
use serde::{Deserialize, Serialize};

use crate::mozaic_agent::{
    MidWork, PlanEntry, PlanStatus, Session, Subagent, SubagentState, Turn, TurnStatus,
};
use crate::running::listed;
use crate::stream::waits;

const PLAN: &str = "plan";
const QUIET_AFTER: &str = "no-activity-after";
const ASKED_CUT: usize = 80;
const SECOND_MS: u64 = 1000;
const STOPPED: &str = "Stopped, resumes when you type";

#[derive(Default, Serialize, Deserialize)]
pub struct Pulse {
    heard: u64,
    writing: bool,
    afoot: Vec<(String, String)>,
    plan: Vec<PlanEntry>,
    #[serde(default)]
    since: Vec<(String, u64)>,
}

fn finished(status: &str) -> bool {
    matches!(status, "completed" | "failed")
}

impl Pulse {
    pub fn began(&mut self, at: u64) {
        self.heard = at;
        self.writing = false;
        self.afoot.clear();
        self.plan.clear();
        self.since.clear();
    }

    pub fn ended(&mut self) {
        self.afoot.clear();
        self.since.clear();
    }

    pub fn last_heard(&self) -> u64 {
        self.heard
    }

    pub fn running_since(&self, id: &str) -> Option<u64> {
        self.since
            .iter()
            .find_map(|(held, at)| (held == id).then_some(*at))
    }

    pub fn heard(&mut self, at: u64) {
        self.heard = at;
    }

    pub fn wrote(&mut self, at: u64) {
        self.heard = at;
        self.writing = true;
    }

    pub fn thought(&mut self, at: u64) {
        self.heard = at;
        self.writing = false;
    }

    pub fn called(&mut self, id: &str, label: &str, status: &str, at: u64) {
        self.thought(at);
        self.afoot.retain(|(held, _)| held != id);
        self.since.retain(|(held, _)| held != id);
        if !finished(status) {
            self.afoot.push((id.to_owned(), label.to_owned()));
            self.since.push((id.to_owned(), at));
        }
    }

    pub fn updated(&mut self, id: &str, label: Option<&str>, status: Option<&str>, at: u64) {
        self.heard = at;
        if status.is_some_and(finished) {
            self.afoot.retain(|(held, _)| held != id);
            self.since.retain(|(held, _)| held != id);
        } else if let (Some(label), Some((_, held))) =
            (label, self.afoot.iter_mut().find(|(held, _)| held == id))
        {
            *held = label.to_owned();
        }
    }

    pub fn planned(&mut self, entries: Vec<PlanEntry>, at: u64) {
        self.heard = at;
        self.plan = entries;
    }

    fn step(&self) -> Option<String> {
        let total = self.plan.len();
        if total == 0 {
            return None;
        }
        let current = self
            .plan
            .iter()
            .position(|entry| entry.status == PlanStatus::InProgress)
            .or_else(|| {
                self.plan
                    .iter()
                    .position(|entry| entry.status == PlanStatus::Pending)
            });
        Some(match current {
            Some(at) => format!("Step {} of {total}: {}", at + 1, self.plan[at].content),
            None if total == 1 => "Its step is done".to_owned(),
            None => format!("All {total} steps done"),
        })
    }

    pub fn blocks(&self) -> Vec<Block> {
        if self.plan.is_empty() {
            return Vec::new();
        }
        let entries = self
            .plan
            .iter()
            .map(|step| {
                let mark = match step.status {
                    PlanStatus::Completed => RunState::Done,
                    PlanStatus::InProgress => RunState::Working,
                    PlanStatus::Pending => RunState::Idle,
                };
                let row = Row {
                    tone: None,
                    label: step.content.clone(),
                    detail: None,
                    panel: None,
                    at: None,
                };
                listed(row, mark)
            })
            .collect();
        vec![Block::Listing(Listing {
            entries,
            grouping: Grouping::AsGiven,
            fold_in_front: false,
            empty: None,
            reorder: None,
            stacked: None,
        })]
    }
}

fn working(state: SubagentState) -> bool {
    matches!(state, SubagentState::Running | SubagentState::Waiting)
}

fn cut(text: &str) -> String {
    let line = text.lines().next().unwrap_or(text);
    match line.char_indices().nth(ASKED_CUT) {
        Some((at, _)) => format!("{}…", &line[..at]),
        None => line.to_owned(),
    }
}

fn counted(count: usize) -> String {
    match count {
        1 => "1 subagent working".to_owned(),
        count => format!("{count} subagents working"),
    }
}

pub struct Standing<'a> {
    pub session: Option<&'a Session>,
    pub live: Vec<&'a Turn>,
    pub last: Option<&'a Turn>,
    pub pulse: &'a Pulse,
    pub countdown: Option<(String, u64)>,
    pub stopped: bool,
}

fn progress(state: RunState, label: &str) -> Progress {
    Progress {
        state,
        label: label.to_owned(),
        reason: None,
        since: None,
        doing: None,
        heard: None,
        quiet_after: None,
        step: None,
        plan: None,
        counts_to: None,
        agent_name: None,
    }
}

impl Standing<'_> {
    fn asked(&self) -> Option<String> {
        self.live
            .iter()
            .filter(|turn| turn.status == TurnStatus::Running)
            .find_map(|turn| {
                turn.asking
                    .first()
                    .map(|ask| ask.title.clone())
                    .or_else(|| {
                        turn.questions
                            .iter()
                            .find(|asked| asked.answer.is_none())
                            .map(|asked| asked.question.text.clone())
                    })
            })
            .map(|text| cut(&text))
    }

    fn subagents(&self) -> impl Iterator<Item = &Subagent> {
        self.live
            .iter()
            .flat_map(|turn| turn.subagents.iter())
            .filter(|subagent| working(subagent.state))
    }

    fn since(&self) -> Option<u64> {
        let turn = self
            .live
            .iter()
            .filter(|turn| turn.status == TurnStatus::Running)
            .map(|turn| turn.started_at.0)
            .min();
        turn.or_else(|| self.subagents().map(|subagent| subagent.started_at.0).min())
    }

    fn doing(&self) -> String {
        if let Some((_, label)) = self.pulse.afoot.last() {
            return label.clone();
        }
        let helping = self.subagents().count();
        if helping > 0 && !self.pulse.writing {
            return counted(helping);
        }
        if self.pulse.writing {
            "Writing"
        } else {
            "Thinking"
        }
        .to_owned()
    }

    pub fn mid_work(&self) -> Option<MidWork> {
        let session = self.session?;
        if session.ended.is_some() || self.stopped {
            return None;
        }
        let turn_running = self
            .live
            .iter()
            .any(|turn| turn.status == TurnStatus::Running);
        let subagents = u32::try_from(self.subagents().count()).unwrap_or(u32::MAX);
        let mid_work = MidWork {
            tool: turn_running
                .then(|| self.pulse.afoot.last().map(|(_, label)| label.clone()))
                .flatten(),
            subagents,
            asking: self.asked(),
            carrying_on: !turn_running && subagents == 0 && self.countdown.is_some(),
        };
        let holds = mid_work.tool.is_some()
            || mid_work.subagents > 0
            || mid_work.asking.is_some()
            || mid_work.carrying_on;
        holds.then_some(mid_work)
    }

    pub fn progress(&self) -> Option<Progress> {
        let session = self.session?;
        if let Some(reason) = &session.ended {
            return Some(Progress {
                reason: Some(reason.clone()),
                ..progress(RunState::Stopped, "Stopped")
            });
        }
        if self.stopped {
            return Some(Progress {
                doing: session.place.clone(),
                ..progress(RunState::Idle, STOPPED)
            });
        }
        let running = self
            .live
            .iter()
            .any(|turn| turn.status == TurnStatus::Running)
            || self.subagents().next().is_some();
        if !running {
            if let Some((said, until)) = &self.countdown {
                return Some(Progress {
                    reason: Some(said.clone()),
                    counts_to: Some(U64(*until)),
                    ..progress(RunState::Idle, "Restarted")
                });
            }
            return Some(match self.last {
                Some(last) if last.status == TurnStatus::Interrupted => Progress {
                    reason: last.stop_reason.clone(),
                    ..progress(RunState::Stopped, "Stopped")
                },
                _ => Progress {
                    doing: session.place.clone(),
                    ..progress(RunState::Idle, "Idle")
                },
            });
        }
        let asked = self.asked();
        let waiting = asked.is_some()
            || self
                .subagents()
                .any(|subagent| subagent.state == SubagentState::Waiting)
            || self
                .live
                .iter()
                .any(|turn| turn.status == TurnStatus::Running && waits(turn));
        let (state, label) = if waiting {
            (RunState::Waiting, "Waiting on you")
        } else {
            (RunState::Working, "Working")
        };
        Some(Progress {
            since: self.since().map(U64),
            doing: Some(asked.unwrap_or_else(|| self.doing())),
            heard: (self.pulse.heard > 0).then_some(U64(self.pulse.heard / SECOND_MS * SECOND_MS)),
            quiet_after: Some(QUIET_AFTER.to_owned()),
            step: self.pulse.step(),
            plan: (!self.pulse.plan.is_empty()).then(|| PLAN.to_owned()),
            ..progress(state, label)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(content: &str, status: PlanStatus) -> PlanEntry {
        PlanEntry {
            content: content.to_owned(),
            status,
        }
    }

    #[test]
    fn the_step_is_the_one_in_progress_or_else_the_first_still_to_do() {
        let mut pulse = Pulse::default();
        assert_eq!(pulse.step(), None);
        pulse.planned(
            vec![
                step("Read the config", PlanStatus::Completed),
                step("Run the tests", PlanStatus::InProgress),
                step("Fix what fails", PlanStatus::Pending),
            ],
            1,
        );
        assert_eq!(pulse.step().as_deref(), Some("Step 2 of 3: Run the tests"));
        pulse.planned(
            vec![
                step("Read the config", PlanStatus::Completed),
                step("Run the tests", PlanStatus::Pending),
            ],
            2,
        );
        assert_eq!(pulse.step().as_deref(), Some("Step 2 of 2: Run the tests"));
        pulse.planned(vec![step("Read the config", PlanStatus::Completed)], 3);
        assert_eq!(pulse.step().as_deref(), Some("Its step is done"));
    }

    #[test]
    fn every_kind_of_update_from_claude_moves_the_last_heard_time() {
        let mut pulse = Pulse::default();
        pulse.began(1_000);
        pulse.called("t1", "Read a.rs", "pending", 2_000);
        assert_eq!(pulse.heard, 2_000);
        pulse.updated("t1", None, Some("in_progress"), 3_000);
        assert_eq!(pulse.heard, 3_000);
        pulse.wrote(4_000);
        assert_eq!((pulse.heard, pulse.writing), (4_000, true));
        pulse.thought(5_000);
        assert_eq!((pulse.heard, pulse.writing), (5_000, false));
        pulse.planned(Vec::new(), 6_000);
        assert_eq!(pulse.heard, 6_000);
        pulse.heard(7_000);
        assert_eq!(pulse.heard, 7_000);
    }

    #[test]
    fn the_tool_in_hand_is_the_latest_one_not_yet_finished_under_its_newest_title() {
        let mut pulse = Pulse::default();
        pulse.called("t1", "Read a.rs", "pending", 1);
        pulse.called("t2", "Bash", "pending", 2);
        assert_eq!(
            pulse.afoot.last().map(|(_, title)| title.as_str()),
            Some("Bash")
        );
        pulse.updated("t2", Some("Run the tests"), None, 3);
        assert_eq!(
            pulse.afoot.last().map(|(_, title)| title.as_str()),
            Some("Run the tests")
        );
        pulse.updated("t2", None, Some("completed"), 4);
        assert_eq!(
            pulse.afoot.last().map(|(_, title)| title.as_str()),
            Some("Read a.rs")
        );
        pulse.called("t3", "Read b.rs", "completed", 5);
        assert_eq!(pulse.afoot.len(), 1);
        pulse.ended();
        assert!(pulse.afoot.is_empty());
    }

    #[test]
    fn a_long_question_is_cut_to_its_first_line() {
        assert_eq!(cut("Which one?\nOr that"), "Which one?");
        assert_eq!(cut(&"a".repeat(100)).chars().count(), ASKED_CUT + 1);
    }
}
