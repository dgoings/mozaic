use mozaic_terminal::Block;
use mozaic_ui::{Progress, RunState};

pub const MOST: u32 = 50;
pub const STOPPED_BY_YOU: [i32; 2] = [130, 143];

pub fn status(block: &Block) -> String {
    if !block.finished {
        return "still running".into();
    }
    let seconds = block.duration_ms.0 as f64 / 1000.0;
    let ended = match (block.stopped, block.exit_code) {
        (true, _) => "stopped".to_owned(),
        (false, Some(code)) => format!("exit {code}"),
        (false, None) => "ended".to_owned(),
    };
    format!("{ended} after {seconds:.1}s, {} lines", block.lines)
}

fn standing(state: RunState, label: &str, reason: Option<String>, block: &Block) -> Progress {
    Progress {
        state,
        label: label.to_owned(),
        reason,
        since: None,
        doing: Some(block.command.clone()),
        heard: None,
        quiet_after: None,
        step: None,
        plan: None,
        counts_to: None,
        agent_name: None,
    }
}

pub fn progress(block: &Block) -> Option<Progress> {
    if !block.finished {
        return Some(Progress {
            since: Some(block.started_at),
            ..standing(RunState::Working, "Running", None, block)
        });
    }
    match (block.stopped, block.exit_code) {
        (false, Some(code)) if code != 0 && !STOPPED_BY_YOU.contains(&code) => Some(standing(
            RunState::Failed,
            "Failed",
            Some(format!("exit {code}")),
            block,
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use mozaic_wit_json::U64;

    use super::*;

    #[test]
    fn a_command_reads_as_how_it_ended_and_how_long_it_took() {
        let block = Block {
            block: U64(7),
            session: U64(1),
            command: "npm test".into(),
            cwd: "/repo".into(),
            finished: true,
            stopped: false,
            exit_code: Some(1),
            duration_ms: U64(4300),
            lines: 12,
            dropped: 0,
            pages: Vec::new(),
            styled_command: None,
            started_at: U64(0),
        };
        assert_eq!(status(&block), "exit 1 after 4.3s, 12 lines");
        assert_eq!(
            status(&Block {
                stopped: true,
                ..block.clone()
            }),
            "stopped after 4.3s, 12 lines"
        );
        assert_eq!(
            status(&Block {
                finished: false,
                ..block
            }),
            "still running"
        );
    }

    fn ended(exit_code: Option<i32>, stopped: bool) -> Block {
        Block {
            block: U64(7),
            session: U64(1),
            command: "bun test".into(),
            cwd: "/repo".into(),
            finished: true,
            stopped,
            exit_code,
            duration_ms: U64(4300),
            lines: 12,
            dropped: 0,
            pages: Vec::new(),
            styled_command: None,
            started_at: U64(5),
        }
    }

    #[test]
    fn a_running_command_is_working_since_it_started() {
        let running = Block {
            finished: false,
            exit_code: None,
            ..ended(None, false)
        };
        let progress = progress(&running).unwrap();
        assert_eq!(progress.state, RunState::Working);
        assert_eq!(progress.label, "Running");
        assert_eq!(progress.since, Some(U64(5)));
        assert_eq!(progress.doing.as_deref(), Some("bun test"));
    }

    #[test]
    fn a_command_that_failed_says_its_exit_code() {
        let progress = progress(&ended(Some(1), false)).unwrap();
        assert_eq!(progress.state, RunState::Failed);
        assert_eq!(progress.label, "Failed");
        assert_eq!(progress.reason.as_deref(), Some("exit 1"));
        assert_eq!(progress.since, None);
    }

    #[test]
    fn a_command_that_finished_well_or_was_stopped_has_no_state() {
        assert!(progress(&ended(Some(0), false)).is_none());
        assert!(progress(&ended(None, false)).is_none());
        assert!(progress(&ended(Some(1), true)).is_none());
        assert!(progress(&ended(Some(130), false)).is_none());
        assert!(progress(&ended(Some(143), false)).is_none());
    }
}
