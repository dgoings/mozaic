use mozaic_ui::Printed;

use crate::mozaic_agent::{SessionRow, SessionState};

const REASON_AT: usize = 200;
const SECOND_MS: u64 = 1_000;
const MINUTE_MS: u64 = 60 * SECOND_MS;
const HOUR_MS: u64 = 60 * MINUTE_MS;
const DAY_MS: u64 = 24 * HOUR_MS;

pub fn short_reason(reason: &str) -> String {
    match reason.char_indices().nth(REASON_AT) {
        Some((at, _)) => format!("{}…", &reason[..at]),
        None => reason.to_owned(),
    }
}

pub fn live(rows: Vec<SessionRow>) -> Vec<String> {
    rows.into_iter()
        .filter(|row| row.state == SessionState::Live)
        .map(|row| row.strm)
        .collect()
}

pub fn not_running(live: &[String], running: impl Fn(&str) -> bool) -> Vec<String> {
    live.iter().filter(|strm| !running(strm)).cloned().collect()
}

fn state_name(state: SessionState) -> &'static str {
    match state {
        SessionState::Live => "live",
        SessionState::Stopped => "stopped",
        SessionState::Ended => "ended",
        SessionState::Failed => "failed",
    }
}

fn ago(now: u64, since: u64) -> String {
    let elapsed = now.saturating_sub(since);
    match elapsed {
        0..MINUTE_MS => "just now".to_owned(),
        MINUTE_MS..HOUR_MS => format!("{}m ago", elapsed / MINUTE_MS),
        HOUR_MS..DAY_MS => format!("{}h ago", elapsed / HOUR_MS),
        _ => format!("{}d ago", elapsed / DAY_MS),
    }
}

fn line(row: &SessionRow, now: u64) -> String {
    let panel = if row.panel.is_empty() {
        &row.strm
    } else {
        &row.panel
    };
    format!(
        "{panel} · {} · {} · {}\n",
        row.provider_name,
        state_name(row.state),
        ago(now, row.since.0)
    )
}

pub fn printed(rows: &[SessionRow], args: &[String], now: u64) -> Result<Printed, String> {
    let json = match args {
        [] => false,
        [flag] if flag == "--json" => true,
        _ => return Err("mozaic threads takes only --json".to_owned()),
    };
    let text = if json {
        let mut text = serde_json::to_string(rows).map_err(|error| error.to_string())?;
        text.push('\n');
        text
    } else {
        rows.iter().map(|row| line(row, now)).collect()
    };
    Ok(Printed { text, code: 0 })
}

#[cfg(test)]
mod tests {
    use mozaic_wit_json::U64;
    use serde_json::{Value, json};

    use super::*;

    fn row(strm: &str, panel: &str, state: SessionState, since: u64) -> SessionRow {
        SessionRow {
            strm: strm.to_owned(),
            panel: panel.to_owned(),
            workspace: "Build".to_owned(),
            provider: "claude".to_owned(),
            provider_name: "Claude".to_owned(),
            place: Some("sandbox ds9-x, cloud".to_owned()),
            state,
            since: U64(since),
            reason: None,
            cost: None,
        }
    }

    #[test]
    fn each_session_is_a_line_with_its_panel_provider_state_and_how_long_ago_it_changed() {
        let now = 10 * DAY_MS;
        let rows = [
            row(
                "terminal:1",
                "mozaic",
                SessionState::Live,
                now - 5 * MINUTE_MS,
            ),
            row("terminal:2", "", SessionState::Failed, now - 3 * HOUR_MS),
            row("terminal:3", "notes", SessionState::Ended, now - 2 * DAY_MS),
            row(
                "terminal:4",
                "docs",
                SessionState::Stopped,
                now - 10 * SECOND_MS,
            ),
        ];
        let printed = printed(&rows, &[], now).unwrap();
        assert_eq!(
            printed.text,
            "mozaic · Claude · live · 5m ago\n\
             terminal:2 · Claude · failed · 3h ago\n\
             notes · Claude · ended · 2d ago\n\
             docs · Claude · stopped · just now\n"
        );
        assert_eq!(printed.code, 0);
    }

    #[test]
    fn json_is_the_rows_as_the_query_answers_them_and_nothing_else_is_taken() {
        let rows = [row(
            "terminal:1",
            "mozaic",
            SessionState::Live,
            1_700_000_000_000,
        )];
        let printed = printed(&rows, &["--json".to_owned()], 0).unwrap();
        let parsed: Value = serde_json::from_str(&printed.text).unwrap();
        assert_eq!(
            parsed,
            json!([{
                "strm": "terminal:1", "panel": "mozaic", "workspace": "Build",
                "provider": "claude", "providerName": "Claude",
                "place": "sandbox ds9-x, cloud", "state": "live",
                "since": "1700000000000", "reason": null, "cost": null
            }])
        );
        assert!(printed.text.ends_with('\n'));
        assert_eq!(
            super::printed(&rows, &["--wide".to_owned()], 0).unwrap_err(),
            "mozaic threads takes only --json"
        );
        assert_eq!(super::printed(&[], &[], 0).unwrap().text, "");
    }

    #[test]
    fn a_live_row_whose_session_didnt_come_back_after_a_restart_is_the_one_to_mark_down() {
        let rows = vec![
            row("terminal:1", "mozaic", SessionState::Live, 0),
            row("terminal:2", "notes", SessionState::Ended, 0),
            row("terminal:3", "docs", SessionState::Live, 0),
        ];
        let live = live(rows);
        assert_eq!(live, ["terminal:1", "terminal:3"]);
        assert_eq!(
            not_running(&live, |strm| strm == "terminal:1"),
            ["terminal:3"]
        );
    }

    #[test]
    fn a_long_reason_is_cut_to_a_short_one() {
        let long = "x".repeat(500);
        assert_eq!(short_reason(&long).chars().count(), REASON_AT + 1);
        assert_eq!(short_reason("it ended"), "it ended");
    }
}
