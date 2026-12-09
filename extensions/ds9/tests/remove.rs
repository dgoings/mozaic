use std::path::{Path, PathBuf};
use std::time::Duration;

use mozaic_agent::{Provider, ProviderReady};
use mozaic_ds9::{
    BringBack, BringBackReply, BroughtBack, JobEnded, Network, RemoveRefused, RemoveSandbox,
    RemoveSandboxReply, SandboxMade, SandboxRemoved, SandboxesListed, Side, WorkBroughtBack,
};
use mozaic_test::Rig;

const AGENT: &str = mozaic_agent::PACKAGE;
const DS9: &str = mozaic_ds9::PACKAGE;
const BOX: &str = "ds9-api-k3x9q";
const NODE: &str = "/opt/homebrew/bin/node";
const LISTING: &str = r#"{"boxes":[{"name":"ds9-api-k3x9q","where":"local","id":"ds9-api-k3x9q","status":"running","network":"open","agent":"claude"}],"warnings":[]}"#;
const EMPTY: &str = r#"{"boxes":[],"warnings":[]}"#;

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

fn started() -> Rig {
    let settings = format!(
        "[extensions.\"mozaic:ds9\"]\nds9-command = \"{}\"\nsbx-command = \"{}\"\n",
        fake("ds9.mjs"),
        fake("sbx.mjs")
    );
    let rig = Rig::with_settings(
        &[
            "extensions/agent",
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
    answer_listing(&rig, LISTING);
    rig.wait_for::<SandboxesListed>(DS9, |_| true);
    rig
}

fn made(rig: &Rig, source: &str) {
    rig.log(
        DS9,
        &SandboxMade {
            name: BOX.into(),
            side: Side::Laptop,
            source: source.into(),
            folder: "/Users/someone/api".into(),
            network: Network::Open,
        },
    );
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
    Launched {
        file,
        argv: launcher.args[6..].to_vec(),
    }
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
    mozaic_test::until("the job file to be removed", || {
        (!job.file.exists()).then_some(())
    });
}

fn no_spawn(rig: &Rig) {
    if let Some(spawned) = rig.spawned_within(Duration::from_secs(2)) {
        panic!("{} {:?} ran", spawned.program, spawned.args);
    }
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn remove_on_an_upload_never_calls_ds9_rm_with_or_without_a_bring_back() {
    let rig = started();
    made(&rig, "upload");
    let reply = rig.request(DS9, &RemoveSandbox { name: BOX.into() });
    let RemoveSandboxReply::Err { value } = reply else {
        panic!("an upload with no bring-back was removed");
    };
    assert!(value.contains("hasn't been brought back"), "{value}");
    no_spawn(&rig);
    rig.wait_for::<RemoveRefused>(DS9, |refused| refused.sandbox == BOX);

    rig.log(
        DS9,
        &WorkBroughtBack {
            sandbox: BOX.into(),
            brought_back: BroughtBack {
                kind: "patch".into(),
                r#where: "/data/brought-back/ds9-api-k3x9q-1.patch".into(),
                turns: 0,
            },
        },
    );
    let RemoveSandboxReply::Err { value } = rig.request(DS9, &RemoveSandbox { name: BOX.into() })
    else {
        panic!("an upload was removed");
    };
    assert_eq!(
        value,
        "DS9 removes an uploaded sandbox only with --force. Its work is in /data/brought-back/ds9-api-k3x9q-1.patch. To remove it, run ds9 rm ds9-api-k3x9q --force yourself."
    );
    no_spawn(&rig);
    assert!(rig.facts::<SandboxRemoved>(DS9).is_empty());
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn remove_on_a_clone_runs_plain_ds9_rm_and_records_removed_only_when_ds9_says_so() {
    let rig = started();
    made(&rig, "octocat/api@main");
    let (reply, ()) = rig.request_during(DS9, &RemoveSandbox { name: BOX.into() }, || {
        node(&rig);
        let refused = launched(&rig);
        assert_eq!(
            refused.argv,
            [
                fake("ds9.mjs"),
                "rm".into(),
                BOX.into(),
                "--local".into(),
                "--json".into()
            ]
        );
        finished(
            &rig,
            &refused,
            1,
            r#"{"error":"Backing up /home/agent/workspace failed: push rejected"}"#,
        );
        answer_listing(&rig, LISTING);
    });
    let RemoveSandboxReply::Err { value } = reply else {
        panic!("a refused rm counted as removed");
    };
    assert!(value.contains("push rejected"), "{value}");
    assert!(rig.facts::<SandboxRemoved>(DS9).is_empty());

    let (reply, ()) = rig.request_during(DS9, &RemoveSandbox { name: BOX.into() }, || {
        let removed = launched(&rig);
        assert!(!removed.argv.iter().any(|arg| arg.contains("force")));
        finished(
            &rig,
            &removed,
            0,
            r#"{"name":"ds9-api-k3x9q","removed":true,"backedUp":["/home/agent/workspace"],"skipped":[]}"#,
        );
        answer_listing(&rig, EMPTY);
    });
    assert_eq!(reply, RemoveSandboxReply::Ok { value: () });
    rig.wait_for::<SandboxRemoved>(DS9, |removed| removed.name == BOX);
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn bring_back_runs_the_carrier_as_a_job_and_records_where_the_work_went() {
    let rig = started();
    made(&rig, "octocat/api@main");
    let (reply, ()) = rig.request_during(DS9, &BringBack { name: BOX.into() }, || {
        node(&rig);
        let job = launched(&rig);
        assert!(job.argv[0] == NODE && job.argv[1].ends_with("/carrier.mjs"));
        let at = |flag: &str| {
            let found = job.argv.iter().position(|arg| arg == flag).unwrap();
            job.argv[found + 1].clone()
        };
        assert_eq!(job.argv[2], "bring-back");
        assert_eq!(at("--box"), BOX);
        assert_eq!(at("--side"), "local");
        assert_eq!(at("--folder"), "/Users/someone/api");
        assert_eq!(at("--turns"), "0");
        assert!(Path::new(&at("--out")).starts_with(rig.dir()));
        let result = PathBuf::from(at("--result"));
        assert!(result.starts_with(rig.dir()));
        std::fs::create_dir_all(result.parent().unwrap()).unwrap();
        std::fs::write(
            &result,
            r#"{"ok":true,"kind":"branch","where":"ds9/ds9-api-k3x9q","said":"","turns":0}"#,
        )
        .unwrap();
        finished(&rig, &job, 0, "");
    });
    assert_eq!(
        reply,
        BringBackReply::Ok {
            value: format!("ds9/{BOX}")
        }
    );
    let brought = rig.wait_for::<WorkBroughtBack>(DS9, |brought| brought.sandbox == BOX);
    assert_eq!(brought.brought_back.kind, "branch");
}
