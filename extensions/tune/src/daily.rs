use mozaic_agent::{LimitStatus, LimitWindow, UsageLimit};

use crate::checks::yours;
use crate::mozaic_tune::Reading;

pub const AWAY_MS: u64 = 30 * 60_000;
pub const REVIEW_EVERY_MS: u64 = 20 * 3_600_000;
pub const USAGE_CEILING: u8 = 75;
pub const CHECK_EVERY_MS: u32 = 5 * 60_000;
const RETRY_AFTER_MS: [u64; 2] = [3_600_000, 6 * 3_600_000];

pub struct Conditions {
    pub now: u64,
    pub last_active: u64,
    pub last_review: Option<u64>,
    pub last_attempt: Option<u64>,
    pub failures: u32,
    pub new_moments: bool,
    pub usage: Option<u8>,
    pub busy: bool,
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

pub fn retry_after(failures: u32) -> u64 {
    match failures {
        0 => 0,
        failures => RETRY_AFTER_MS
            .get(failures as usize - 1)
            .copied()
            .unwrap_or(REVIEW_EVERY_MS),
    }
}

pub fn due(conditions: &Conditions) -> bool {
    let Conditions {
        now,
        last_active,
        last_review,
        last_attempt,
        failures,
        new_moments,
        usage,
        busy,
    } = conditions;
    let away = now.saturating_sub(*last_active) >= AWAY_MS;
    let rested = last_review.is_none_or(|at| now.saturating_sub(at) >= REVIEW_EVERY_MS);
    let retrying = last_attempt
        .is_none_or(|at| *failures == 0 || now.saturating_sub(at) >= retry_after(*failures));
    let room = usage.is_none_or(|used| used < USAGE_CEILING);
    !busy && away && rested && retrying && *new_moments && room
}

pub fn peak_usage(limits: &[UsageLimit]) -> Option<u8> {
    limits
        .iter()
        .filter(|limit| limit.window != LimitWindow::Overage)
        .map(|limit| match limit.status {
            LimitStatus::Reached => 100,
            _ => limit.used.unwrap_or(0),
        })
        .max()
}

pub fn new_moments(reading: &Reading, since: Option<u64>) -> bool {
    reading
        .moments
        .iter()
        .any(|kept| yours(kept.moment.kind) && since.is_none_or(|at| kept.moment.at.0 > at))
}

#[cfg(test)]
mod tests {
    use mozaic_wit_json::U64;

    use super::*;
    use crate::mozaic_tune::{Kept, Moment, MomentKind};

    const HOUR: u64 = 3_600_000;

    fn ready() -> Conditions {
        Conditions {
            now: 100 * HOUR,
            last_active: 100 * HOUR - AWAY_MS,
            last_review: Some(70 * HOUR),
            last_attempt: None,
            failures: 0,
            new_moments: true,
            usage: Some(40),
            busy: false,
        }
    }

    fn limit(window: LimitWindow, status: LimitStatus, used: Option<u8>) -> UsageLimit {
        UsageLimit {
            window,
            status,
            used,
            resets_at: None,
            resets: None,
            warned: None,
            terminal: "t".to_owned(),
            read_at: U64(0),
            read: String::new(),
        }
    }

    #[test]
    fn a_review_is_due_once_you_have_been_away_thirty_minutes_with_something_new() {
        assert!(due(&ready()));
        let active = Conditions {
            last_active: 100 * HOUR - AWAY_MS + 1,
            ..ready()
        };
        assert!(!due(&active));
        let nothing_new = Conditions {
            new_moments: false,
            ..ready()
        };
        assert!(!due(&nothing_new));
        let busy = Conditions {
            busy: true,
            ..ready()
        };
        assert!(!due(&busy));
    }

    #[test]
    fn it_waits_twenty_hours_after_a_review_and_the_first_one_has_no_wait() {
        let soon = Conditions {
            last_review: Some(100 * HOUR - REVIEW_EVERY_MS + 1),
            ..ready()
        };
        assert!(!due(&soon));
        let never = Conditions {
            last_review: None,
            ..ready()
        };
        assert!(due(&never));
    }

    #[test]
    fn usage_at_seventy_five_percent_holds_a_review_back_and_unknown_usage_does_not() {
        let at = |usage| Conditions { usage, ..ready() };
        assert!(due(&at(Some(74))));
        assert!(!due(&at(Some(75))));
        assert!(due(&at(None)));
    }

    #[test]
    fn a_failed_review_retries_after_an_hour_then_six_then_waits_a_day() {
        assert_eq!(retry_after(1), HOUR);
        assert_eq!(retry_after(2), 6 * HOUR);
        assert_eq!(retry_after(3), REVIEW_EVERY_MS);
        let tried = |failures, ago| Conditions {
            failures,
            last_attempt: Some(100 * HOUR - ago),
            ..ready()
        };
        assert!(!due(&tried(1, HOUR - 1)));
        assert!(due(&tried(1, HOUR)));
        assert!(!due(&tried(2, 5 * HOUR)));
        assert!(due(&tried(2, 6 * HOUR)));
    }

    #[test]
    fn the_peak_is_the_most_used_limit_but_extra_usage_is_left_out_and_reached_is_full() {
        let limits = [
            limit(LimitWindow::FiveHour, LimitStatus::Allowed, Some(40)),
            limit(LimitWindow::SevenDay, LimitStatus::Warning, Some(80)),
            limit(LimitWindow::Overage, LimitStatus::Allowed, Some(99)),
        ];
        assert_eq!(peak_usage(&limits), Some(80));
        let reached = [limit(LimitWindow::FiveHour, LimitStatus::Reached, None)];
        assert_eq!(peak_usage(&reached), Some(100));
        assert_eq!(peak_usage(&[]), None);
    }

    #[test]
    fn only_your_own_words_after_the_last_review_are_new() {
        let kept = |kind, at| Kept {
            id: 1,
            moment: Moment {
                kind,
                terminal: "t".to_owned(),
                folder: None,
                turn: 1,
                at: U64(at),
                words: "w".to_owned(),
                before: None,
                marks: Vec::new(),
            },
        };
        let reading = |moments| Reading {
            moments,
            known: Vec::new(),
            counters: Vec::new(),
            next_review: 1,
        };
        let old = reading(vec![kept(MomentKind::Prompt, 5)]);
        assert!(new_moments(&old, None));
        assert!(!new_moments(&old, Some(5)));
        assert!(new_moments(&old, Some(4)));
        let theirs = reading(vec![kept(MomentKind::Stopped, 9)]);
        assert!(!new_moments(&theirs, Some(1)));
    }
}
