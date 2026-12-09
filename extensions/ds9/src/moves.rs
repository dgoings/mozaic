#![cfg_attr(not(feature = "reactor"), allow(dead_code))]

use serde_json::{Value, json};

use crate::boxes::{side_name, side_word};
use crate::making::WORKSPACE;
use crate::mozaic_ds9::{MoveStage, MoveState, MoveTrouble, Sandbox, Side};

pub const MOVE: &str = "move";
pub const SIGN_IN: &str = "sign-in";
pub const MOST_MOVING: usize = 2;
pub const MOST_ASKING: usize = 3;
pub const WARN_BEFORE_MS: i64 = 30 * 60_000;
pub const MOVING: &str = "moving";
pub const UNCLEAR: &str = "unclear";
pub const RUNNING: &str = "running";
pub const STOPPED: &str = "stopped";
const FORBIDDEN: [&str; 2] = ["rm", "--force"];
const NO_BACKUP: &str = "--no-backup";
const MOST_LISTED: usize = 5;
const MOST_LINE: usize = 200;
const MOST_SAID: usize = 120;
const SIGN_IN_TIMEOUT: &str = "2m";
pub const CLAUDE_CODE: &str = "for c in \"${HOME:-/home/agent}\"/.mozaic/ds9/runtime/*/node_modules/@anthropic-ai/claude-agent-sdk-linux-*/claude; do [ -x \"$c\" ] && exec \"$c\" -p 'Reply with ok' --max-turns 1 </dev/null; done; echo 'no Claude Code in its runtime' >&2; exit 127";

pub fn other(side: Side) -> Side {
    match side {
        Side::Laptop => Side::Cloud,
        Side::Cloud => Side::Laptop,
    }
}

pub fn there(side: Side) -> String {
    format!("the {}", side_name(side))
}

pub fn going(to: Side) -> String {
    format!("moving to {}", there(to))
}

pub fn active(stage: MoveStage) -> bool {
    matches!(
        stage,
        MoveStage::Asked | MoveStage::Planned | MoveStage::Moving | MoveStage::Checking
    )
}

pub fn picking(trouble: Option<MoveTrouble>) -> bool {
    matches!(trouble, Some(MoveTrouble::BothKept | MoveTrouble::Unsure))
}

pub fn move_args(name: &str, to: Side, ttl: &str, backup: bool) -> Vec<String> {
    let mut args: Vec<String> = ["move", name, "--to", side_word(to), "--json"]
        .map(str::to_owned)
        .to_vec();
    if to == Side::Cloud {
        args.extend(["--ttl".to_owned(), ttl.to_owned()]);
    }
    if !backup && to == Side::Laptop {
        args.push(NO_BACKUP.to_owned());
    }
    args
}

pub fn sign_in_args(name: &str, side: Side) -> Vec<String> {
    [
        "exec",
        name,
        &format!("--{}", side_word(side)),
        "--cwd",
        WORKSPACE,
        "--timeout",
        SIGN_IN_TIMEOUT,
        "--json",
        "--",
        "sh",
        "-c",
        CLAUDE_CODE,
    ]
    .map(str::to_owned)
    .to_vec()
}

pub fn needs_confirm(to: Side, last: Option<&MoveState>) -> bool {
    let planned =
        last.is_some_and(|state| state.stage == MoveStage::Planned && state.to == Side::Cloud);
    to == Side::Cloud && !planned
}

pub fn safe(argv: &[String]) -> Result<(), String> {
    if argv.iter().any(|arg| FORBIDDEN.contains(&arg.as_str())) {
        return Err(
            "Mozaic never removes a copy or passes --force when it moves a sandbox".to_owned(),
        );
    }
    Ok(())
}

pub fn room_to_move(moving: usize) -> Result<(), String> {
    if moving >= MOST_MOVING {
        return Err(format!(
            "Mozaic is already moving {MOST_MOVING} sandboxes: wait for one to finish"
        ));
    }
    Ok(())
}

pub fn room_to_ask(asking: usize) -> Result<(), String> {
    if asking >= MOST_ASKING {
        return Err(format!(
            "{MOST_ASKING} moves to the cloud are already waiting for you: answer one first"
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub backed_up: Vec<String>,
    pub interrupted: u32,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Moved(Report),
    Failed(MoveTrouble, String),
}

fn line(text: &str) -> String {
    let plain: String = text
        .trim()
        .chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect();
    let cut: String = plain.chars().take(MOST_LINE).collect();
    if plain.chars().count() > MOST_LINE {
        format!("{cut}…")
    } else {
        cut
    }
}

fn said_of(item: &Value) -> String {
    match item {
        Value::String(text) => line(text),
        Value::Object(fields) => ["message", "text", "path"]
            .iter()
            .find_map(|key| fields.get(*key).and_then(Value::as_str))
            .map_or_else(|| line(&item.to_string()), line),
        other => line(&other.to_string()),
    }
}

fn listed(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| items.iter().take(MOST_LISTED).map(said_of).collect())
        .unwrap_or_default()
}

fn last_object(out: &str) -> Option<Value> {
    out.lines().rev().find_map(|text| {
        serde_json::from_str::<Value>(text.trim())
            .ok()
            .filter(Value::is_object)
    })
}

pub fn report(out: &str) -> Report {
    let Some(value) = last_object(out) else {
        return Report {
            warnings: vec![
                "DS9 said the move worked, but Mozaic couldn't read its report".to_owned(),
            ],
            ..Report::default()
        };
    };
    let interrupted = match &value["interrupted"] {
        Value::Array(runs) => runs.len(),
        Value::Number(count) => count.as_u64().map_or(0, |count| count as usize),
        _ => 0,
    };
    Report {
        backed_up: listed(&value["backedUp"]),
        interrupted: u32::try_from(interrupted).unwrap_or(u32::MAX),
        warnings: listed(&value["warnings"]),
    }
}

pub fn outcome(ran: bool, ok: bool, out: &str, said: &str, to: Side) -> Outcome {
    if ok {
        return Outcome::Moved(report(out));
    }
    let said = said.trim().to_owned();
    if !ran {
        return Outcome::Failed(MoveTrouble::Refused, said);
    }
    let lower = said.to_lowercase();
    let backup_failed = lower.contains("backing up") && lower.contains("failed");
    let trouble = if lower.contains("left behind") {
        MoveTrouble::BothKept
    } else if lower.contains("may have happened") {
        MoveTrouble::Unsure
    } else if backup_failed && to == Side::Laptop {
        MoveTrouble::NoBackup
    } else if backup_failed
        || lower.contains("nothing was moved")
        || said.starts_with("No sandbox ")
    {
        MoveTrouble::Refused
    } else {
        MoveTrouble::Unsure
    };
    Outcome::Failed(trouble, said)
}

fn file(side: Side, state: &str, network: Option<&str>, to: Option<Side>) -> String {
    let mut saved = json!({ "side": side_word(side), "state": state });
    if let Some(network) = network {
        saved["network"] = json!(network);
    }
    if let Some(to) = to {
        saved["movingTo"] = json!(side_word(to));
    }
    saved.to_string()
}

pub fn moving_file(before: &Sandbox, to: Side) -> String {
    file(before.side, MOVING, before.network.as_deref(), Some(to))
}

pub fn unclear_file(before: &Sandbox, to: Side) -> String {
    file(before.side, UNCLEAR, before.network.as_deref(), Some(to))
}

pub fn arrived_file(side: Side, network: Option<&str>) -> String {
    file(side, RUNNING, network, None)
}

pub fn stopped_file(network: Option<&str>) -> String {
    file(Side::Cloud, STOPPED, network, None)
}

pub fn resting(state_file: &str) -> bool {
    serde_json::from_str::<Value>(state_file)
        .ok()
        .and_then(|value| value["state"].as_str().map(str::to_owned))
        .is_some_and(|state| state == MOVING || state == UNCLEAR)
}

fn last_line(text: &str) -> Option<&str> {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty())
}

fn capped(text: &str) -> String {
    let plain = line(text);
    let cut: String = plain.chars().take(MOST_SAID).collect();
    if plain.chars().count() > MOST_SAID {
        format!("{cut}…")
    } else {
        cut
    }
}

pub fn signed_in(ok: bool, out: &str, said: &str) -> (bool, String) {
    let value = last_object(out).unwrap_or(Value::Null);
    let stdout = value["stdout"].as_str().unwrap_or_default();
    let stderr = value["stderr"].as_str().unwrap_or_default();
    let answered =
        ok && value["exitCode"].as_i64() == Some(0) && stdout.to_lowercase().contains("ok");
    let text = if answered {
        last_line(stdout)
    } else {
        last_line(stderr).or_else(|| last_line(stdout))
    };
    (answered, capped(text.unwrap_or(said)))
}

pub fn ask_key(name: &str) -> String {
    format!("move-{name}")
}

pub fn limit_key(name: &str) -> String {
    format!("time-limit-{name}")
}

pub fn cost_question(name: &str) -> String {
    format!(
        "Move {name} to the cloud? A cloud sandbox costs money while it runs, until it stops at Settings → DS9's cloud time limit. DS9 backs it up first, and Claude's sessions in it carry on there."
    )
}

pub fn no_backup_question(name: &str) -> String {
    format!(
        "Move {name} to the laptop without a backup? Its files travel with it, but DS9 keeps no backup if the move goes wrong."
    )
}

pub fn limit_title(name: &str, at: Option<&str>) -> String {
    let when = at.map_or_else(|| "in 30 minutes".to_owned(), |at| format!("at {at}"));
    format!(
        "{name} stops {when}, at its time limit in the cloud. Move it to the laptop to keep working in it."
    )
}

pub fn limit_waits(at_ms: i64, now_ms: i64) -> (Option<i64>, i64) {
    let warn = at_ms - WARN_BEFORE_MS - now_ms;
    let stop = (at_ms - now_ms).max(0);
    ((now_ms < at_ms).then_some(warn.max(0)), stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sandbox(side: Side) -> Sandbox {
        Sandbox {
            name: "ds9-api-k3x9q".into(),
            side,
            state: "running".into(),
            network: Some("open".into()),
            agent: "claude".into(),
            stops_at: None,
            stops_soon: false,
        }
    }

    const MOVED: &str = r#"{"name":"ds9-api-k3x9q","from":"local","to":"cloud","backedUp":["/home/agent/workspace"],"skipped":[],"interrupted":[{"run":"r1","kind":"agent"}],"warnings":["No GitHub secret in the cloud: git push won't work there"]}"#;

    #[test]
    fn a_move_goes_to_ds9_move_with_the_cloud_time_limit_and_backs_up_unless_told_not_to_on_the_way_back()
     {
        assert_eq!(
            move_args("ds9-a", Side::Cloud, "8h", true),
            ["move", "ds9-a", "--to", "cloud", "--json", "--ttl", "8h"]
        );
        assert_eq!(
            move_args("ds9-a", Side::Laptop, "8h", true),
            ["move", "ds9-a", "--to", "local", "--json"]
        );
        assert_eq!(
            move_args("ds9-a", Side::Laptop, "8h", false),
            ["move", "ds9-a", "--to", "local", "--json", "--no-backup"]
        );
        assert_eq!(
            move_args("ds9-a", Side::Cloud, "8h", false),
            ["move", "ds9-a", "--to", "cloud", "--json", "--ttl", "8h"]
        );
    }

    #[test]
    fn no_argv_built_for_a_move_or_its_sign_in_check_holds_rm_or_force() {
        for to in [Side::Laptop, Side::Cloud] {
            for backup in [true, false] {
                let mut argv = vec!["ds9".to_owned()];
                argv.extend(move_args("ds9-a", to, "8h", backup));
                assert!(safe(&argv).is_ok(), "{argv:?}");
                assert!(!argv.iter().any(|arg| arg == "rm" || arg.contains("force")));
            }
            let check = sign_in_args("ds9-a", to);
            assert!(safe(&check).is_ok());
            assert!(!check.iter().any(|arg| arg.contains("force") || arg == "rm"));
        }
        assert!(safe(&["ds9".into(), "rm".into(), "ds9-a".into()]).is_err());
        assert!(safe(&["ds9".into(), "move".into(), "--force".into()]).is_err());
    }

    #[test]
    fn the_sign_in_check_runs_the_runtimes_claude_code_inside_the_sandbox_after_the_double_dash() {
        let args = sign_in_args("ds9-a", Side::Cloud);
        assert_eq!(args[..3], ["exec", "ds9-a", "--cloud"]);
        let split = args.iter().position(|arg| arg == "--").unwrap();
        assert!(args[..split].contains(&"--timeout".to_owned()));
        assert_eq!(args[split + 1..], ["sh", "-c", CLAUDE_CODE]);
        assert!(CLAUDE_CODE.contains("-p 'Reply with ok' --max-turns 1"));
        assert_eq!(sign_in_args("ds9-a", Side::Laptop)[2], "--local");
    }

    #[test]
    fn a_success_report_reads_as_moved_with_what_was_backed_up_stopped_and_warned() {
        assert_eq!(
            outcome(true, true, &format!("noise\n{MOVED}\n"), "", Side::Cloud),
            Outcome::Moved(Report {
                backed_up: vec!["/home/agent/workspace".into()],
                interrupted: 1,
                warnings: vec!["No GitHub secret in the cloud: git push won't work there".into()],
            })
        );
        let Outcome::Moved(unread) = outcome(true, true, "", "", Side::Cloud) else {
            panic!()
        };
        assert!(unread.warnings[0].contains("couldn't read"));
        let many = format!(
            r#"{{"warnings":[{}],"backedUp":[],"interrupted":3}}"#,
            vec![format!("\"{}\"", "w".repeat(500)); 9].join(",")
        );
        let Outcome::Moved(capped) = outcome(true, true, &many, "", Side::Cloud) else {
            panic!()
        };
        assert_eq!(capped.warnings.len(), MOST_LISTED);
        assert!(capped.warnings[0].chars().count() <= MOST_LINE + 1);
        assert_eq!(capped.interrupted, 3);
    }

    #[test]
    fn each_failure_of_ds9_move_maps_to_how_it_left_the_sandbox() {
        let failed = |said: &str, to| match outcome(true, false, "", said, to) {
            Outcome::Failed(trouble, reason) => {
                assert_eq!(reason, said.trim());
                trouble
            }
            Outcome::Moved(_) => panic!("{said}"),
        };
        assert_eq!(
            failed(
                "ds9-a can't move to the cloud: the cloud isn't set up. Nothing was moved.",
                Side::Cloud
            ),
            MoveTrouble::Refused
        );
        assert_eq!(
            failed("No sandbox ds9-a on the local side.", Side::Cloud),
            MoveTrouble::Refused
        );
        assert_eq!(
            failed(
                "ds9 move: ds9-a is now in the cloud, but putting its network rules back failed. The new copy was stopped, and the copy on the laptop was not removed.\nLeft behind: local sandbox ds9-a, cloud sandbox ds9-a",
                Side::Cloud
            ),
            MoveTrouble::BothKept
        );
        assert_eq!(
            failed("The move may have happened. Check: ds9 ls", Side::Cloud),
            MoveTrouble::Unsure
        );
        assert_eq!(
            failed(
                "Backing up /home/agent/workspace failed: push rejected. Nothing was moved.",
                Side::Laptop
            ),
            MoveTrouble::NoBackup
        );
        assert_eq!(
            failed(
                "Backing up /home/agent/workspace failed: push rejected. Nothing was moved.",
                Side::Cloud
            ),
            MoveTrouble::Refused
        );
        assert_eq!(
            failed(
                "it didn't finish within its time, so Mozaic stopped it",
                Side::Cloud
            ),
            MoveTrouble::Unsure
        );
        assert_eq!(
            outcome(
                false,
                false,
                "",
                "DS9 sandboxes need node on your PATH",
                Side::Cloud
            ),
            Outcome::Failed(
                MoveTrouble::Refused,
                "DS9 sandboxes need node on your PATH".into()
            )
        );
    }

    #[test]
    fn the_state_file_says_moving_or_unclear_on_the_old_side_and_running_on_the_new() {
        let laptop = sandbox(Side::Laptop);
        assert_eq!(
            moving_file(&laptop, Side::Cloud),
            r#"{"movingTo":"cloud","network":"open","side":"local","state":"moving"}"#
        );
        assert_eq!(
            unclear_file(&laptop, Side::Cloud),
            r#"{"movingTo":"cloud","network":"open","side":"local","state":"unclear"}"#
        );
        assert_eq!(
            arrived_file(Side::Cloud, Some("open")),
            r#"{"network":"open","side":"cloud","state":"running"}"#
        );
        assert_eq!(stopped_file(None), r#"{"side":"cloud","state":"stopped"}"#);
        assert!(resting(&moving_file(&laptop, Side::Cloud)));
        assert!(resting(&unclear_file(&laptop, Side::Cloud)));
        assert!(!resting(&arrived_file(Side::Cloud, None)));
        assert!(!resting("not json"));
    }

    #[test]
    fn the_sign_in_check_counts_only_a_reply_with_ok_and_keeps_a_short_line_of_what_it_said() {
        let replied = r#"{"exitCode":0,"stdout":"ok\n","stderr":"","blocked":[]}"#;
        assert_eq!(signed_in(true, replied, ""), (true, "ok".into()));
        let refused = format!(
            r#"{{"exitCode":1,"stdout":"","stderr":"trace\nInvalid API key · Please run /login {}\n","blocked":[]}}"#,
            "x".repeat(400)
        );
        let (ok, said) = signed_in(false, &refused, "it exited with 1");
        assert!(!ok);
        assert!(said.starts_with("Invalid API key"));
        assert!(said.chars().count() <= MOST_SAID + 1);
        assert!(!said.contains('\n'));
        assert_eq!(
            signed_in(false, "", "it didn't finish within its time"),
            (false, "it didn't finish within its time".into())
        );
        let silent = r#"{"exitCode":0,"stdout":"","stderr":""}"#;
        assert!(!signed_in(true, silent, "").0);
    }

    #[test]
    fn the_time_limit_warns_thirty_minutes_before_and_not_at_all_once_it_has_passed() {
        let minute = 60_000;
        assert_eq!(
            limit_waits(100 * minute, 0),
            (Some(70 * minute), 100 * minute)
        );
        assert_eq!(
            limit_waits(100 * minute, 90 * minute),
            (Some(0), 10 * minute)
        );
        assert_eq!(limit_waits(100 * minute, 101 * minute), (None, 0));
        assert!(room_to_move(MOST_MOVING - 1).is_ok());
        assert!(room_to_move(MOST_MOVING).is_err());
        assert!(room_to_ask(MOST_ASKING).is_err());
    }

    fn last(to: Side, stage: MoveStage) -> MoveState {
        MoveState {
            sandbox: "ds9-api-k3x9q".into(),
            from: other(to),
            to,
            stage,
            backup: true,
            asked: None,
            job: None,
            check_started: false,
            trouble: None,
            reason: None,
            backed_up: Vec::new(),
            warnings: Vec::new(),
            signed_in: None,
            said: None,
        }
    }

    #[test]
    fn any_move_to_the_cloud_waits_for_your_confirm_unless_you_already_planned_it() {
        assert!(needs_confirm(Side::Cloud, None));
        assert!(!needs_confirm(Side::Laptop, None));
        assert!(!needs_confirm(
            Side::Cloud,
            Some(&last(Side::Cloud, MoveStage::Planned))
        ));
        for stage in [MoveStage::Asked, MoveStage::Failed, MoveStage::Done] {
            assert!(needs_confirm(Side::Cloud, Some(&last(Side::Cloud, stage))));
        }
        assert!(needs_confirm(
            Side::Cloud,
            Some(&last(Side::Laptop, MoveStage::Planned))
        ));
    }
}
