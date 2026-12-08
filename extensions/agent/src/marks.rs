use std::collections::HashMap;

use mozaic_wit_json::U64;
use serde::{Deserialize, Serialize};

use crate::mozaic_agent::{CarryOn, Part, Subagent, Tool, Turn};
use crate::restart::{cause, duration};

pub const GAP_MS: u64 = 10 * 60_000;
const KEPT: usize = 20;
const LISTED: usize = 8;
const CUT_AT: usize = 300;

fn cut(text: &str) -> String {
    let text = text.trim();
    match text.char_indices().nth(CUT_AT) {
        Some((at, _)) => format!("{}…", &text[..at]),
        None => text.to_owned(),
    }
}

fn first_line(text: &str) -> &str {
    text.lines().next().unwrap_or(text)
}

fn label(tool: &Tool) -> String {
    let title = first_line(&tool.title);
    match &tool.explanation {
        Some(explanation) if explanation != title => format!("{explanation} (`{title}`)"),
        _ => title.to_owned(),
    }
}

fn unfinished(tool: &Tool) -> bool {
    !matches!(tool.status.as_str(), "completed" | "failed")
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Cut {
    pub label: String,
    pub ms: Option<u64>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Stopped {
    pub title: String,
    pub tools: u32,
    pub last: Option<String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Told {
    pub asked: String,
    pub said: String,
    pub ran: Vec<String>,
    pub running: Vec<Cut>,
    pub subagents: Vec<Stopped>,
    pub took_ms: u64,
}

impl Told {
    pub fn of(
        turn: &Turn,
        subagents: &[&Subagent],
        since: impl Fn(&str) -> Option<u64>,
        at: u64,
    ) -> Self {
        let said = turn.parts.iter().rev().find_map(|part| match part {
            Part::Text { value } if !value.trim().is_empty() => Some(cut(value)),
            _ => None,
        });
        let ran: Vec<String> = turn.tools.iter().map(label).collect();
        let skip = ran.len().saturating_sub(LISTED);
        Told {
            asked: cut(&turn.prompt),
            said: said.unwrap_or_default(),
            ran: ran[skip..].to_vec(),
            running: turn
                .tools
                .iter()
                .filter(|tool| unfinished(tool))
                .take(LISTED)
                .map(|tool| Cut {
                    label: label(tool),
                    ms: since(&tool.id).map(|began| at.saturating_sub(began)),
                })
                .collect(),
            subagents: subagents
                .iter()
                .take(LISTED)
                .map(|subagent| Stopped {
                    title: subagent.title.clone(),
                    tools: subagent.tools,
                    last: subagent.last_tool.clone(),
                })
                .collect(),
            took_ms: at.saturating_sub(turn.started_at.0),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ask {
    Gap,
    Again,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Failure {
    Lost(String),
    Adapter(String),
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Mark {
    pub turn: u32,
    pub at: u64,
    pub reason: String,
    pub when: String,
    pub told: Told,
    pub ask: Option<Ask>,
    #[serde(default)]
    pub planned: Option<u64>,
    #[serde(default)]
    pub cancelled: bool,
    #[serde(default)]
    pub failure: Option<Failure>,
    #[serde(default)]
    pub settled: bool,
}

fn counted(count: u32, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn joined(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [only] => only.clone(),
        [first, last] => format!("{first} and {last}"),
        [init @ .., last] => format!("{}, and {last}", init.join(", ")),
    }
}

fn stopped_text(subagent: &Stopped) -> String {
    let after = counted(subagent.tools, "tool call", "tool calls");
    match &subagent.last {
        Some(last) => format!("“{}” after {after} (last: `{last}`)", subagent.title),
        None => format!("“{}” after {after}", subagent.title),
    }
}

impl Mark {
    pub fn by_itself(&self, now: u64) -> bool {
        self.ask.is_none()
            && !self.cancelled
            && self.failure.is_none()
            && now.saturating_sub(self.at) <= GAP_MS
    }

    pub fn counting(&self) -> Option<u64> {
        self.planned
            .filter(|_| !self.settled && !self.cancelled && self.failure.is_none())
    }

    pub fn prompt(&self) -> String {
        let cause = cause(&self.reason);
        let lost = matches!(self.failure, Some(Failure::Lost(_)));
        let mut parts = vec![format!(
            "Your session was restarted at {} because {}, which cut off your last turn before it finished.{}",
            self.when,
            cause.told,
            if lost {
                " Your earlier conversation couldn't be resumed, so you start without it."
            } else {
                ""
            }
        )];
        if lost {
            let mut remembered = format!("You were asked: “{}”.", self.told.asked);
            if !self.told.said.is_empty() {
                remembered.push_str(&format!(
                    " The last thing you said was: “{}”.",
                    self.told.said
                ));
            }
            if !self.told.ran.is_empty() {
                remembered.push_str(&format!(
                    " In that turn you had already: {}.",
                    self.told.ran.join("; ")
                ));
            }
            parts.push(remembered);
        }
        for cut in &self.told.running {
            parts.push(match cut.ms {
                Some(ms) => format!(
                    "{} was stopped after {}, so it didn't finish.",
                    cut.label,
                    duration(ms)
                ),
                None => format!("{} was stopped, so it didn't finish.", cut.label),
            });
        }
        if !self.told.subagents.is_empty() {
            let listed: Vec<String> = self.told.subagents.iter().map(stopped_text).collect();
            let some = if listed.len() == 1 {
                "Your subagent was"
            } else {
                "Your subagents were"
            };
            parts.push(format!(
                "{some} stopped too: {}. Their edits so far are on disk. Start again the ones you still need.",
                joined(&listed)
            ));
        }
        parts.push(
            if lost {
                "Carry on from there."
            } else {
                "Carry on where you left off."
            }
            .to_owned(),
        );
        parts.join("\n\n")
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Restarts {
    marks: Vec<Mark>,
    carrying: Option<u32>,
    carried: HashMap<u32, u32>,
    awaiting: bool,
    keep: bool,
}

impl Restarts {
    pub fn restarted(&mut self, at: u64, heard: u64, mark: Mark) {
        let again = self.carried.contains_key(&mark.turn);
        let quiet = at.saturating_sub(heard) > GAP_MS;
        let ask = if again {
            Some(Ask::Again)
        } else if quiet {
            Some(Ask::Gap)
        } else {
            None
        };
        self.marks.push(Mark { ask, ..mark });
        if self.marks.len() > KEPT {
            self.marks.remove(0);
        }
        self.awaiting = true;
        self.keep = true;
    }

    fn mark(&mut self, turn: u32) -> Option<&mut Mark> {
        self.marks.iter_mut().rev().find(|mark| mark.turn == turn)
    }

    pub fn planned(&mut self, turn: u32, at: u64) {
        if let Some(mark) = self.mark(turn) {
            mark.planned = Some(at);
            mark.cancelled = false;
        }
    }

    pub fn cancelled(&mut self, turn: u32) {
        if let Some(mark) = self.mark(turn) {
            mark.cancelled = true;
            mark.planned = None;
        }
    }

    pub fn sent(&mut self, turn: u32) {
        if let Some(mark) = self.mark(turn) {
            mark.settled = true;
            self.carrying = Some(turn);
        }
    }

    pub fn dismissed(&mut self, turn: u32) {
        if let Some(mark) = self.mark(turn) {
            mark.settled = true;
        }
    }

    pub fn turn_started(&mut self, turn: u32) {
        match self.carrying.take() {
            Some(cut) => {
                self.carried.insert(turn, cut);
                if self.carried.len() > KEPT {
                    let oldest = self.carried.keys().min().copied();
                    oldest.and_then(|oldest| self.carried.remove(&oldest));
                }
            }
            None => {
                for mark in self.marks.iter_mut().filter(|mark| mark.turn < turn) {
                    mark.settled = true;
                }
            }
        }
    }

    pub fn lost(&mut self, reason: String) {
        self.fail(Failure::Lost(reason));
    }

    pub fn failed(&mut self, reason: String) -> bool {
        self.fail(Failure::Adapter(reason))
    }

    fn fail(&mut self, failure: Failure) -> bool {
        if !self.awaiting {
            return false;
        }
        let Some(mark) = self.marks.last_mut().filter(|mark| !mark.settled) else {
            return false;
        };
        mark.failure = Some(failure);
        true
    }

    pub fn session_started(&mut self) -> bool {
        self.awaiting = false;
        std::mem::take(&mut self.keep)
    }

    pub fn keeping(&self) -> bool {
        self.keep
    }

    pub fn of(&self, turn: u32) -> Option<&Mark> {
        self.marks.iter().rev().find(|mark| mark.turn == turn)
    }

    pub fn carried_from(&self, turn: u32) -> Option<&Mark> {
        self.of(*self.carried.get(&turn)?)
    }

    pub fn unsettled(&self) -> Option<&Mark> {
        self.marks.last().filter(|mark| !mark.settled)
    }

    pub fn countdown(&self) -> Option<(String, u64)> {
        let mark = self.unsettled()?;
        Some((cause(&mark.reason).said, mark.counting()?))
    }

    pub fn offer(&self, now: u64) -> Option<CarryOn> {
        let mark = self.unsettled()?;
        Some(CarryOn {
            turn: mark.turn,
            prompt: mark.prompt(),
            by_itself: mark.by_itself(now),
            send_at: mark.counting().map(U64),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(turn: u32) -> Mark {
        Mark {
            turn,
            at: 1_000,
            reason: "it was reloaded".to_owned(),
            when: "10:42am".to_owned(),
            told: Told::default(),
            ask: None,
            planned: None,
            cancelled: false,
            failure: None,
            settled: false,
        }
    }

    #[test]
    fn a_restart_after_ten_quiet_minutes_asks_instead_of_carrying_on_by_itself() {
        let mut restarts = Restarts::default();
        restarts.restarted(GAP_MS + 2_000, 1_000, mark(1));
        let offer = restarts.offer(GAP_MS + 2_000).unwrap();
        assert!(!offer.by_itself);
        let mut restarts = Restarts::default();
        restarts.restarted(GAP_MS + 1_000, 1_000, mark(1));
        assert!(restarts.offer(1_000).unwrap().by_itself);
    }

    #[test]
    fn a_planned_carry_on_is_not_by_itself_once_its_mark_is_older_than_ten_minutes() {
        let mut restarts = Restarts::default();
        restarts.restarted(1_000, 1_000, mark(1));
        assert!(restarts.offer(1_000 + GAP_MS).unwrap().by_itself);
        assert!(!restarts.offer(1_001 + GAP_MS).unwrap().by_itself);
    }

    #[test]
    fn times_read_in_seconds_minutes_and_hours() {
        assert_eq!(duration(42_000), "42s");
        assert_eq!(duration(63_000), "1m 03s");
        assert_eq!(duration(3_720_000), "1h 02m");
    }

    #[test]
    fn subagents_join_into_a_list_the_way_a_person_says_it() {
        let names = ["a", "b", "c"].map(String::from);
        assert_eq!(joined(&names[..1]), "a");
        assert_eq!(joined(&names[..2]), "a and b");
        assert_eq!(joined(&names), "a, b, and c");
    }
}
