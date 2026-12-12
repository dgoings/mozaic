use std::collections::{HashMap, VecDeque};

use mozaic_agent::{QuestionAnswer, QuestionReply};
use mozaic_wit_json::U64;

use crate::mozaic_tune::{Moment, MomentKind};
use crate::words::{
    cap, is_older_reply, marks_of, overlaps, redact, sent_by_an_extension, skill_named, word_set,
};

pub const WORDS_LIMIT: usize = 1500;
pub const BEFORE_LIMIT: usize = 300;
const TERMINALS: usize = 32;
const RECENT_PROMPTS: usize = 50;
const PENDING_ASKS: usize = 8;
const FAILURES_NOTED: u32 = 3;
const FAILURES_MARKING: u32 = 2;
const LONG_OUTPUT: usize = 1500;
const REJECT: &str = "reject";
const SKILL_TOOL: &str = "skill";
const SKILL_OUTPUT_LIMIT: usize = 120;

#[derive(Default)]
struct Flow {
    folder: Option<String>,
    reply: Option<String>,
    last_prompt: Option<String>,
    stopped: bool,
    steered: bool,
    denied: bool,
    failures: u32,
    skill: Option<String>,
    written: usize,
    carry_on: bool,
    asks: VecDeque<(String, String, Vec<String>)>,
}

#[derive(Default)]
pub struct Noticer {
    flows: HashMap<String, Flow>,
    order: VecDeque<String>,
    recent: VecDeque<Vec<String>>,
}

pub struct Said<'a> {
    pub terminal: &'a str,
    pub ts: u64,
    pub turn: u32,
}

impl Said<'_> {
    fn moment(&self, flow: &Flow, kind: MomentKind, words: String) -> Moment {
        Moment {
            kind,
            terminal: self.terminal.to_owned(),
            folder: flow.folder.clone(),
            turn: self.turn,
            at: U64(self.ts),
            words,
            before: None,
            marks: Vec::new(),
        }
    }
}

impl Noticer {
    fn flow(&mut self, terminal: &str) -> &mut Flow {
        if !self.flows.contains_key(terminal) {
            if self.order.len() == TERMINALS
                && let Some(oldest) = self.order.pop_front()
            {
                self.flows.remove(&oldest);
            }
            self.order.push_back(terminal.to_owned());
        }
        self.flows.entry(terminal.to_owned()).or_default()
    }

    pub fn turn_started(
        &mut self,
        said: &Said,
        prompt: &str,
        cwd: &str,
        excerpts: &[Option<String>],
    ) -> Vec<Moment> {
        let words = redact(prompt, WORDS_LIMIT);
        let set = word_set(&words);
        let repeated = self.recent.iter().any(|earlier| overlaps(&set, earlier));
        let flow = self.flow(said.terminal);
        flow.folder = Some(cwd.to_owned());
        let theirs = flow.carry_on || sent_by_an_extension(prompt);
        let mut marks: Vec<String> = marks_of(&words).into_iter().map(str::to_owned).collect();
        for (set, name) in [
            (flow.stopped, "after a stop"),
            (flow.steered, "after steering"),
            (flow.denied, "after a denied approval"),
            (flow.failures >= FAILURES_MARKING, "after failed tools"),
        ] {
            if set {
                marks.push(name.to_owned());
            }
        }
        if repeated && !theirs {
            marks.push("repeats an earlier prompt".to_owned());
        }
        let mut moment = said.moment(flow, MomentKind::Prompt, words.clone());
        moment.before = flow
            .reply
            .as_deref()
            .map(|reply| redact(reply, BEFORE_LIMIT));
        if theirs {
            moment.kind = MomentKind::SentForYou;
            moment.words = "(a prompt an extension sent for you)".to_owned();
            moment.before = None;
        } else {
            moment.marks = marks;
        }
        let mut moments = vec![moment];
        if !theirs
            && let Some(source) = excerpts
                .iter()
                .flatten()
                .find(|source| is_older_reply(source, flow.last_prompt.as_deref()))
        {
            moments.push(said.moment(
                flow,
                MomentKind::OlderReply,
                format!(
                    "sent an excerpt from an earlier reply: {}",
                    cap(source, SKILL_OUTPUT_LIMIT)
                ),
            ));
        }
        flow.last_prompt = Some(prompt.to_owned());
        flow.stopped = false;
        flow.steered = false;
        flow.denied = false;
        flow.failures = 0;
        flow.carry_on = false;
        flow.skill = skill_named(prompt);
        flow.written = 0;
        if !theirs {
            self.recent.push_back(set);
            if self.recent.len() > RECENT_PROMPTS {
                self.recent.pop_front();
            }
        }
        moments
    }

    pub fn text_added(&mut self, terminal: &str, text: &str) {
        let flow = self.flow(terminal);
        flow.written += text.len();
        flow.reply = Some(cap(text.trim(), BEFORE_LIMIT));
    }

    pub fn steered(&mut self, said: &Said, text: &str) -> Moment {
        let flow = self.flow(said.terminal);
        flow.steered = true;
        let mut moment = said.moment(flow, MomentKind::Steered, redact(text, WORDS_LIMIT));
        moment.before = flow
            .reply
            .as_deref()
            .map(|reply| redact(reply, BEFORE_LIMIT));
        moment
    }

    pub fn interrupted(&mut self, said: &Said, reason: &str) -> Moment {
        let flow = self.flow(said.terminal);
        flow.stopped = true;
        said.moment(
            flow,
            MomentKind::Stopped,
            format!("the turn was stopped: {}", cap(reason, 80)),
        )
    }

    pub fn permission_asked(
        &mut self,
        terminal: &str,
        ask: &str,
        title: &str,
        options: Vec<(String, String)>,
    ) {
        let flow = self.flow(terminal);
        let rejects = options
            .into_iter()
            .filter(|(_, kind)| kind.starts_with(REJECT))
            .map(|(id, _)| id)
            .collect();
        flow.asks
            .push_back((ask.to_owned(), cap(title, 80), rejects));
        if flow.asks.len() > PENDING_ASKS {
            flow.asks.pop_front();
        }
    }

    pub fn permission_answered(
        &mut self,
        said: &Said,
        ask: &str,
        chosen: Option<&str>,
    ) -> Option<Moment> {
        let flow = self.flow(said.terminal);
        let at = flow.asks.iter().position(|(id, _, _)| id == ask)?;
        let (_, title, rejects) = flow.asks.remove(at)?;
        let chosen = chosen?;
        if !rejects.iter().any(|reject| reject == chosen) {
            return None;
        }
        flow.denied = true;
        Some(said.moment(
            flow,
            MomentKind::Denied,
            format!("you denied an approval: {title}"),
        ))
    }

    pub fn question_answered(&mut self, said: &Said, answer: &QuestionAnswer) -> Option<Moment> {
        let flow = self.flow(said.terminal);
        let words = match answer {
            QuestionAnswer::Answered(value) => redact(value.other.as_deref()?, WORDS_LIMIT),
            QuestionAnswer::Skipped => "(skipped a question)".to_owned(),
            QuestionAnswer::Cancelled => return None,
        };
        Some(said.moment(flow, MomentKind::Answered, words))
    }

    pub fn answer_changed(&mut self, said: &Said, answer: &QuestionReply) -> Moment {
        let flow = self.flow(said.terminal);
        let words = match &answer.other {
            Some(other) => redact(other, WORDS_LIMIT),
            None => format!("changed to: {}", cap(&answer.picked.join(", "), 200)),
        };
        said.moment(flow, MomentKind::AnswerChanged, words)
    }

    pub fn tool_called(&mut self, terminal: &str, title: &str) {
        let flow = self.flow(terminal);
        if title.to_lowercase().starts_with(SKILL_TOOL) {
            flow.skill = Some(cap(title, 60));
            flow.written = 0;
        }
    }

    pub fn tool_failed(&mut self, said: &Said, title: Option<&str>) -> Option<Moment> {
        let flow = self.flow(said.terminal);
        flow.failures += 1;
        if flow.failures > FAILURES_NOTED {
            return None;
        }
        let tool = title
            .and_then(|title| title.split_whitespace().next())
            .unwrap_or("a tool");
        Some(said.moment(
            flow,
            MomentKind::ToolFailed,
            format!("{} failed", cap(tool, 40)),
        ))
    }

    pub fn turn_finished(&mut self, said: &Said) -> Option<Moment> {
        let flow = self.flow(said.terminal);
        let skill = flow.skill.take()?;
        let written = std::mem::take(&mut flow.written);
        (written >= LONG_OUTPUT).then(|| {
            said.moment(
                flow,
                MomentKind::SkillOutput,
                format!("the skill {skill} wrote {written} characters"),
            )
        })
    }

    pub fn carry_on(&mut self, terminal: &str) {
        self.flow(terminal).carry_on = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(terminal: &str, ts: u64, turn: u32) -> Said<'_> {
        Said { terminal, ts, turn }
    }

    #[test]
    fn a_prompt_after_a_stop_is_marked_and_carries_claudes_reply_before_it() {
        let mut noticer = Noticer::default();
        noticer.text_added("t", "I restarted the stack for you.");
        noticer.interrupted(&said("t", 1, 1), "cancelled");
        let moments =
            noticer.turn_started(&said("t", 2, 2), "No, ask before you restart", "/work", &[]);
        assert_eq!(moments.len(), 1);
        assert_eq!(moments[0].kind, MomentKind::Prompt);
        assert!(
            moments[0]
                .marks
                .contains(&"starts with a negation".to_owned())
        );
        assert!(moments[0].marks.contains(&"after a stop".to_owned()));
        assert_eq!(
            moments[0].before.as_deref(),
            Some("I restarted the stack for you.")
        );
        assert_eq!(moments[0].folder.as_deref(), Some("/work"));
        let next = noticer.turn_started(&said("t", 3, 3), "ok thanks", "/work", &[]);
        assert!(next[0].marks.is_empty());
    }

    #[test]
    fn a_prompt_that_repeats_one_from_another_terminal_is_marked() {
        let mut noticer = Noticer::default();
        noticer.turn_started(
            &said("a", 1, 1),
            "rebase on main and rerun your tier",
            "/w",
            &[],
        );
        let moments = noticer.turn_started(
            &said("b", 2, 1),
            "please rebase on main, then rerun your tier",
            "/w",
            &[],
        );
        assert!(
            moments[0]
                .marks
                .contains(&"repeats an earlier prompt".to_owned())
        );
    }

    #[test]
    fn prompts_an_extension_sent_are_noted_without_words_and_never_repeat_anything() {
        let mut noticer = Noticer::default();
        noticer.carry_on("t");
        let moments = noticer.turn_started(&said("t", 1, 1), "Carry on with the work", "/w", &[]);
        assert_eq!(moments[0].kind, MomentKind::SentForYou);
        assert_eq!(moments[0].words, "(a prompt an extension sent for you)");
        let opened = noticer.turn_started(
            &said("t", 2, 2),
            "This extension, git, fails:\nx",
            "/w",
            &[],
        );
        assert_eq!(opened[0].kind, MomentKind::SentForYou);
        let typed = noticer.turn_started(&said("t", 3, 3), "Carry on with the work", "/w", &[]);
        assert_eq!(typed[0].kind, MomentKind::Prompt);
        assert!(typed[0].marks.is_empty());
    }

    #[test]
    fn an_excerpt_of_an_older_reply_is_noted_but_one_of_the_latest_is_not() {
        let mut noticer = Noticer::default();
        noticer.turn_started(&said("t", 1, 1), "why does it fail?", "/w", &[]);
        noticer.turn_started(&said("t", 2, 2), "add a test", "/w", &[]);
        let latest = noticer.turn_started(
            &said("t", 3, 3),
            "use this",
            "/w",
            &[Some("Claude's reply to “add a test”".to_owned())],
        );
        assert_eq!(latest.len(), 1);
        let older = noticer.turn_started(
            &said("t", 4, 4),
            "and this",
            "/w",
            &[
                Some("Claude's reply to “why does it fail?”".to_owned()),
                None,
            ],
        );
        assert_eq!(older.len(), 2);
        assert_eq!(older[1].kind, MomentKind::OlderReply);
        assert!(older[1].words.contains("why does it fail?"));
    }

    #[test]
    fn a_skill_that_writes_a_lot_is_noted_when_the_turn_finishes() {
        let mut noticer = Noticer::default();
        noticer.turn_started(&said("t", 1, 1), "/review-pr 12", "/w", &[]);
        noticer.text_added("t", &"x".repeat(2000));
        let moment = noticer.turn_finished(&said("t", 2, 1)).unwrap();
        assert_eq!(moment.kind, MomentKind::SkillOutput);
        assert!(moment.words.contains("review-pr") && moment.words.contains("2000"));
        noticer.turn_started(&said("t", 3, 2), "/simplify", "/w", &[]);
        noticer.text_added("t", "short");
        assert!(noticer.turn_finished(&said("t", 4, 2)).is_none());
        noticer.turn_started(&said("t", 5, 3), "plain prompt", "/w", &[]);
        noticer.tool_called("t", "Skill: simplify");
        noticer.text_added("t", &"y".repeat(1600));
        assert!(noticer.turn_finished(&said("t", 6, 3)).is_some());
    }

    #[test]
    fn only_a_reject_option_makes_a_denial_and_answers_with_no_ask_are_ignored() {
        let mut noticer = Noticer::default();
        let options = vec![
            ("allow".to_owned(), "allow_once".to_owned()),
            ("no".to_owned(), "reject_once".to_owned()),
        ];
        noticer.permission_asked("t", "a1", "Run rm", options.clone());
        assert!(
            noticer
                .permission_answered(&said("t", 1, 1), "a1", Some("allow"))
                .is_none()
        );
        noticer.permission_asked("t", "a2", "Run rm", options);
        let denied = noticer
            .permission_answered(&said("t", 2, 1), "a2", Some("no"))
            .unwrap();
        assert_eq!(denied.kind, MomentKind::Denied);
        assert!(
            noticer
                .permission_answered(&said("t", 3, 1), "ghost", Some("no"))
                .is_none()
        );
    }

    #[test]
    fn questions_count_only_in_your_words_or_skipped() {
        let mut noticer = Noticer::default();
        let picked = QuestionAnswer::Answered(QuestionReply {
            picked: vec!["A".to_owned()],
            other: None,
        });
        assert!(
            noticer
                .question_answered(&said("t", 1, 1), &picked)
                .is_none()
        );
        let other = QuestionAnswer::Answered(QuestionReply {
            picked: Vec::new(),
            other: Some("neither, use the old way".to_owned()),
        });
        assert_eq!(
            noticer
                .question_answered(&said("t", 2, 1), &other)
                .unwrap()
                .words,
            "neither, use the old way"
        );
        assert_eq!(
            noticer
                .question_answered(&said("t", 3, 1), &QuestionAnswer::Skipped)
                .unwrap()
                .kind,
            MomentKind::Answered
        );
        assert!(
            noticer
                .question_answered(&said("t", 4, 1), &QuestionAnswer::Cancelled)
                .is_none()
        );
    }

    #[test]
    fn failures_are_noted_three_at_a_time_and_two_mark_the_next_prompt() {
        let mut noticer = Noticer::default();
        let noted = (0..5)
            .filter(|n| {
                noticer
                    .tool_failed(&said("t", *n, 1), Some("Bash cargo"))
                    .is_some()
            })
            .count();
        assert_eq!(noted, 3);
        let moments = noticer.turn_started(&said("t", 9, 2), "try again", "/w", &[]);
        assert!(moments[0].marks.contains(&"after failed tools".to_owned()));
    }

    #[test]
    fn the_terminals_it_remembers_stay_bounded() {
        let mut noticer = Noticer::default();
        for n in 0..(TERMINALS + 10) {
            noticer.text_added(&format!("t{n}"), "x");
        }
        assert_eq!(noticer.flows.len(), TERMINALS);
        assert!(!noticer.flows.contains_key("t0"));
        assert!(noticer.flows.contains_key(&format!("t{}", TERMINALS + 9)));
    }
}
