use std::collections::{HashMap, VecDeque};

use crate::words::redact;

pub const LINE_LIMIT: usize = 200;
const TERMINALS: usize = 32;
const PAIR_WITHIN_MS: u64 = 120_000;
const MIN_LINE: usize = 4;
const PLAIN: [&str; 6] = ["cd", "ls", "clear", "exit", "pwd", "git status"];

pub struct Typed {
    pub line: String,
    pub after: Option<String>,
}

#[derive(Default)]
pub struct Typing {
    last: HashMap<String, (String, u64)>,
    order: VecDeque<String>,
}

fn worth_counting(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or("");
    line.chars().count() >= MIN_LINE && !PLAIN.contains(&first) && !PLAIN.contains(&line)
}

impl Typing {
    fn remember(&mut self, terminal: &str, line: &str, ts: u64) {
        if !self.last.contains_key(terminal) {
            if self.order.len() == TERMINALS
                && let Some(oldest) = self.order.pop_front()
            {
                self.last.remove(&oldest);
            }
            self.order.push_back(terminal.to_owned());
        }
        self.last.insert(terminal.to_owned(), (line.to_owned(), ts));
    }

    pub fn typed(&mut self, terminal: &str, ts: u64, command: &str) -> Option<Typed> {
        let line = redact(command.trim(), LINE_LIMIT);
        if !worth_counting(&line) {
            return None;
        }
        let after = self
            .last
            .get(terminal)
            .filter(|(earlier, at)| *earlier != line && ts >= *at && ts - *at <= PAIR_WITHIN_MS)
            .map(|(earlier, _)| earlier.clone());
        self.remember(terminal, &line, ts);
        Some(Typed { line, after })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_commands_and_short_lines_are_not_counted() {
        let mut typing = Typing::default();
        for line in ["cd /work", "ls -la", "clear", "git status", "ab", "  "] {
            assert!(typing.typed("t", 1, line).is_none(), "{line}");
        }
        assert!(typing.typed("t", 1, "bun install").is_some());
    }

    #[test]
    fn a_command_within_two_minutes_of_the_last_in_that_terminal_is_a_pair() {
        let mut typing = Typing::default();
        assert!(
            typing
                .typed("a", 1_000, "jis restart")
                .unwrap()
                .after
                .is_none()
        );
        let next = typing.typed("a", 60_000, "jis logs api").unwrap();
        assert_eq!(next.after.as_deref(), Some("jis restart"));
        assert!(
            typing
                .typed("b", 61_000, "jis logs api")
                .unwrap()
                .after
                .is_none()
        );
        let late = typing
            .typed("a", 60_000 + 120_001, "jis status api")
            .unwrap();
        assert!(late.after.is_none());
        let again = typing
            .typed("a", 60_000 + 120_002, "jis status api")
            .unwrap();
        assert!(again.after.is_none());
    }

    #[test]
    fn secrets_are_taken_out_of_a_line_and_the_terminals_remembered_stay_bounded() {
        let mut typing = Typing::default();
        let typed = typing
            .typed("t", 1, "curl -H 'Authorization: Bearer sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789' x")
            .unwrap();
        assert!(!typed.line.contains("sk-ant-api03"));
        for n in 0..100 {
            typing.typed(&format!("t{n}"), 1, "jis restart");
        }
        assert!(typing.last.len() <= TERMINALS);
    }
}
