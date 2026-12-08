use std::collections::VecDeque;

use crate::limits::{
    MOST_STARTS, MOST_UNATTENDED_PROMPTS, MOST_WAITING, PROMPT_WINDOW_MS, START_WINDOW_MS,
};

#[derive(Debug, PartialEq, Eq)]
pub enum Admit<T> {
    Start(T),
    Waiting,
    Skipped,
    Paused,
}

pub struct Guard<T> {
    running: bool,
    paused: bool,
    waiting: VecDeque<T>,
    starts: VecDeque<i64>,
    prompts: VecDeque<i64>,
}

impl<T> Default for Guard<T> {
    fn default() -> Self {
        Guard {
            running: false,
            paused: false,
            waiting: VecDeque::new(),
            starts: VecDeque::new(),
            prompts: VecDeque::new(),
        }
    }
}

impl<T> Guard<T> {
    pub fn admit(&mut self, now: i64, item: T) -> Admit<T> {
        if self.paused {
            return Admit::Paused;
        }
        while self
            .starts
            .front()
            .is_some_and(|start| now - start >= START_WINDOW_MS)
        {
            self.starts.pop_front();
        }
        self.starts.push_back(now);
        if self.starts.len() > MOST_STARTS {
            self.paused = true;
            return Admit::Paused;
        }
        if !self.running {
            self.running = true;
            Admit::Start(item)
        } else if self.waiting.len() < MOST_WAITING {
            self.waiting.push_back(item);
            Admit::Waiting
        } else {
            Admit::Skipped
        }
    }

    pub fn finished(&mut self) -> Option<T> {
        let next = self.waiting.pop_front();
        self.running = next.is_some();
        next
    }

    pub fn take_waiting(&mut self) -> Vec<T> {
        self.waiting.drain(..).collect()
    }

    pub fn prompted(&mut self, now: i64, count: usize) -> bool {
        while self
            .prompts
            .front()
            .is_some_and(|at| now - at >= PROMPT_WINDOW_MS)
        {
            self.prompts.pop_front();
        }
        if self.prompts.len() + count > MOST_UNATTENDED_PROMPTS {
            return false;
        }
        self.prompts.extend(std::iter::repeat_n(now, count));
        true
    }

    pub fn resume(&mut self) {
        self.paused = false;
        self.starts.clear();
        self.prompts.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_run_goes_at_a_time_three_wait_and_the_rest_are_skipped() {
        let mut guard = Guard::default();
        assert_eq!(guard.admit(0, 1), Admit::Start(1));
        assert_eq!(guard.admit(1, 2), Admit::Waiting);
        assert_eq!(guard.admit(2, 3), Admit::Waiting);
        assert_eq!(guard.admit(3, 4), Admit::Waiting);
        assert_eq!(guard.admit(4, 5), Admit::Skipped);
        assert_eq!(guard.finished(), Some(2));
        assert_eq!(guard.admit(5, 6), Admit::Waiting);
        assert_eq!(guard.finished(), Some(3));
        assert_eq!(guard.finished(), Some(4));
        assert_eq!(guard.finished(), Some(6));
        assert_eq!(guard.finished(), None);
        assert_eq!(guard.admit(70_000, 7), Admit::Start(7));
    }

    #[test]
    fn the_seventh_start_in_a_minute_pauses_and_nothing_starts_until_resumed() {
        let mut guard = Guard::default();
        for second in 0..6 {
            let admitted = guard.admit(second * 1_000, second);
            assert_ne!(admitted, Admit::Paused);
            assert!(guard.finished().is_none());
        }
        assert_eq!(guard.admit(6_000, 9), Admit::Paused);
        assert_eq!(guard.admit(7_000, 10), Admit::Paused);
        assert_eq!(guard.admit(200_000, 11), Admit::Paused);
        guard.resume();
        assert_eq!(guard.admit(200_001, 12), Admit::Start(12));
    }

    #[test]
    fn agent_steps_nobody_started_stop_after_six_an_hour_until_resumed() {
        let mut guard: Guard<u32> = Guard::default();
        for minute in 0..6 {
            assert!(guard.prompted(minute * 60_000, 1));
        }
        assert!(!guard.prompted(30 * 60_000, 1));
        assert!(!guard.prompted(50 * 60_000, 2));
        assert!(guard.prompted(61 * 60_000, 2));
        guard.resume();
        assert!(guard.prompted(62 * 60_000, 5));
        assert!(!guard.prompted(62 * 60_000, 2));
        assert!(guard.prompts.len() <= MOST_UNATTENDED_PROMPTS);
    }

    #[test]
    fn starts_spread_over_more_than_a_minute_never_pause() {
        let mut guard = Guard::default();
        for number in 0..40 {
            let admitted = guard.admit(number * 11_000, number);
            assert_eq!(admitted, Admit::Start(number));
            guard.finished();
        }
    }

    #[test]
    fn a_pause_hands_back_the_runs_that_were_waiting() {
        let mut guard = Guard::default();
        assert_eq!(guard.admit(0, 1), Admit::Start(1));
        assert_eq!(guard.admit(1, 2), Admit::Waiting);
        assert_eq!(guard.admit(2, 3), Admit::Waiting);
        assert_eq!(guard.admit(3, 4), Admit::Waiting);
        assert_eq!(guard.admit(4, 5), Admit::Skipped);
        assert_eq!(guard.admit(5, 6), Admit::Skipped);
        assert_eq!(guard.admit(6, 7), Admit::Paused);
        assert_eq!(guard.take_waiting(), vec![2, 3, 4]);
        assert_eq!(guard.finished(), None);
    }
}
