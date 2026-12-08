use crate::limits::{CATCH_UP_MS, LATE_AFTER_MS, LEAST_EVERY};
use crate::mozaic_schedules::{CatchUp, Rule, Schedule, Weekday};
use crate::time::{MINUTE_MS, day_of, day_start, weekday_of};

pub const WEEK: [Weekday; 7] = [
    Weekday::Monday,
    Weekday::Tuesday,
    Weekday::Wednesday,
    Weekday::Thursday,
    Weekday::Friday,
    Weekday::Saturday,
    Weekday::Sunday,
];

const DAYS_LOOKED: i64 = 8;

#[derive(Debug, PartialEq)]
pub struct Run {
    pub due: i64,
    pub late: bool,
}

pub fn weekday_index(day: Weekday) -> usize {
    WEEK.iter().position(|week| *week == day).unwrap_or(0)
}

pub fn minute_of_day(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return None;
    }
    let digits = |from: usize, to: usize| {
        bytes[from..to]
            .iter()
            .all(u8::is_ascii_digit)
            .then(|| text[from..to].parse::<i64>().ok())
            .flatten()
    };
    let (hours, minutes) = (digits(0, 2)?, digits(3, 5)?);
    ((0..24).contains(&hours) && (0..60).contains(&minutes)).then_some(hours * 60 + minutes)
}

fn step_ms(minutes: u32) -> i64 {
    i64::from(minutes.max(LEAST_EVERY)) * MINUTE_MS
}

fn runs_on(days: &[Weekday], day: i64) -> bool {
    days.is_empty()
        || days
            .iter()
            .any(|run| weekday_index(*run) == weekday_of(day))
}

fn daily_due(days: &[Weekday], minute: i64, day: i64, offset: i32) -> Option<i64> {
    runs_on(days, day).then(|| day_start(day, offset) + minute * MINUTE_MS)
}

pub fn next_due(rule: &Rule, since: i64, after: i64, offset: i32) -> Option<i64> {
    let from = after.max(since);
    match rule {
        Rule::Every { value } => {
            let step = step_ms(*value);
            Some(since + ((from - since).div_euclid(step) + 1) * step)
        }
        Rule::Daily(daily) => {
            let minute = minute_of_day(&daily.time)?;
            let first = day_of(from, offset);
            (first..first + DAYS_LOOKED)
                .filter_map(|day| daily_due(&daily.days, minute, day, offset))
                .find(|due| *due > from)
        }
    }
}

pub fn latest_due(rule: &Rule, since: i64, now: i64, offset: i32) -> Option<i64> {
    let due = match rule {
        Rule::Every { value } => {
            let step = step_ms(*value);
            let runs = (now - since).div_euclid(step);
            (runs >= 1).then(|| since + runs * step)
        }
        Rule::Daily(daily) => {
            let minute = minute_of_day(&daily.time)?;
            let last = day_of(now, offset);
            (last - DAYS_LOOKED..=last)
                .rev()
                .filter_map(|day| daily_due(&daily.days, minute, day, offset))
                .find(|due| *due <= now)
        }
    }?;
    (due > since).then_some(due)
}

fn after_last(rule: &Rule, due: i64, since: i64, last: Option<i64>, offset: i32) -> bool {
    match last.filter(|last| *last >= since) {
        None => true,
        Some(last) => match rule {
            Rule::Daily(_) => day_of(due, offset) > day_of(last, offset),
            Rule::Every { .. } => due > last,
        },
    }
}

pub fn run(
    schedule: &Schedule,
    since: i64,
    last: Option<i64>,
    now: i64,
    offset: i32,
) -> Option<Run> {
    let due = latest_due(&schedule.rule, since, now, offset)?;
    if !after_last(&schedule.rule, due, since, last, offset) {
        return None;
    }
    let behind = now - due;
    if behind <= LATE_AFTER_MS {
        return Some(Run { due, late: false });
    }
    (schedule.catch_up == CatchUp::Once && behind <= CATCH_UP_MS).then_some(Run { due, late: true })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_schedules::DailyRule;
    use crate::time::{DAY_MS, days_from_civil};

    const HOUR: i64 = 3_600_000;

    fn at(day: u32, hours: i64, minutes: i64, offset: i32) -> i64 {
        days_from_civil(2026, 12, day) * DAY_MS + (hours * 60 + minutes) * MINUTE_MS
            - i64::from(offset) * MINUTE_MS
    }

    fn daily(time: &str, days: &[Weekday]) -> Rule {
        Rule::Daily(DailyRule {
            time: time.to_owned(),
            days: days.to_vec(),
        })
    }

    fn schedule(rule: Rule, catch_up: CatchUp) -> Schedule {
        Schedule {
            id: "s".to_owned(),
            name: "s".to_owned(),
            rule,
            catch_up,
        }
    }

    const WEEKDAYS: [Weekday; 5] = [
        Weekday::Monday,
        Weekday::Tuesday,
        Weekday::Wednesday,
        Weekday::Thursday,
        Weekday::Friday,
    ];

    #[test]
    fn a_weekday_schedule_skips_the_weekend() {
        let rule = daily("07:00", &WEEKDAYS);
        let since = at(1, 0, 0, -300);
        let friday_after = at(11, 7, 0, -300) + 1;
        assert_eq!(
            next_due(&rule, since, friday_after, -300),
            Some(at(14, 7, 0, -300))
        );
        assert_eq!(
            next_due(&rule, since, at(11, 6, 59, -300), -300),
            Some(at(11, 7, 0, -300))
        );
        assert_eq!(
            latest_due(&rule, since, at(13, 12, 0, -300), -300),
            Some(at(11, 7, 0, -300))
        );
    }

    #[test]
    fn no_days_means_every_day_and_every_counts_from_when_it_was_set() {
        assert_eq!(
            next_due(&daily("07:00", &[]), 0, at(12, 8, 0, 0), 0),
            Some(at(13, 7, 0, 0))
        );
        let rule = Rule::Every { value: 30 };
        let since = at(8, 9, 10, 0);
        assert_eq!(
            next_due(&rule, since, since, 0),
            Some(since + 30 * MINUTE_MS)
        );
        assert_eq!(
            next_due(&rule, since, since + 30 * MINUTE_MS, 0),
            Some(since + 60 * MINUTE_MS)
        );
        assert_eq!(latest_due(&rule, since, since + 29 * MINUTE_MS, 0), None);
        assert_eq!(
            latest_due(&rule, since, since + 95 * MINUTE_MS, 0),
            Some(since + 90 * MINUTE_MS)
        );
    }

    #[test]
    fn an_interval_below_five_minutes_is_worked_as_five() {
        let rule = Rule::Every { value: 0 };
        assert_eq!(next_due(&rule, 0, 0, 0), Some(5 * MINUTE_MS));
        assert_eq!(latest_due(&rule, 0, 4 * MINUTE_MS, 0), None);
    }

    #[test]
    fn the_same_local_time_is_a_different_moment_after_the_offset_changes() {
        let rule = daily("07:00", &[]);
        let before = next_due(&rule, 0, at(8, 12, 0, -300), -300).unwrap();
        let after = next_due(&rule, 0, at(8, 12, 0, -300), -240).unwrap();
        assert_eq!(before, at(9, 7, 0, -300));
        assert_eq!(after, at(9, 7, 0, -240));
        assert_eq!(before - after, HOUR);
    }

    #[test]
    fn a_due_time_already_fired_is_not_fired_again() {
        let one = schedule(daily("07:00", &[]), CatchUp::Once);
        let since = at(1, 0, 0, 0);
        let now = at(8, 7, 0, 0) + 2_000;
        let first = run(&one, since, None, now, 0).unwrap();
        assert_eq!(
            first,
            Run {
                due: at(8, 7, 0, 0),
                late: false
            }
        );
        assert_eq!(run(&one, since, Some(first.due), now, 0), None);
        assert_eq!(
            run(&one, since, Some(first.due), now + 60 * MINUTE_MS, 0),
            None
        );
        let every = schedule(Rule::Every { value: 10 }, CatchUp::Once);
        let due = since + 10 * MINUTE_MS;
        assert!(run(&every, since, None, due, 0).is_some());
        assert_eq!(run(&every, since, Some(due), due + 1_000, 0), None);
    }

    #[test]
    fn a_time_that_exists_twice_fires_once() {
        let one = schedule(daily("01:30", &[]), CatchUp::Once);
        let since = at(1, 0, 0, 0);
        let first_pass = at(8, 1, 30, -240);
        assert!(run(&one, since, None, first_pass + 1_000, -240).is_some());
        let second_pass = at(8, 1, 30, -300) + 1_000;
        assert_eq!(run(&one, since, Some(first_pass), second_pass, -300), None);
    }

    #[test]
    fn a_time_that_does_not_exist_fires_once_when_the_clocks_jump() {
        let one = schedule(daily("02:30", &[]), CatchUp::Once);
        let since = at(1, 0, 0, 0);
        let jump = at(8, 3, 0, -240);
        let yesterday = Some(at(7, 2, 30, -300));
        assert_eq!(run(&one, since, yesterday, jump - 1_000, -300), None);
        let found = run(&one, since, yesterday, jump, -240).unwrap();
        assert_eq!(found.due, at(8, 2, 30, -240));
        assert!(found.late);
    }

    #[test]
    fn a_missed_run_fires_once_late_within_twelve_hours_and_never_older() {
        let once = schedule(daily("07:00", &[]), CatchUp::Once);
        let skip = schedule(daily("07:00", &[]), CatchUp::Skip);
        let since = at(1, 0, 0, 0);
        let due = at(8, 7, 0, 0);
        let within = due + 11 * HOUR;
        assert_eq!(
            run(&once, since, None, within, 0),
            Some(Run { due, late: true })
        );
        assert_eq!(run(&skip, since, None, within, 0), None);
        assert_eq!(run(&once, since, None, due + 13 * HOUR, 0), None);
        assert_eq!(
            run(&skip, since, None, due + 30_000, 0),
            Some(Run { due, late: false })
        );
    }

    #[test]
    fn many_missed_runs_make_one_late_run_and_a_new_schedule_does_not_catch_up() {
        let every = schedule(Rule::Every { value: 5 }, CatchUp::Once);
        let since = at(8, 0, 0, 0);
        let now = since + 10 * HOUR + 3 * MINUTE_MS;
        let found = run(&every, since, None, now, 0).unwrap();
        assert_eq!(found.due, since + 10 * HOUR);
        assert!(found.late);
        let daily_one = schedule(daily("07:00", &[]), CatchUp::Once);
        assert_eq!(
            run(&daily_one, at(8, 9, 0, 0), None, at(8, 9, 30, 0), 0),
            None
        );
    }

    #[test]
    fn a_clock_set_back_fires_nothing_and_never_gets_a_due_time_in_the_past() {
        let one = schedule(daily("07:00", &[]), CatchUp::Once);
        let since = at(8, 0, 0, 0);
        let fired = at(8, 7, 0, 0);
        let now = at(8, 5, 0, 0);
        assert_eq!(run(&one, since, Some(fired), now, 0), None);
        assert!(next_due(&one.rule, since, now, 0).unwrap() > now);
    }

    #[test]
    fn a_time_that_is_not_a_time_is_never_due() {
        for time in ["7:00", "24:00", "07:60", "0700", "07:0a", ""] {
            assert_eq!(minute_of_day(time), None, "{time}");
        }
        assert_eq!(minute_of_day("07:05"), Some(425));
        assert_eq!(next_due(&daily("25:00", &[]), 0, 0, 0), None);
    }
}
