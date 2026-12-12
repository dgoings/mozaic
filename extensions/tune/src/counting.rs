use crate::checks::DAY_MS;
use mozaic_wit_json::U64;

use crate::mozaic_tune::{Counter, CounterKind, Kept, MomentKind};

pub const KEPT_COMMANDS: usize = 500;
pub const KEPT_PAIRS: usize = 300;
pub const KEPT_PANELS: usize = 200;
pub const KEPT_LAST: usize = 5;
const MIN_RUNS: u32 = 3;
const MIN_DAYS: u32 = 2;
const MIN_PANEL_DAYS: u32 = 3;
const SKILL_NAMES: usize = 6;

fn latest(counter: &Counter) -> u64 {
    counter.last.first().map_or(0, |at| at.0)
}

pub fn bump(
    counters: &mut Vec<Counter>,
    kept: usize,
    kind: CounterKind,
    what: Vec<String>,
    folder: Option<String>,
    ts: u64,
) {
    let day = |at: u64| at / DAY_MS;
    match counters
        .iter_mut()
        .find(|counter| counter.kind == kind && counter.what == what)
    {
        Some(counter) => {
            counter.runs = counter.runs.saturating_add(1);
            if counter.last.first().is_none_or(|at| day(at.0) != day(ts)) {
                counter.days = counter.days.saturating_add(1);
            }
            counter.last.insert(0, U64(ts));
            counter.last.truncate(KEPT_LAST);
            if folder.is_some() {
                counter.folder = folder;
            }
        }
        None => counters.push(Counter {
            id: String::new(),
            kind,
            what,
            folder,
            runs: 1,
            days: 1,
            last: vec![U64(ts)],
        }),
    }
    while counters.len() > kept {
        let oldest = counters
            .iter()
            .enumerate()
            .min_by_key(|(_, counter)| latest(counter))
            .map_or(0, |(at, _)| at);
        counters.remove(oldest);
    }
}

fn worth_showing(counter: &Counter) -> bool {
    match counter.kind {
        CounterKind::Panel => counter.runs >= MIN_RUNS && counter.days >= MIN_PANEL_DAYS,
        _ => counter.runs >= MIN_RUNS && counter.days >= MIN_DAYS,
    }
}

fn from_moments(moments: &[Kept], kind: MomentKind, counter: CounterKind) -> Option<Counter> {
    let mut at: Vec<u64> = moments
        .iter()
        .filter(|kept| kept.moment.kind == kind)
        .map(|kept| kept.moment.at.0)
        .collect();
    at.sort_unstable_by(|a, b| b.cmp(a));
    let mut days: Vec<u64> = at.iter().map(|at| at / DAY_MS).collect();
    days.dedup();
    let mut what: Vec<String> = Vec::new();
    if counter == CounterKind::LongSkill {
        for kept in moments.iter().filter(|kept| kept.moment.kind == kind) {
            let name = kept
                .moment
                .words
                .strip_prefix("the skill ")
                .and_then(|rest| rest.split(" wrote ").next())
                .unwrap_or("a skill")
                .to_owned();
            if !what.contains(&name) && what.len() < SKILL_NAMES {
                what.push(name);
            }
        }
    }
    let found = Counter {
        id: String::new(),
        kind: counter,
        what,
        folder: None,
        runs: at.len() as u32,
        days: days.len() as u32,
        last: at.into_iter().take(KEPT_LAST).map(U64).collect(),
    };
    worth_showing(&found).then_some(found)
}

pub fn shown(
    commands: &[Counter],
    pairs: &[Counter],
    panels: &[Counter],
    moments: &[Kept],
) -> Vec<Counter> {
    let mut found: Vec<Counter> = commands
        .iter()
        .chain(pairs)
        .chain(panels)
        .filter(|counter| worth_showing(counter))
        .cloned()
        .collect();
    found.sort_by_key(|counter| std::cmp::Reverse((counter.days, counter.runs)));
    found.truncate(20);
    found.extend(from_moments(
        moments,
        MomentKind::OlderReply,
        CounterKind::OlderReply,
    ));
    found.extend(from_moments(
        moments,
        MomentKind::SkillOutput,
        CounterKind::LongSkill,
    ));
    for (at, counter) in found.iter_mut().enumerate() {
        counter.id = format!("c{}", at + 1);
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mozaic_tune::Moment;

    const DAY: u64 = DAY_MS;

    fn line(text: &str) -> Vec<String> {
        vec![text.to_owned()]
    }

    #[test]
    fn a_counter_counts_runs_and_the_days_they_were_on_and_keeps_the_latest_five() {
        let mut counters = Vec::new();
        for ts in [1, 2, DAY + 3, DAY + 4, 2 * DAY, 3 * DAY, 4 * DAY] {
            bump(
                &mut counters,
                10,
                CounterKind::Command,
                line("jis restart"),
                Some("/work".to_owned()),
                ts,
            );
        }
        assert_eq!(counters.len(), 1);
        assert_eq!(counters[0].runs, 7);
        assert_eq!(counters[0].days, 5);
        let last: Vec<u64> = counters[0].last.iter().map(|at| at.0).collect();
        assert_eq!(last, [4 * DAY, 3 * DAY, 2 * DAY, DAY + 4, DAY + 3]);
        assert_eq!(counters[0].folder.as_deref(), Some("/work"));
    }

    #[test]
    fn counters_stay_bounded_and_the_least_recent_goes() {
        let mut counters = Vec::new();
        for n in 0..20u64 {
            bump(
                &mut counters,
                5,
                CounterKind::Command,
                line(&format!("cmd {n}")),
                None,
                n + 1,
            );
        }
        assert_eq!(counters.len(), 5);
        assert!(counters.iter().all(|counter| latest(counter) > 15));
    }

    #[test]
    fn only_what_recurs_is_shown_and_numbered_and_panels_need_three_days() {
        let mut commands = Vec::new();
        let mut panels = Vec::new();
        for ts in [1, DAY, 2 * DAY] {
            bump(
                &mut commands,
                10,
                CounterKind::Command,
                line("jis restart"),
                None,
                ts,
            );
        }
        for ts in [1, DAY] {
            bump(
                &mut panels,
                10,
                CounterKind::Panel,
                line("mozaic:git"),
                None,
                ts,
            );
        }
        bump(
            &mut commands,
            10,
            CounterKind::Command,
            line("once only"),
            None,
            5,
        );
        let two_days = shown(&commands, &[], &panels, &[]);
        assert_eq!(two_days.len(), 1);
        assert_eq!(two_days[0].id, "c1");
        bump(
            &mut panels,
            10,
            CounterKind::Panel,
            line("mozaic:git"),
            None,
            2 * DAY,
        );
        let three_days = shown(&commands, &[], &panels, &[]);
        assert_eq!(three_days.len(), 2);
        assert_eq!(three_days[1].id, "c2");
    }

    #[test]
    fn skills_that_printed_a_lot_and_older_replies_are_counted_from_the_moments() {
        let moment = |kind, words: &str, at| Kept {
            id: 1,
            moment: Moment {
                kind,
                terminal: "t".to_owned(),
                folder: None,
                turn: 1,
                at: U64(at),
                words: words.to_owned(),
                before: None,
                marks: Vec::new(),
            },
        };
        let moments = [
            moment(
                MomentKind::SkillOutput,
                "the skill pr-tour wrote 4000 characters",
                1,
            ),
            moment(
                MomentKind::SkillOutput,
                "the skill pr-tour wrote 3000 characters",
                DAY,
            ),
            moment(
                MomentKind::SkillOutput,
                "the skill pr-score wrote 2000 characters",
                2 * DAY,
            ),
            moment(MomentKind::OlderReply, "sent an excerpt", 1),
        ];
        let shown = shown(&[], &[], &[], &moments);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].kind, CounterKind::LongSkill);
        assert_eq!(shown[0].what, ["pr-tour", "pr-score"]);
        assert_eq!((shown[0].runs, shown[0].days), (3, 3));
    }
}
