use std::path::{Path, PathBuf};

use mozaic_agent::{Provider, ProviderReady, StreamProvider, TurnFinished};
use mozaic_ds9::{
    JobEnded, JobStarted, MakeFromForm, MakeFromFormReply, MakeSandbox, MakeSandboxReply, Network,
    NewSandboxForm, NewSandboxOpened, NewSandboxRefused, RunInSandbox, RunInSandboxReply,
    SandboxMade, SandboxSpec, SandboxWork, SandboxesListed, Side, StartNewSandbox,
    StartNewSandboxReply,
};
use mozaic_test::{Rig, Spawned, Transcript};
use mozaic_ui::{Here, NearbyPanel};
use mozaic_workspace::{CreateWorkspace, CreateWorkspaceReply};

const AGENT: &str = mozaic_agent::PACKAGE;
const DS9: &str = mozaic_ds9::PACKAGE;
const POOL: &str = mozaic_workspace::PACKAGE;
const FORM: &str = "panel:ds9-form";
const BOX: &str = "ds9-api-k3x9q";
const NODE: &str = "/opt/homebrew/bin/node";
const LISTING: &str = r#"{"boxes":[{"name":"ds9-api-k3x9q","where":"local","id":"ds9-api-k3x9q","status":"running","network":"open","agent":"claude"}],"warnings":[]}"#;
const BASELINE: &str = "git init -q && git add -A && git -c user.name=Mozaic -c user.email=mozaic@localhost -c commit.gpgsign=false commit -q --no-verify --allow-empty -m \"ds9: as uploaded\" && git tag -f ds9-baseline";

fn fake(name: &str) -> String {
    mozaic_test::repo()
        .join("fixtures/ds9")
        .join(name)
        .display()
        .to_string()
}

fn listing_with(made: Option<&str>) -> String {
    let mut boxes = vec![
        serde_json::json!({"name": BOX, "where": "local", "id": BOX, "status": "running", "network": "open", "agent": "claude"}),
    ];
    if let Some(made) = made {
        boxes.push(serde_json::json!({"name": made, "where": "local", "id": made, "status": "running", "network": "open", "agent": "claude"}));
    }
    serde_json::json!({"boxes": boxes, "warnings": []}).to_string()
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

fn project(rig: &Rig) -> PathBuf {
    let folder = rig.dir().join("api");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(".env"), "TOKEN=not-a-real-one\n").unwrap();
    std::fs::write(folder.join("main.rs"), "fn main() {}\n").unwrap();
    folder
}

fn said(rig: &Rig, program: &str, args: &[&str], line: &str, code: i32) {
    let ran = rig.spawned();
    assert_eq!(ran.program, program);
    assert_eq!(ran.args, args, "{program}");
    if !line.is_empty() {
        ran.send_line(line);
    }
    ran.exit(Some(code));
}

fn git(rig: &Rig, folder: &Path, clean: bool) {
    let folder = folder.display().to_string();
    let at = |args: &[&str]| -> Vec<String> {
        ["-C", folder.as_str()]
            .iter()
            .chain(args)
            .map(|arg| (*arg).to_owned())
            .collect()
    };
    let answers: [(&[&str], &str); 4] = [
        (
            &["remote", "get-url", "origin"],
            "git@github.com:octocat/api.git",
        ),
        (
            &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
            "origin/main",
        ),
        (
            &["--no-optional-locks", "status", "--porcelain"],
            if clean { "" } else { " M main.rs" },
        ),
        (&["rev-list", "@{u}..HEAD"], ""),
    ];
    for (args, line) in answers {
        let ran = rig.spawned();
        assert_eq!(ran.program, "git");
        assert_eq!(ran.args, at(args));
        if !line.is_empty() {
            ran.send_line(line);
        }
        ran.exit(Some(0));
    }
}

fn node(rig: &Rig) {
    said(rig, "/bin/sh", &["-c", "command -v node"], NODE, 0);
}

struct Launched {
    file: PathBuf,
    argv: Vec<String>,
}

fn launched(rig: &Rig) -> Launched {
    let launcher = rig.spawned();
    assert_eq!(launcher.program, NODE);
    assert!(launcher.args[0].ends_with("/carrier.mjs"));
    assert!(Path::new(&launcher.args[0]).is_file());
    assert_eq!(launcher.args[1], "job");
    assert_eq!(launcher.args[3], "--within");
    assert_eq!(launcher.args[5], "--");
    let file = PathBuf::from(&launcher.args[2]);
    assert!(file.starts_with(rig.dir().join("extensions/mozaic-ds9/jobs")));
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, r#"{"state":"running","until":99999999999999}"#).unwrap();
    launcher.exit(Some(0));
    Launched {
        file,
        argv: launcher.args[6..].to_vec(),
    }
}

fn ends(job: &Launched, code: i32, stdout: &str) {
    let written = serde_json::json!({
        "state": "ended", "exitCode": code, "stdout": stdout, "stderrTail": "", "truncated": false
    });
    let part = job.file.with_extension("part");
    std::fs::write(&part, written.to_string()).unwrap();
    std::fs::rename(&part, &job.file).unwrap();
}

fn finished(rig: &Rig, job: &Launched, stdout: &str) {
    let count = rig.facts::<JobEnded>(DS9).len();
    ends(job, 0, stdout);
    mozaic_test::until("the job to end", || {
        (rig.facts::<JobEnded>(DS9).len() > count).then_some(())
    });
    mozaic_test::until("the job file to be removed", || {
        (!job.file.exists()).then_some(())
    });
}

fn runtime(rig: &Rig, name: &str) {
    let job = launched(rig);
    assert!(job.argv[0] == NODE && job.argv[1].ends_with("/carrier.mjs"));
    assert_eq!(
        job.argv[2..],
        [
            "runtime",
            "--box",
            name,
            "--side",
            "local",
            "--sbx",
            &fake("sbx.mjs"),
            "--ds9",
            &fake("ds9.mjs")
        ]
    );
    finished(
        rig,
        &job,
        r#"{"runtime":"/home/agent/.mozaic/ds9/runtime/x"}"#,
    );
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn make_sandbox_clones_a_clean_pushed_checkout_and_answers_its_name_once_it_is_made() {
    let rig = started();
    let folder = project(&rig);
    let spec = SandboxSpec {
        folder: folder.display().to_string(),
        name: None,
        side: None,
        network: None,
    };
    let (reply, name) = rig.request_during(DS9, &MakeSandbox { spec }, || {
        git(&rig, &folder, true);
        node(&rig);
        let create = launched(&rig);
        let name = create.argv[5].clone();
        assert!(name.starts_with("ds9-api-"), "{name}");
        assert_eq!(
            create.argv,
            [
                fake("ds9.mjs"),
                "create".into(),
                "--agent".into(),
                "claude".into(),
                "--name".into(),
                name.clone(),
                "--repo".into(),
                "octocat/api".into(),
                "--ref".into(),
                "main".into(),
                "--json".into()
            ]
        );
        finished(
            &rig,
            &create,
            &format!(r#"{{"name":"{name}","where":"local"}}"#),
        );
        runtime(&rig, &name);
        answer_listing(&rig, &listing_with(Some(&name)));
        name
    });
    assert_eq!(
        reply,
        MakeSandboxReply::Ok {
            value: name.clone()
        }
    );
    let made = rig.wait_for::<SandboxMade>(DS9, |made| made.name == name);
    assert_eq!(made.source, "octocat/api@main");
    assert_eq!(made.side, Side::Laptop);
    assert_eq!(made.network, Network::Open);
    let kinds: Vec<String> = rig
        .facts::<JobStarted>(DS9)
        .into_iter()
        .map(|started| started.job.kind)
        .collect();
    assert_eq!(kinds, ["create", "runtime"]);
    assert!(rig.facts::<JobEnded>(DS9).iter().all(|ended| ended.ok));
    assert!(
        rig.facts::<JobEnded>(DS9)
            .iter()
            .all(|ended| !ended.said.contains("where"))
    );
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn the_form_uploads_a_dirty_folder_with_a_baseline_and_a_reload_during_the_create_does_not_cut_it()
{
    let rig = started();
    let folder = project(&rig);
    let opening = StartNewSandbox {
        folder: Some(folder.display().to_string()),
        here: None,
        name: None,
        side: None,
        network: None,
        asked: None,
    };
    let (reply, ()) = rig.request_during(FORM, &opening, || git(&rig, &folder, false));
    assert_eq!(reply, StartNewSandboxReply::Ok { value: () });
    let opened = rig.wait_for::<NewSandboxOpened>(FORM, |_| true);
    assert_eq!(opened.repo, None);
    assert_eq!(opened.env_files, [".env"]);
    let form = serde_json::to_string(&rig.query(FORM, &NewSandboxForm {})).unwrap();
    assert!(form.contains(&format!(
        "Uploads everything in {}, including files git ignores",
        folder.display()
    )));
    assert!(form.contains("That includes .env."));
    assert!(rig.facts::<JobStarted>(DS9).is_empty());

    let confirm = MakeFromForm {
        folder: folder.display().to_string(),
        name: "ds9-api-up1ad".into(),
        side: Side::Laptop,
        network: Network::Restricted,
        repo: None,
        asked: None,
    };
    let (reply, ()) = rig.request_during(FORM, &confirm, || {
        git(&rig, &folder, false);
        node(&rig);
    });
    assert_eq!(
        reply,
        MakeFromFormReply::Ok {
            value: "ds9-api-up1ad".into()
        }
    );
    let create = launched(&rig);
    let upload_at = create
        .argv
        .iter()
        .position(|arg| arg == "--upload")
        .unwrap();
    assert_eq!(create.argv[upload_at + 1], folder.display().to_string());
    let restricted = create
        .argv
        .iter()
        .position(|arg| arg == "--restricted")
        .unwrap();
    assert_eq!(
        create.argv[restricted + 1..restricted + 5],
        ["--allow", "nodejs.org", "--allow", "registry.npmjs.org"]
    );

    let rig = rig.restarted();
    answer_listing(&rig, LISTING);
    finished(&rig, &create, r#"{"name":"ds9-api-up1ad"}"#);
    node(&rig);
    let baseline = launched(&rig);
    assert_eq!(
        baseline.argv,
        [
            fake("ds9.mjs"),
            "exec".into(),
            "ds9-api-up1ad".into(),
            "--local".into(),
            "--cwd".into(),
            "/home/agent/workspace".into(),
            "--timeout".into(),
            "10m".into(),
            "--json".into(),
            "--".into(),
            "sh".into(),
            "-c".into(),
            BASELINE.into()
        ]
    );
    finished(&rig, &baseline, r#"{"exitCode":0,"stdout":"","stderr":""}"#);
    runtime(&rig, "ds9-api-up1ad");
    answer_listing(&rig, &listing_with(Some("ds9-api-up1ad")));
    let made = rig.wait_for::<SandboxMade>(DS9, |made| made.name == "ds9-api-up1ad");
    assert_eq!(made.source, "upload");
    assert_eq!(made.network, Network::Restricted);
    let kinds: Vec<String> = rig
        .facts::<JobStarted>(DS9)
        .into_iter()
        .map(|started| started.job.kind)
        .collect();
    assert_eq!(kinds, ["create", "baseline", "runtime"]);
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn run_in_sandbox_answers_a_terminal_whose_claude_runs_in_the_sandbox_with_the_prompt() {
    let rig = started();
    let CreateWorkspaceReply::Ok { value: workspace } = rig.request(
        POOL,
        &CreateWorkspace {
            name: "work".into(),
            glyph: None,
            color: None,
        },
    ) else {
        panic!("no workspace");
    };
    let work = SandboxWork {
        prompt: "What does hello.txt say?".into(),
        sandbox: Some(BOX.into()),
        spec: None,
        workspace: Some(workspace),
    };
    let RunInSandboxReply::Ok { value: terminal } = rig.request(DS9, &RunInSandbox { work }) else {
        panic!("run-in-sandbox was refused");
    };
    assert!(terminal.starts_with("panel:ds9-"), "{terminal}");
    assert_eq!(
        rig.query(&terminal, &StreamProvider {}),
        format!("ds9/{BOX}")
    );
    node(&rig);
    let carrier: Spawned = rig.spawned();
    assert_eq!(carrier.args[4], "node");
    assert!(carrier.args[5].ends_with("/carrier.mjs"));
    assert!(
        carrier
            .env
            .contains(&("MOZAIC_STREAM".to_owned(), terminal.clone()))
    );
    let mut player = carrier.play(Transcript::load(
        &mozaic_test::repo().join("extensions/agent/tests/transcripts/read-file.jsonl"),
    ));
    rig.wait_for::<TurnFinished>(&terminal, |_| true);
    player.finished().unwrap();
    let prompted = player.sent("session/prompt");
    assert!(prompted[0].to_string().contains("What does hello.txt say?"));
}

fn terminal(panel: &str, folder: Option<&Path>, front: bool) -> NearbyPanel {
    NearbyPanel {
        panel: panel.into(),
        kind: mozaic_terminal::PACKAGE.into(),
        title: panel.into(),
        folder: folder.map(|folder| folder.display().to_string()),
        front,
    }
}

fn opening_from(panels: Vec<NearbyPanel>, home: &Path) -> StartNewSandbox {
    StartNewSandbox {
        folder: None,
        here: Some(Here {
            workspace: Some("w".into()),
            panels,
            chosen: None,
            home: home.display().to_string(),
            folders: None,
        }),
        name: None,
        side: None,
        network: None,
        asked: None,
    }
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn the_form_names_the_folder_of_the_terminal_in_front_not_the_first_terminal() {
    let rig = started();
    let first = project(&rig);
    let second = rig.dir().join("notes-app");
    std::fs::create_dir_all(&second).unwrap();
    let opening = opening_from(
        vec![
            terminal("panel:a", Some(&first), false),
            terminal("panel:b", Some(&second), true),
        ],
        &rig.dir().join("nobody"),
    );
    let (reply, ()) = rig.request_during(FORM, &opening, || git(&rig, &second, false));
    assert_eq!(reply, StartNewSandboxReply::Ok { value: () });
    let opened = rig.wait_for::<NewSandboxOpened>(FORM, |_| true);
    assert_eq!(opened.folder, second.display().to_string());
    let form = serde_json::to_string(&rig.query(FORM, &NewSandboxForm {})).unwrap();
    assert!(form.contains(&format!("Uploads everything in {}", second.display())));
    assert!(!form.contains(&first.display().to_string()));
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn with_no_terminal_singled_out_the_form_offers_nothing_to_upload() {
    let rig = started();
    let first = project(&rig);
    let second = rig.dir().join("notes-app");
    std::fs::create_dir_all(&second).unwrap();
    for panels in [
        vec![
            terminal("panel:a", Some(&first), false),
            terminal("panel:b", Some(&second), false),
        ],
        vec![
            terminal("panel:a", Some(&first), true),
            terminal("panel:b", Some(&second), true),
        ],
        vec![
            terminal("panel:a", Some(&first), false),
            terminal("panel:b", None, true),
        ],
    ] {
        let opening = opening_from(panels, &rig.dir().join("nobody"));
        let StartNewSandboxReply::Err { value } = rig.request(FORM, &opening) else {
            panic!("the form opened with no single terminal in front");
        };
        assert!(value.contains("terminal"), "{value}");
    }
    assert!(rig.facts::<NewSandboxOpened>(FORM).is_empty());
    let refused = rig.facts::<NewSandboxRefused>(FORM);
    assert_eq!(refused.len(), 3);
    assert!(refused.iter().all(|refused| refused.folder.is_empty()));
    let form = serde_json::to_string(&rig.query(FORM, &NewSandboxForm {})).unwrap();
    assert!(!form.contains("Uploads everything"));
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn the_form_refuses_the_home_folder_and_the_root_folder() {
    let rig = started();
    let home = rig.dir().join("home");
    std::fs::create_dir_all(home.join("api")).unwrap();
    let dotted = PathBuf::from(format!("{}/../home/./", home.display()));
    for folder in [home.clone(), dotted, PathBuf::from("/")] {
        let opening = opening_from(vec![terminal("panel:a", Some(&folder), true)], &home);
        let StartNewSandboxReply::Err { value } = rig.request(FORM, &opening) else {
            panic!("the form opened for {}", folder.display());
        };
        assert!(value.contains("project's folder"), "{value}");
        assert!(rig.facts::<NewSandboxOpened>(FORM).is_empty());
        let form = serde_json::to_string(&rig.query(FORM, &NewSandboxForm {})).unwrap();
        assert!(form.contains("Can't make a sandbox from"), "{form}");
        assert!(!form.contains("Uploads everything"), "{form}");
    }
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn make_sandbox_and_run_in_sandbox_refuse_the_root_folder_before_anything_runs() {
    let rig = started();
    let spec = SandboxSpec {
        folder: "/".into(),
        name: None,
        side: None,
        network: None,
    };
    let MakeSandboxReply::Err { value } = rig.request(DS9, &MakeSandbox { spec: spec.clone() })
    else {
        panic!("make-sandbox took the root folder");
    };
    assert!(value.contains("project's folder"), "{value}");
    let work = SandboxWork {
        prompt: "hello".into(),
        sandbox: None,
        spec: Some(spec),
        workspace: None,
    };
    let RunInSandboxReply::Err { value } = rig.request(DS9, &RunInSandbox { work }) else {
        panic!("run-in-sandbox took the root folder");
    };
    assert!(value.contains("project's folder"), "{value}");
    assert!(rig.facts::<JobStarted>(DS9).is_empty());
}
