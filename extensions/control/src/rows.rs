use mozaic_agent::{SessionRow, SessionState};
use mozaic_attention::{Severity as Kind, Signal};
use mozaic_wit_json::U64;

use crate::clock;
use crate::mozaic_control::{ControlSeen, NeedAction, NeedRow, Severity, ThreadRow, ThreadState};

pub const MOST_ROWS: usize = 200;
const AGENT: &str = mozaic_agent::PACKAGE;

fn rank(severity: Severity) -> u8 {
    match severity {
        Severity::Bad => 0,
        Severity::Warn => 1,
        Severity::Info => 2,
        Severity::Ok => 3,
    }
}

fn severity(kind: Kind) -> Severity {
    match kind {
        Kind::Bad => Severity::Bad,
        Kind::Warn => Severity::Warn,
        Kind::Info => Severity::Info,
        Kind::Ok => Severity::Ok,
    }
}

fn need(signal: &Signal) -> NeedRow {
    NeedRow {
        source: signal.source.clone(),
        key: signal.key.clone(),
        severity: severity(signal.severity),
        title: signal.title.clone(),
        panel: signal.panel.clone(),
        workspace: signal.workspace.clone(),
        actions: signal
            .actions
            .iter()
            .map(|action| NeedAction {
                label: action.label.clone(),
                strm: action.strm.clone(),
                request: action.request.clone(),
                payload: action.payload.clone(),
            })
            .collect(),
    }
}

fn needs(signals: &[Signal]) -> Vec<NeedRow> {
    let mut rows: Vec<NeedRow> = signals.iter().rev().map(need).collect();
    rows.sort_by_key(|row| rank(row.severity));
    rows.truncate(MOST_ROWS);
    rows
}

fn named(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

fn state(state: SessionState) -> ThreadState {
    match state {
        SessionState::Live => ThreadState::Live,
        SessionState::Stopped => ThreadState::Stopped,
        SessionState::Ended => ThreadState::Ended,
        SessionState::Failed => ThreadState::Failed,
    }
}

fn waits_on_you(session: &SessionRow, needs: &[NeedRow]) -> bool {
    session.state == SessionState::Live
        && needs.iter().any(|need| {
            need.source == AGENT && need.panel.as_deref() == Some(session.strm.as_str())
        })
}

fn thread(session: &SessionRow, needs: &[NeedRow], offset: i32, now: u64) -> ThreadRow {
    ThreadRow {
        strm: session.strm.clone(),
        panel: named(&session.panel),
        workspace: named(&session.workspace),
        provider: session.provider.clone(),
        provider_name: session.provider_name.clone(),
        place: session.place.clone(),
        state: state(session.state),
        since: U64(session.since.0),
        since_text: clock::since(session.since.0, now, offset),
        reason: session.reason.clone(),
        waiting: waits_on_you(session, needs),
    }
}

pub fn seen(signals: &[Signal], sessions: &[SessionRow], offset: i32, now: u64) -> ControlSeen {
    let needs = needs(signals);
    let threads = sessions
        .iter()
        .take(MOST_ROWS)
        .map(|session| thread(session, &needs, offset, now))
        .collect();
    ControlSeen { needs, threads }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const NOW: u64 = 1_796_738_520_000;

    fn signals() -> Vec<Signal> {
        serde_json::from_value(json!([
            {"source": "mozaic:terminal", "key": "make", "severity": "info", "title": "make stopped",
             "panel": "panel:b", "workspace": null, "actions": [], "raisedAt": "10"},
            {"source": "mozaic:agent", "key": "ask-1", "severity": "warn", "title": "Claude needs your approval",
             "panel": "panel:a", "workspace": "Main",
             "actions": [{"label": "Allow", "strm": "panel:a", "request": "mozaic:agent/answer-ask", "payload": "{}"}],
             "raisedAt": "20"},
            {"source": "mozaic:terminal", "key": "test", "severity": "bad", "title": "npm test failed",
             "panel": null, "workspace": null, "actions": [], "raisedAt": "5"},
        ]))
        .unwrap()
    }

    fn sessions() -> Vec<SessionRow> {
        serde_json::from_value(json!([
            {"strm": "panel:a", "panel": "home", "workspace": "Main", "provider": "claude",
             "providerName": "Claude", "place": null, "state": "live", "since": NOW.to_string(),
             "reason": null, "cost": null},
            {"strm": "panel:b", "panel": "", "workspace": "", "provider": "ds9/box",
             "providerName": "Claude in box", "place": "sandbox box · laptop", "state": "stopped",
             "since": (NOW - 86_400_000).to_string(), "reason": "you stopped it", "cost": null},
        ]))
        .unwrap()
    }

    #[test]
    fn needs_come_worst_first_and_a_live_session_with_an_agent_signal_waits_on_you() {
        let seen = seen(&signals(), &sessions(), 0, NOW);
        let titles: Vec<&str> = seen.needs.iter().map(|need| need.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "npm test failed",
                "Claude needs your approval",
                "make stopped"
            ]
        );
        assert_eq!(seen.needs[1].actions[0].label, "Allow");
        assert_eq!(seen.needs[1].actions[0].strm, "panel:a");
        let waiting: Vec<bool> = seen.threads.iter().map(|thread| thread.waiting).collect();
        assert_eq!(waiting, [true, false]);
    }

    #[test]
    fn a_session_the_terminal_couldnt_be_found_for_has_no_panel_and_its_time_is_said_with_its_day()
    {
        let seen = seen(&signals(), &sessions(), 0, NOW);
        assert_eq!(seen.threads[1].panel, None);
        assert_eq!(seen.threads[1].workspace, None);
        assert_eq!(seen.threads[0].panel.as_deref(), Some("home"));
        assert_eq!(seen.threads[0].workspace.as_deref(), Some("Main"));
        assert_eq!(seen.threads[1].since_text, "Dec 7 14:02");
        assert_eq!(seen.threads[1].reason.as_deref(), Some("you stopped it"));
        assert_eq!(seen.threads[0].since_text, "14:02");
    }

    #[test]
    fn the_same_lists_twice_make_rows_that_are_equal_so_nothing_is_recorded_again() {
        let first = seen(&signals(), &sessions(), -300, NOW);
        let again = seen(&signals(), &sessions(), -300, NOW + 60_000);
        assert_eq!(first, again);
    }

    #[test]
    fn at_most_200_rows_of_each_are_kept() {
        let one = &sessions()[0];
        let many: Vec<SessionRow> = (0..250).map(|_| one.clone()).collect();
        let manys: Vec<Signal> = (0..250).map(|_| signals()[0].clone()).collect();
        let seen = seen(&manys, &many, 0, NOW);
        assert_eq!(
            (seen.needs.len(), seen.threads.len()),
            (MOST_ROWS, MOST_ROWS)
        );
    }
}
