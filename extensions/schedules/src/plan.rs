use mozaic_wit_json::U64;

use crate::due::{self, Run};
use crate::limits::{WAKE_MAX_MS, WAKE_MIN_MS};
use crate::mozaic_schedules::{NextDue, Scheduled};

#[derive(Debug, PartialEq)]
pub struct Fired {
    pub id: String,
    pub run: Run,
}

#[derive(Debug, PartialEq)]
pub struct Plan {
    pub fires: Vec<Fired>,
    pub next: Vec<NextDue>,
}

fn stamp(ms: i64) -> U64 {
    U64(u64::try_from(ms).unwrap_or(0))
}

pub fn plan(held: &[Scheduled], now: i64, offset: i32) -> Plan {
    let mut fires = Vec::new();
    let mut next = Vec::new();
    for scheduled in held {
        let since = i64::try_from(scheduled.since.0).unwrap_or(i64::MAX);
        let last = scheduled
            .last
            .as_ref()
            .map(|fire| i64::try_from(fire.due.0).unwrap_or(i64::MAX));
        if let Some(run) = due::run(&scheduled.schedule, since, last, now, offset) {
            fires.push(Fired {
                id: scheduled.schedule.id.clone(),
                run,
            });
        }
        if let Some(due) = due::next_due(&scheduled.schedule.rule, since, now, offset) {
            next.push(NextDue {
                id: scheduled.schedule.id.clone(),
                due: stamp(due),
            });
        }
    }
    Plan { fires, next }
}

pub fn wake_in_ms(next: &[NextDue], now: i64) -> u32 {
    let soonest = next
        .iter()
        .map(|next| i64::try_from(next.due.0).unwrap_or(i64::MAX))
        .min()
        .unwrap_or(i64::MAX);
    let wait = soonest.saturating_sub(now).clamp(WAKE_MIN_MS, WAKE_MAX_MS);
    u32::try_from(wait).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_schedules::{CatchUp, DailyRule, Fire, Rule, Schedule};
    use crate::time::{DAY_MS, MINUTE_MS, days_from_civil};

    fn held(id: &str, rule: Rule, since: i64, last: Option<i64>) -> Scheduled {
        Scheduled {
            schedule: Schedule {
                id: id.to_owned(),
                name: id.to_owned(),
                rule,
                catch_up: CatchUp::Once,
            },
            since: stamp(since),
            last: last.map(|due| Fire {
                due: stamp(due),
                at: stamp(due),
                late: false,
            }),
            next_due: None,
        }
    }

    fn daily(time: &str) -> Rule {
        Rule::Daily(DailyRule {
            time: time.to_owned(),
            days: Vec::new(),
        })
    }

    #[test]
    fn however_many_runs_were_missed_only_one_is_recorded_and_the_next_is_in_the_future() {
        let day = days_from_civil(2026, 12, 8) * DAY_MS;
        let now = day + 9 * 60 * MINUTE_MS + 3 * MINUTE_MS;
        let schedules = [
            held("a", Rule::Every { value: 5 }, day - 3 * DAY_MS, None),
            held(
                "b",
                daily("07:00"),
                day - 3 * DAY_MS,
                Some(day - 2 * DAY_MS + 7 * 60 * MINUTE_MS),
            ),
        ];
        let planned = plan(&schedules, now, 0);
        assert_eq!(planned.fires.len(), 2);
        assert!(planned.fires.iter().all(|fired| fired.run.late));
        assert!(
            planned
                .next
                .iter()
                .all(|next| i64::try_from(next.due.0).unwrap() > now)
        );
        let again = plan(&schedules, now, 0);
        assert_eq!(again, planned);
    }

    #[test]
    fn a_wake_is_never_sooner_than_a_second_nor_later_than_five_minutes() {
        let at = |due: i64| {
            vec![NextDue {
                id: "a".to_owned(),
                due: stamp(due),
            }]
        };
        assert_eq!(wake_in_ms(&at(10_100), 10_000), 1_000);
        assert_eq!(wake_in_ms(&at(9_000), 10_000), 1_000);
        assert_eq!(wake_in_ms(&at(70_000), 10_000), 60_000);
        assert_eq!(wake_in_ms(&at(10_000 + DAY_MS), 10_000), 300_000);
        assert_eq!(wake_in_ms(&[], 10_000), 300_000);
    }
}
