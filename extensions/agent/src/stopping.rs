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

pub fn idle_reason(seconds: u32) -> String {
    if seconds < 60 {
        return format!("idle for {seconds} s");
    }
    format!("idle for {} min", seconds.saturating_add(30) / 60)
}

pub fn resumes_at_start(setting: ResumeAtStart, cut_off: bool) -> bool {
    setting == ResumeAtStart::All || cut_off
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
