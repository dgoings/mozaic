use std::path::PathBuf;
use std::time::Duration;

use mozaic_agent::{Provider, ProviderReady, SessionStarted, TurnFinished, TurnStarted};
use mozaic_attention::{SignalCleared, SignalRaised};
use mozaic_ds9::{
    CancelMove, CancelMoveReply, CopyChosen, JobEnded, MoveAsked, MoveCanceled, MoveFailed,
    MoveFinished, MoveFromRow, MoveFromRowReply, MovePlanned, MoveSandbox, MoveSandboxReply,
    MoveStarted, MoveTrouble, Refresh, SandboxUsed, SandboxesListed, Side, SignInChecked,
    TerminalWorking, UseCopy, UseCopyReply,
};
use mozaic_test::Rig;

const AGENT: &str = mozaic_agent::PACKAGE;
const DS9: &str = mozaic_ds9::PACKAGE;
const ATTENTION: &str = mozaic_attention::PACKAGE;
const BOX: &str = "ds9-api-k3x9q";
const IN_SANDBOX: &str = "panel:in-sandbox";
const NODE: &str = "/opt/homebrew/bin/node";
const ON_LAPTOP: &str = r#"{"boxes":[{"name":"ds9-api-k3x9q","where":"local","status":"running","network":"open","agent":"claude"}],"warnings":[]}"#;
const IN_CLOUD: &str = r#"{"boxes":[{"name":"ds9-api-k3x9q","where":"cloud","status":"running","network":"open","agent":"claude"}],"warnings":[]}"#;
const BOTH: &str = r#"{"boxes":[{"name":"ds9-api-k3x9q","where":"local","status":"running","network":"open","agent":"claude"},{"name":"ds9-api-k3x9q","where":"cloud","status":"stopped","network":"open","agent":"claude"}],"warnings":[]}"#;
const MOVED: &str = r#"{"name":"ds9-api-k3x9q","from":"local","to":"cloud","backedUp":["/home/agent/workspace"],"skipped":[],"interrupted":[],"warnings":["No GitHub secret in the cloud"]}"#;

fn fake(name: &str) -> String {
    mozaic_test::repo()
        .join("fixtures/ds9")
        .join(name)
        .display()
        .to_string()
}

fn answer_listing(rig: &Rig, listing: &str) {
    let listed = rig.spawned();
    assert_eq!(listed.program, fake("ds9.mjs"));
    assert_eq!(listed.args, ["ls", "--json"]);
    listed.send_line(listing);
    listed.exit(Some(0));
}

fn state_file(rig: &Rig) -> PathBuf {
    rig.dir()
        .join(format!("extensions/mozaic-ds9/boxes/{BOX}.json"))
}

fn state(rig: &Rig) -> serde_json::Value {
    serde_json::from_str(&std::fs::read_to_string(state_file(rig)).unwrap()).unwrap()
}

fn started() -> Rig {
    let settings = format!(
        "[extensions.\"mozaic:ds9\"]\nds9-command = \"{}\"\nsbx-command = \"{}\"\n",
        fake("ds9.mjs"),
        fake("sbx.mjs")
    );
    let rig = Rig::with_settings(
        &[
            "extensions/agent",
            "extensions/attention",
            "extensions/terminal",
            "extensions/workspace",
            "extensions/ds9",
        ],
        &settings,
    );
    rig.log(
        AGENT,
        &ProviderReady {
            provider: Provider {
                provider: "claude".into(),
                name: "Claude".into(),
                program: "claude-agent-acp".into(),
                args: Vec::new(),
                env: Vec::new(),
                agent_version: "2.1.308".into(),
                adapter_version: Some("0.94.0".into()),
                adapter: None,
                meta: None,
                sign_in: None,
                start_mode: None,
                fallback: false,
                folder: None,
                place: None,
            },
        },
    );
    answer_listing(&rig, ON_LAPTOP);
    rig.wait_for::<SandboxesListed>(DS9, |_| true);
    let file = state_file(&rig);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(
        &file,
        r#"{"network":"open","side":"local","state":"running"}"#,
    )
    .unwrap();
    rig
}

fn node(rig: &Rig) {
    let ran = rig.spawned();
    assert_eq!(ran.program, "/bin/sh");
    assert_eq!(ran.args, ["-c", "command -v node"]);
    ran.send_line(NODE);
    ran.exit(Some(0));
}

struct Launched {
    file: PathBuf,
    argv: Vec<String>,
}

fn launched(rig: &Rig) -> Launched {
    let launcher = rig.spawned();
    assert_eq!(launcher.program, NODE);
    assert_eq!(launcher.args[1], "job");
    assert_eq!(launcher.args[5], "--");
    let file = PathBuf::from(&launcher.args[2]);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"state":"running","until":99999999999999}"#).unwrap();
    launcher.exit(Some(0));
    let argv = launcher.args[6..].to_vec();
    assert!(
        !argv.iter().any(|arg| arg == "rm" || arg.contains("force")),
        "{argv:?}"
    );
    Launched { file, argv }
}

fn finished(rig: &Rig, job: &Launched, code: i32, stdout: &str) {
    let count = rig.facts::<JobEnded>(DS9).len();
    let written = serde_json::json!({
        "state": "ended", "exitCode": code, "stdout": stdout, "stderrTail": "", "truncated": false
    });
    let part = job.file.with_extension("part");
    std::fs::write(&part, written.to_string()).unwrap();
    std::fs::rename(&part, &job.file).unwrap();
    mozaic_test::until("the job to end", || {
        (rig.facts::<JobEnded>(DS9).len() > count).then_some(())
    });
}

fn no_spawn(rig: &Rig) {
    if let Some(spawned) = rig.spawned_within(Duration::from_secs(2)) {
        panic!("{} {:?} ran", spawned.program, spawned.args);
    }
}

fn from_row(to: Side) -> MoveFromRow {
    MoveFromRow {
        name: BOX.into(),
        to,
        now: false,
        backup: true,
        asked: None,
    }
}

fn confirm(rig: &Rig) -> (String, MoveFromRow) {
    let asked = rig.wait_for::<MoveAsked>(DS9, |asked| asked.sandbox == BOX);
    no_spawn(rig);
    (
        DS9.to_owned(),
        MoveFromRow {
            asked: Some(asked.asked),
            ..from_row(Side::Cloud)
        },
    )
}

fn moved_after_confirm(rig: &Rig) -> Launched {
    let (reply, confirmed, job) = rig.request_then(
        DS9,
        &from_row(Side::Cloud),
        || confirm(rig),
        || {
            node(rig);
            launched(rig)
        },
    );
    assert_eq!(reply, MoveFromRowReply::Ok { value: () });
    assert_eq!(confirmed, MoveFromRowReply::Ok { value: () });
    job
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn an_idle_sandbox_moves_to_the_cloud_from_its_row_and_ends_running_there_after_one_sign_in_check()
{
    let rig = started();
    let job = moved_after_confirm(&rig);
    assert_eq!(
        job.argv,
        [
            fake("ds9.mjs"),
            "move".into(),
            BOX.into(),
            "--to".into(),
            "cloud".into(),
            "--json".into(),
            "--ttl".into(),
            "8h".into()
        ]
    );
    let started = rig.wait_for::<MoveStarted>(DS9, |started| started.sandbox == BOX);
    assert_eq!((started.from, started.to), (Side::Laptop, Side::Cloud));
    assert_eq!(state(&rig)["state"], "moving");
    assert_eq!(state(&rig)["movingTo"], "cloud");

    rig.request_during(DS9, &Refresh {}, || answer_listing(&rig, ON_LAPTOP));
    assert_eq!(state(&rig)["state"], "moving");
    assert_eq!(state(&rig)["side"], "local");

    finished(&rig, &job, 0, MOVED);
    answer_listing(&rig, IN_CLOUD);
    let moved = rig.wait_for::<MoveFinished>(DS9, |moved| moved.sandbox == BOX);
    assert_eq!(moved.backed_up, ["/home/agent/workspace"]);
    assert_eq!(moved.warnings, ["No GitHub secret in the cloud"]);
    assert_eq!(state(&rig)["state"], "running");
    assert_eq!(state(&rig)["side"], "cloud");

    let check = launched(&rig);
    assert_eq!(
        check.argv[..4],
        [fake("ds9.mjs"), "exec".into(), BOX.into(), "--cloud".into()]
    );
    let split = check.argv.iter().position(|arg| arg == "--").unwrap();
    assert_eq!(check.argv[split + 1..split + 3], ["sh", "-c"]);
    finished(
        &rig,
        &check,
        0,
        r#"{"exitCode":0,"stdout":"ok\n","stderr":"","blocked":[]}"#,
    );
    let checked = rig.wait_for::<SignInChecked>(DS9, |checked| checked.sandbox == BOX);
    assert!(checked.ok);
    assert_eq!(checked.said, "ok");
    no_spawn(&rig);
    assert_eq!(rig.facts::<SignInChecked>(DS9).len(), 1);
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn a_move_waits_while_claude_works_then_a_refusal_leaves_the_sandbox_where_it_was() {
    let rig = started();
    rig.log(
        IN_SANDBOX,
        &SessionStarted {
            provider: format!("ds9/{BOX}"),
            session_id: "s1".into(),
            cwd: "/home/agent/workspace".into(),
            agent_version: format!("in {BOX}"),
            adapter_version: None,
            mode: None,
            modes: Vec::new(),
            steering: false,
            options: Vec::new(),
            place: None,
        },
    );
    rig.wait_for::<SandboxUsed>(DS9, |used| used.terminal == IN_SANDBOX);
    rig.log(
        IN_SANDBOX,
        &TurnStarted {
            turn: 1,
            prompt: "Work".into(),
            cwd: "/home/agent/workspace".into(),
            context_note: None,
            attachment: None,
            excerpts: Vec::new(),
        },
    );
    rig.wait_for::<TerminalWorking>(DS9, |working| working.working);
    let (reply, confirmed, ()) =
        rig.request_then(DS9, &from_row(Side::Cloud), || confirm(&rig), || ());
    assert_eq!(reply, MoveFromRowReply::Ok { value: () });
    assert_eq!(confirmed, MoveFromRowReply::Ok { value: () });
    rig.wait_for::<MovePlanned>(DS9, |planned| planned.sandbox == BOX);
    no_spawn(&rig);
    assert!(rig.facts::<MoveStarted>(DS9).is_empty());
    assert_eq!(state(&rig)["state"], "running");

    rig.log(
        IN_SANDBOX,
        &TurnFinished {
            turn: 1,
            stop_reason: "end_turn".into(),
            duration_ms: mozaic_wit_json::U64(10),
        },
    );
    node(&rig);
    let job = launched(&rig);
    assert_eq!(job.argv[1], "move");
    rig.wait_for::<MoveStarted>(DS9, |started| started.sandbox == BOX);
    finished(
        &rig,
        &job,
        1,
        r#"{"error":"ds9-api-k3x9q can't move to the cloud: the cloud isn't set up. Nothing was moved."}"#,
    );
    answer_listing(&rig, ON_LAPTOP);
    let failed = rig.wait_for::<MoveFailed>(DS9, |failed| failed.sandbox == BOX);
    assert_eq!(failed.state, MoveTrouble::Refused);
    assert!(
        failed.reason.contains("Nothing was moved"),
        "{}",
        failed.reason
    );
    assert_eq!(state(&rig)["state"], "running");
    assert_eq!(state(&rig)["side"], "local");
    no_spawn(&rig);
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn a_reload_mid_move_picks_the_job_up_and_a_failure_after_copying_keeps_both_copies_until_you_pick_one()
 {
    let rig = started();
    let job = moved_after_confirm(&rig);
    rig.wait_for::<MoveStarted>(DS9, |started| started.sandbox == BOX);

    let rig = rig.restarted();
    answer_listing(&rig, ON_LAPTOP);
    assert_eq!(state(&rig)["state"], "moving");
    finished(
        &rig,
        &job,
        1,
        r#"{"error":"ds9 move: ds9-api-k3x9q is now in the cloud, but putting its network rules back failed. The new copy was stopped, and the copy on the laptop was not removed.\nLeft behind: local sandbox ds9-api-k3x9q, cloud sandbox ds9-api-k3x9q"}"#,
    );
    answer_listing(&rig, BOTH);
    let failed = rig.wait_for::<MoveFailed>(DS9, |failed| failed.sandbox == BOX);
    assert_eq!(failed.state, MoveTrouble::BothKept);
    assert!(failed.reason.contains("Left behind"), "{}", failed.reason);
    assert_eq!(state(&rig)["state"], "unclear");

    let (reply, ()) = rig.request_during(
        DS9,
        &UseCopy {
            name: BOX.into(),
            side: Side::Laptop,
        },
        || {
            let start = rig.spawned();
            assert_eq!(start.program, fake("ds9.mjs"));
            assert_eq!(start.args, ["start", BOX, "--local", "--json"]);
            start.send_line(r#"{"box":"ds9-api-k3x9q","where":"local","status":"running"}"#);
            start.exit(Some(0));
            answer_listing(&rig, BOTH);
        },
    );
    assert_eq!(reply, UseCopyReply::Ok { value: () });
    rig.wait_for::<CopyChosen>(DS9, |chosen| chosen.side == Side::Laptop);
    assert_eq!(state(&rig)["state"], "running");
    assert_eq!(state(&rig)["side"], "local");
    assert!(rig.facts::<MoveFinished>(DS9).is_empty());
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn a_move_to_the_cloud_asked_for_by_request_starts_nothing_until_you_answer_it() {
    let rig = started();
    let asking = MoveSandbox {
        name: BOX.into(),
        to: Side::Cloud,
        now: false,
    };
    let (reply, canceled, ()) = rig.request_then(
        DS9,
        &asking,
        || {
            let asked = rig.wait_for::<MoveAsked>(DS9, |asked| asked.sandbox == BOX);
            assert!(!asked.asked.is_empty());
            let signal = rig.wait_for::<SignalRaised>(ATTENTION, |signal| {
                signal.key == format!("move-{BOX}") && signal.source == DS9
            });
            assert!(signal.title.contains("costs money"), "{}", signal.title);
            no_spawn(&rig);
            (DS9.to_owned(), CancelMove { name: BOX.into() })
        },
        || (),
    );
    assert_eq!(canceled, CancelMoveReply::Ok { value: () });
    let MoveSandboxReply::Err { value } = reply else {
        panic!("a move to the cloud went ahead without a confirm");
    };
    assert!(value.contains("didn't move"), "{value}");
    rig.wait_for::<MoveCanceled>(DS9, |canceled| canceled.sandbox == BOX);
    rig.wait_for::<SignalCleared>(ATTENTION, |cleared| cleared.key == format!("move-{BOX}"));
    no_spawn(&rig);
    assert!(rig.facts::<MoveStarted>(DS9).is_empty());
    assert_eq!(state(&rig)["state"], "running");
}
