use crate::mozaic_agent::ResumeAtStart;

#[derive(Default)]
pub struct Standing {
    pub starting: bool,
    pub resumable: bool,
    pub running: bool,
    pub busy: bool,
    pub asking: bool,
    pub watched: bool,
}

pub fn refusal(standing: &Standing, name: &str) -> Option<String> {
    if standing.starting {
        return Some(format!("Wait for {name} to start first"));
    }
    if standing.running {
        return Some(format!("Stop {name}'s turn first"));
    }
    if standing.asking {
        return Some(format!("{name} is waiting on you"));
    }
    if standing.watched {
        return Some(format!("A command {name} ran is still running"));
    }
    if standing.busy {
        return Some(format!("{name} is still working"));
    }
    if !standing.resumable {
        return Some(format!(
            "{name} can't resume a conversation, so stopping it would lose this one"
        ));
    }
    None
}

#[derive(Default)]
pub struct Activity {
    pub turn: bool,
    pub subagent: bool,
    pub question: bool,
    pub approval: bool,
    pub watched: bool,
    pub carry_on: bool,
    pub queued: bool,
}

pub fn idle(activity: &Activity) -> bool {
    !(activity.turn
        || activity.subagent
        || activity.question
        || activity.approval
        || activity.watched
        || activity.carry_on
        || activity.queued)
}

pub fn stops_when_idle(activity: &Activity, resumable: bool) -> bool {
    resumable && idle(activity)
}

pub fn idle_stop_ms(seconds: u32) -> Option<u32> {
    (seconds > 0).then(|| seconds.saturating_mul(1000))
}

pub fn idle_stop_in(seconds: u32, quiet_ms: u64) -> Option<u32> {
    idle_stop_ms(seconds).map(|ms| ms.saturating_sub(u32::try_from(quiet_ms).unwrap_or(u32::MAX)))
}

pub fn idle_reason(seconds: u32) -> String {
    if seconds < 60 {
        return format!("idle for {seconds} s");
    }
    format!("idle for {} min", seconds.saturating_add(30) / 60)
}

pub fn resumes_at_start(setting: ResumeAtStart, cut_off: bool) -> bool {
    setting == ResumeAtStart::All || cut_off
}

pub const PRESSED_AFTER_MS: u64 = 60_000;

pub struct Live {
    pub strm: String,
    pub idle: bool,
    pub quiet_ms: u64,
}

pub fn room(cap: u32, starting: bool) -> Option<usize> {
    (cap > 0).then(|| usize::try_from(cap).unwrap_or(usize::MAX) - usize::from(starting))
}

pub fn over_cap(live: usize, cap: u32) -> bool {
    cap > 0 && live > usize::try_from(cap).unwrap_or(usize::MAX)
}

pub fn give_way(live: &[Live], keep: usize) -> Vec<&str> {
    let mut idle: Vec<&Live> = live.iter().filter(|each| each.idle).collect();
    idle.sort_by_key(|each| std::cmp::Reverse(each.quiet_ms));
    idle.iter()
        .take(live.len().saturating_sub(keep))
        .map(|each| each.strm.as_str())
        .collect()
}

pub fn under_pressure(live: &[Live]) -> Vec<&str> {
    let mut pressed: Vec<&Live> = live
        .iter()
        .filter(|each| each.idle && each.quiet_ms >= PRESSED_AFTER_MS)
        .collect();
    pressed.sort_by_key(|each| std::cmp::Reverse(each.quiet_ms));
    pressed.iter().map(|each| each.strm.as_str()).collect()
}

pub fn working_over(live: usize, cap: u32) -> String {
    format!("{live} sessions are working, over your {cap}")
}

pub fn gave_way(name: &str, folder: &str, cap: u32) -> String {
    format!(
        "Stopped {name} in {folder}, the session idle longest, to keep to your {cap} live sessions. It picks up again when you type."
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quiet() -> Activity {
        Activity::default()
    }

    #[test]
    fn a_session_with_nothing_going_on_is_idle() {
        assert!(idle(&quiet()));
    }

    #[test]
    fn a_running_turn_keeps_a_session_from_idling() {
        assert!(!idle(&Activity {
            turn: true,
            ..quiet()
        }));
    }

    #[test]
    fn a_working_subagent_keeps_a_session_from_idling() {
        assert!(!idle(&Activity {
            subagent: true,
            ..quiet()
        }));
    }

    #[test]
    fn an_open_question_keeps_a_session_from_idling() {
        assert!(!idle(&Activity {
            question: true,
            ..quiet()
        }));
    }

    #[test]
    fn an_open_approval_keeps_a_session_from_idling() {
        assert!(!idle(&Activity {
            approval: true,
            ..quiet()
        }));
    }

    #[test]
    fn a_watched_command_keeps_a_session_from_idling() {
        assert!(!idle(&Activity {
            watched: true,
            ..quiet()
        }));
    }

    #[test]
    fn a_pending_carry_on_keeps_a_session_from_idling() {
        assert!(!idle(&Activity {
            carry_on: true,
            ..quiet()
        }));
    }

    #[test]
    fn a_queued_prompt_keeps_a_session_from_idling() {
        assert!(!idle(&Activity {
            queued: true,
            ..quiet()
        }));
    }

    #[test]
    fn an_idle_session_that_cannot_resume_is_never_stopped() {
        assert!(stops_when_idle(&quiet(), true));
        assert!(!stops_when_idle(&quiet(), false));
        assert!(!stops_when_idle(
            &Activity {
                turn: true,
                ..quiet()
            },
            true
        ));
    }

    #[test]
    fn the_idle_timer_runs_only_when_set_and_stays_within_a_timer() {
        assert_eq!(idle_stop_ms(0), None);
        assert_eq!(idle_stop_ms(900), Some(900_000));
        assert_eq!(idle_stop_ms(u32::MAX), Some(u32::MAX));
    }

    #[test]
    fn an_idle_stop_says_how_long_the_session_was_idle() {
        assert_eq!(idle_reason(900), "idle for 15 min");
        assert_eq!(idle_reason(90), "idle for 2 min");
        assert_eq!(idle_reason(30), "idle for 30 s");
    }

    #[test]
    fn at_start_every_open_session_resumes_or_only_those_a_restart_cut_off() {
        assert!(resumes_at_start(ResumeAtStart::All, false));
        assert!(resumes_at_start(ResumeAtStart::All, true));
        assert!(resumes_at_start(ResumeAtStart::CutOff, true));
        assert!(!resumes_at_start(ResumeAtStart::CutOff, false));
    }

    fn live(strm: &str, idle: bool, quiet_ms: u64) -> Live {
        Live {
            strm: strm.to_owned(),
            idle,
            quiet_ms,
        }
    }

    #[test]
    fn at_the_cap_the_session_idle_longest_gives_way_and_a_working_one_never_does() {
        let sessions = [
            live("terminal:a", true, 5_000),
            live("terminal:b", false, 900_000),
            live("terminal:c", true, 60_000),
            live("terminal:d", true, 1_000),
        ];
        assert_eq!(give_way(&sessions, 3), ["terminal:c"]);
        let working = [
            live("terminal:a", false, 900_000),
            live("terminal:b", false, 5),
        ];
        assert!(give_way(&working, 0).is_empty());
        assert!(give_way(&[], 0).is_empty());
    }

    #[test]
    fn over_the_cap_as_many_idle_sessions_give_way_as_it_takes_idle_longest_first() {
        let sessions = [
            live("terminal:a", true, 5_000),
            live("terminal:b", false, 900_000),
            live("terminal:c", true, 60_000),
            live("terminal:d", true, 1_000),
            live("terminal:e", true, 30_000),
        ];
        assert_eq!(room(4, false), Some(4));
        assert_eq!(give_way(&sessions, 4), ["terminal:c"]);
        assert_eq!(room(4, true), Some(3));
        assert_eq!(give_way(&sessions, 3), ["terminal:c", "terminal:e"]);
        let every_idle = ["terminal:c", "terminal:e", "terminal:a", "terminal:d"];
        assert_eq!(give_way(&sessions, 1), every_idle);
        assert_eq!(room(1, true), Some(0));
        assert_eq!(give_way(&sessions, 0), every_idle);
        assert!(give_way(&sessions, 5).is_empty());
        assert_eq!(room(0, false), None);
        assert_eq!(room(0, true), None);
    }

    #[test]
    fn an_idle_stop_counts_from_when_the_session_went_quiet() {
        assert_eq!(idle_stop_in(0, 10), None);
        assert_eq!(idle_stop_in(60, 0), Some(60_000));
        assert_eq!(idle_stop_in(60, 45_000), Some(15_000));
        assert_eq!(idle_stop_in(60, 360_000), Some(0));
        assert_eq!(idle_stop_in(60, u64::MAX), Some(0));
    }

    #[test]
    fn the_cap_counts_the_sessions_already_running_and_zero_never_caps() {
        assert!(!over_cap(4, 4));
        assert!(over_cap(5, 4));
        assert!(!over_cap(5, 0));
        assert_eq!(working_over(5, 4), "5 sessions are working, over your 4");
        assert_eq!(
            gave_way("Claude", "api", 4),
            "Stopped Claude in api, the session idle longest, to keep to your 4 live sessions. It picks up again when you type."
        );
    }

    #[test]
    fn under_pressure_every_session_idle_a_minute_or_more_stops_oldest_first_and_no_working_one() {
        let sessions = [
            live("terminal:a", true, 61_000),
            live("terminal:b", false, 900_000),
            live("terminal:c", true, 59_999),
            live("terminal:d", true, 600_000),
            live("terminal:e", true, 60_000),
        ];
        assert_eq!(
            under_pressure(&sessions),
            ["terminal:d", "terminal:a", "terminal:e"]
        );
        assert!(under_pressure(&[live("terminal:a", false, 900_000)]).is_empty());
    }

    fn camel(kebab: &str) -> String {
        let mut words = kebab.split('-');
        let first = words.next().unwrap_or_default().to_owned();
        words.fold(first, |mut camel, word| {
            let mut letters = word.chars();
            if let Some(initial) = letters.next() {
                camel.extend(initial.to_uppercase());
                camel.push_str(letters.as_str());
            }
            camel
        })
    }

    fn json(value: &toml::Value) -> serde_json::Value {
        match value {
            toml::Value::String(text) => serde_json::Value::String(camel(text)),
            other => serde_json::to_value(other).unwrap(),
        }
    }

    fn presets() -> Vec<(String, toml::Table)> {
        let manifest: toml::Table = include_str!("../mozaic.toml").parse().unwrap();
        manifest["preset"]
            .as_array()
            .unwrap()
            .iter()
            .map(|preset| {
                (
                    preset["id"].as_str().unwrap().to_owned(),
                    preset["settings"].as_table().unwrap().clone(),
                )
            })
            .collect()
    }

    #[test]
    fn every_preset_names_only_settings_that_exist_with_values_they_take() {
        use crate::mozaic_agent::{MemoryPressure, SETTINGS_DEFAULTS, Settings};
        let defaults: serde_json::Value = serde_json::from_str(SETTINGS_DEFAULTS).unwrap();
        let applied = |settings: &toml::Table| -> Settings {
            let mut applied = defaults.clone();
            for (name, value) in settings {
                applied[camel(name)] = json(value);
            }
            serde_json::from_value(applied).unwrap()
        };
        let presets = presets();
        for (id, settings) in &presets {
            for name in settings.keys() {
                assert!(
                    defaults.get(camel(name)).is_some(),
                    "preset `{id}` names `{name}`, which isn't a setting"
                );
            }
            applied(settings);
        }
        let light = &presets.iter().find(|(id, _)| id == "light").unwrap().1;
        let light = applied(light);
        assert_eq!(light.stop_idle_after, 900);
        assert_eq!(light.resume_at_start, ResumeAtStart::CutOff);
        assert_eq!(light.live_sessions, 4);
        assert_eq!(light.stop_under_pressure, MemoryPressure::Warning);
        let today = Settings::defaults();
        assert_eq!(today.stop_idle_after, 0);
        assert_eq!(today.resume_at_start, ResumeAtStart::All);
        assert_eq!(today.live_sessions, 0);
        assert_eq!(today.stop_under_pressure, MemoryPressure::Off);
    }

    fn ready() -> Standing {
        Standing {
            resumable: true,
            ..Standing::default()
        }
    }

    #[test]
    fn an_idle_session_that_can_resume_stops_and_anything_else_is_refused_with_why() {
        assert_eq!(refusal(&ready(), "Claude"), None);
        let refused = |standing: Standing| refusal(&standing, "Claude").unwrap();
        assert_eq!(
            refused(Standing {
                starting: true,
                ..ready()
            }),
            "Wait for Claude to start first"
        );
        assert_eq!(
            refused(Standing {
                running: true,
                ..ready()
            }),
            "Stop Claude's turn first"
        );
        assert_eq!(
            refused(Standing {
                asking: true,
                ..ready()
            }),
            "Claude is waiting on you"
        );
        assert_eq!(
            refused(Standing {
                watched: true,
                ..ready()
            }),
            "A command Claude ran is still running"
        );
        assert_eq!(
            refused(Standing {
                busy: true,
                ..ready()
            }),
            "Claude is still working"
        );
        assert!(refused(Standing::default()).contains("can't resume"));
    }
}
