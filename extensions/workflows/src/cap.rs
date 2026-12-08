use std::collections::VecDeque;

use crate::limits::{MOST_ALL_STARTS, START_WINDOW_MS};

const REMEMBERED: usize = 4 * MOST_ALL_STARTS;

#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    Allowed,
    Refused { first: bool },
}

#[derive(Default)]
pub struct Cap {
    starts: VecDeque<i64>,
    limited: bool,
}

impl Cap {
    pub fn admit(&mut self, now: i64, triggered: bool) -> Verdict {
        while self
            .starts
            .front()
            .is_some_and(|start| now - start >= START_WINDOW_MS)
        {
            self.starts.pop_front();
        }
        if triggered && self.starts.len() >= MOST_ALL_STARTS {
            let first = !self.limited;
            self.limited = true;
            return Verdict::Refused { first };
        }
        if self.starts.len() < MOST_ALL_STARTS {
            self.limited = false;
        }
        self.starts.push_back(now);
        if self.starts.len() > REMEMBERED {
            self.starts.pop_front();
        }
        Verdict::Allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_twenty_first_triggered_start_in_a_minute_is_refused_once_loudly() {
        let mut cap = Cap::default();
        for second in 0..20 {
            assert_eq!(cap.admit(second * 1_000, true), Verdict::Allowed);
        }
        assert_eq!(cap.admit(20_000, true), Verdict::Refused { first: true });
        assert_eq!(cap.admit(21_000, true), Verdict::Refused { first: false });
    }

    #[test]
    fn starts_by_hand_count_but_are_never_refused() {
        let mut cap = Cap::default();
        for second in 0..30 {
            assert_eq!(cap.admit(second * 1_000, false), Verdict::Allowed);
        }
        assert_eq!(cap.admit(30_000, true), Verdict::Refused { first: true });
    }

    #[test]
    fn a_minute_later_triggered_starts_go_again_and_a_new_episode_is_loud_again() {
        let mut cap = Cap::default();
        for second in 0..20 {
            cap.admit(second * 1_000, true);
        }
        assert_eq!(cap.admit(25_000, true), Verdict::Refused { first: true });
        assert_eq!(cap.admit(80_000, true), Verdict::Allowed);
        for second in 0..19 {
            cap.admit(81_000 + second * 100, true);
        }
        assert_eq!(cap.admit(84_000, true), Verdict::Refused { first: true });
    }

    #[test]
    fn what_is_remembered_stays_bounded() {
        let mut cap = Cap::default();
        for at in 0..1_000 {
            cap.admit(at, false);
        }
        assert!(cap.starts.len() <= REMEMBERED);
    }
}
