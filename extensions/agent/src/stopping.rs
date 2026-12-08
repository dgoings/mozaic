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

#[cfg(test)]
mod tests {
    use super::*;

    fn idle() -> Standing {
        Standing {
            resumable: true,
            ..Standing::default()
        }
    }

    #[test]
    fn an_idle_session_that_can_resume_stops_and_anything_else_is_refused_with_why() {
        assert_eq!(refusal(&idle(), "Claude"), None);
        let refused = |standing: Standing| refusal(&standing, "Claude").unwrap();
        assert_eq!(
            refused(Standing {
                starting: true,
                ..idle()
            }),
            "Wait for Claude to start first"
        );
        assert_eq!(
            refused(Standing {
                running: true,
                ..idle()
            }),
            "Stop Claude's turn first"
        );
        assert_eq!(
            refused(Standing {
                asking: true,
                ..idle()
            }),
            "Claude is waiting on you"
        );
        assert_eq!(
            refused(Standing {
                watched: true,
                ..idle()
            }),
            "A command Claude ran is still running"
        );
        assert_eq!(
            refused(Standing {
                busy: true,
                ..idle()
            }),
            "Claude is still working"
        );
        assert!(refused(Standing::default()).contains("can't resume"));
    }
}
