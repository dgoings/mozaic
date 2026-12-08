use std::path::{Path, PathBuf};

use mozaic_agent::{
    CurrentSession, Prompt, PromptReply, Prompted, Provider, ProviderChanged, ProviderReady,
    ProviderState, ProviderStatuses, SessionFailed, SessionStarted, StreamProvider, TurnFinished,
};
use mozaic_ds9::{
    InUse, SandboxFailed, SandboxLeft, SandboxUsed, SandboxesListed, UseSandbox, UseSandboxReply,
};
use mozaic_test::{Player, Rig, Spawned, Transcript};

const AGENT: &str = mozaic_agent::PACKAGE;
const DS9: &str = mozaic_ds9::PACKAGE;
const IN_SANDBOX: &str = "terminal:a";
const ON_THE_MAC: &str = "terminal:b";
const BOX: &str = "ds9-api-k3x9q";
const CODEX_BOX: &str = "ds9-web-p2m7a";
const CLAUDE: &str = "claude-agent-acp";
const LISTING: &str = r#"{"boxes":[{"name":"ds9-api-k3x9q","where":"local","id":"ds9-api-k3x9q","status":"running","network":"open","agent":"claude"},{"name":"ds9-web-p2m7a","where":"cloud","id":"ds9-web-p2m7a","status":"running","network":"-","agent":"codex"}],"warnings":[]}"#;

fn launched(spawned: &Spawned) -> (String, Vec<String>) {
    assert_eq!(spawned.program, "/bin/sh");
    (spawned.args[4].clone(), spawned.args[5..].to_vec())
}

fn fake(name: &str) -> String {
    mozaic_test::repo()
        .join("fixtures/ds9")
        .join(name)
        .display()
        .to_string()
}

fn transcript() -> Transcript {
    Transcript::load(
        &mozaic_test::repo().join("extensions/agent/tests/transcripts/read-file.jsonl"),
    )
}

fn started() -> Rig {
    let settings = format!(
        "[extensions.\"mozaic:ds9\"]\nds9-command = \"{}\"\nsbx-command = \"{}\"\n",
        fake("ds9.mjs"),
        fake("sbx.mjs")
    );
    let rig = Rig::with_settings(
        &["extensions/agent", "extensions/terminal", "extensions/ds9"],
        &settings,
    );
    rig.log(
        AGENT,
        &ProviderReady {
            provider: Provider {
                provider: "claude".into(),
                name: "Claude".into(),
                program: CLAUDE.into(),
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
    let listing = rig.spawned();
    assert_eq!(listing.program, fake("ds9.mjs"));
    assert_eq!(listing.args, ["ls", "--json"]);
    listing.send_line(LISTING);
    listing.exit(Some(0));
    rig.wait_for::<SandboxesListed>(DS9, |_| true);
    rig
}

fn data(rig: &Rig) -> PathBuf {
    rig.dir().join("extensions/mozaic-ds9")
}

fn cache(rig: &Rig) -> PathBuf {
    rig.dir().join("cache/extensions/mozaic-ds9")
}

fn prompt(rig: &Rig, stream: &str) {
    let asked = Prompt {
        text: "What does hello.txt say?".into(),
        cwd: "/work".into(),
        attachment: None,
        excerpts: Vec::new(),
    };
    match rig.request(stream, &asked) {
        PromptReply::Ok { value } => assert_eq!(value, Prompted::Queued),
        PromptReply::Err { value } => panic!("the prompt was refused: {value}"),
    }
}

fn answered(rig: &Rig, stream: &str, spawned: Spawned) -> Player {
    let mut player = spawned.play(transcript());
    rig.wait_for::<TurnFinished>(stream, |_| true);
    player.finished().unwrap();
    player
}

fn ds9_offers(rig: &Rig) -> Vec<Provider> {
    rig.facts::<ProviderReady>(AGENT)
        .into_iter()
        .map(|ready| ready.provider)
        .filter(|provider| provider.provider.starts_with("ds9/"))
        .collect()
}

fn flag<'a>(args: &'a [String], name: &str) -> &'a str {
    let at = args
        .iter()
        .position(|arg| arg == name)
        .unwrap_or_else(|| panic!("no {name} in {args:?}"));
    &args[at + 1]
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn a_sandbox_is_offered_only_to_the_terminal_that_chose_it_and_runs_its_claude_through_the_carrier()
{
    let rig = started();
    let chosen = rig.request(IN_SANDBOX, &UseSandbox { name: BOX.into() });
    assert_eq!(chosen, UseSandboxReply::Ok { value: () });
    assert_eq!(
        rig.query(IN_SANDBOX, &StreamProvider {}),
        format!("ds9/{BOX}")
    );
    assert!(ds9_offers(&rig).is_empty());
    prompt(&rig, IN_SANDBOX);
    let probe = rig.spawned();
    assert_eq!(probe.program, "/bin/sh");
    probe.send_line("/opt/homebrew/bin/node");
    probe.exit(Some(0));
    let carrier = rig.spawned();
    let (program, args) = launched(&carrier);
    assert_eq!(program, "node");
    assert!(args[0].ends_with("/carrier.mjs"));
    assert!(Path::new(&args[0]).starts_with(cache(&rig)));
    assert!(Path::new(&args[0]).is_file());
    assert_eq!(flag(&args, "--box"), BOX);
    assert_eq!(flag(&args, "--sbx"), fake("sbx.mjs"));
    assert_eq!(flag(&args, "--ds9"), fake("ds9.mjs"));
    assert_eq!(Path::new(flag(&args, "--state")), data(&rig).as_path());
    assert!(
        carrier
            .env
            .contains(&("MOZAIC_STREAM".to_owned(), IN_SANDBOX.to_owned()))
    );
    let player = answered(&rig, IN_SANDBOX, carrier);
    assert_eq!(
        player.sent("session/new")[0]["params"]["cwd"],
        "/home/agent/workspace"
    );
    let session = rig
        .query(IN_SANDBOX, &CurrentSession {})
        .expect("a session");
    assert_eq!(session.provider, format!("ds9/{BOX}"));
    assert_eq!(
        session.place.as_deref(),
        Some("sandbox ds9-api-k3x9q · laptop")
    );
    assert_eq!(
        std::fs::read_to_string(data(&rig).join(format!("boxes/{BOX}.json"))).unwrap(),
        r#"{"network":"open","side":"local","state":"running"}"#
    );
    rig.wait_for::<SandboxUsed>(DS9, |used| used.terminal == IN_SANDBOX);
    let in_use = rig.query(DS9, &InUse {});
    assert_eq!(in_use.len(), 1);
    assert_eq!(in_use[0].sandbox, BOX);
    let offers = ds9_offers(&rig);
    assert_eq!(offers.len(), 1);
    assert_eq!(offers[0].name, "Claude in ds9-api-k3x9q");

    prompt(&rig, ON_THE_MAC);
    let mac = rig.spawned();
    assert_eq!(launched(&mac).0, CLAUDE);
    let _mac = answered(&rig, ON_THE_MAC, mac);
    assert_eq!(rig.query(ON_THE_MAC, &StreamProvider {}), "claude");
    assert_eq!(ds9_offers(&rig).len(), 1);

    let mut moved = offers[0].clone();
    moved.place = Some("sandbox ds9-api-k3x9q · cloud".into());
    rig.log(AGENT, &ProviderReady { provider: moved });
    rig.wait_for::<ProviderReady>(AGENT, |ready| {
        ready.provider.place.as_deref() == Some("sandbox ds9-api-k3x9q · cloud")
    });
    let session = rig
        .query(IN_SANDBOX, &CurrentSession {})
        .expect("a session");
    assert_eq!(session.ended, None);
    assert!(!player.process().killed());
    assert_eq!(rig.facts::<SessionStarted>(IN_SANDBOX).len(), 1);
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn a_terminal_on_automatic_runs_claude_with_no_ds9_process_file_or_offer() {
    let rig = started();
    prompt(&rig, ON_THE_MAC);
    let mac = rig.spawned();
    assert_eq!(launched(&mac).0, CLAUDE);
    let _mac = answered(&rig, ON_THE_MAC, mac);
    assert!(ds9_offers(&rig).is_empty());
    assert!(
        rig.facts::<ProviderChanged>(AGENT)
            .iter()
            .all(|changed| !changed.status.provider.starts_with("ds9/"))
    );
    assert!(!data(&rig).join("boxes").exists());
    assert!(!cache(&rig).join("link").exists());
    assert!(rig.query(DS9, &InUse {}).is_empty());
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn only_a_listed_claude_sandbox_can_be_used() {
    let rig = started();
    for (name, said) in [
        (CODEX_BOX, "was made for codex"),
        ("ds9-gone-a1b2c", "isn't one of your sandboxes"),
        ("../ds9-api-k3x9q", "isn't a DS9 sandbox's name"),
    ] {
        match rig.request(IN_SANDBOX, &UseSandbox { name: name.into() }) {
            UseSandboxReply::Err { value } => assert!(value.contains(said), "{value}"),
            UseSandboxReply::Ok { .. } => panic!("{name} was used"),
        }
    }
    assert_eq!(rig.query(IN_SANDBOX, &StreamProvider {}), "");
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn a_terminal_whose_sandbox_session_failed_no_longer_counts_as_using_it() {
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
        &SessionFailed {
            provider: format!("ds9/{BOX}"),
            fallback: false,
            reason: "the sandbox stopped".into(),
            name: None,
        },
    );
    rig.wait_for::<SandboxFailed>(DS9, |failed| failed.terminal == IN_SANDBOX);
    rig.wait_for::<SandboxLeft>(DS9, |left| left.terminal == IN_SANDBOX);
    assert!(rig.query(DS9, &InUse {}).is_empty());
}

const INSTALLING: &str = "Installing Node and Claude's adapter in ds9-api-k3x9q";

fn state_of(rig: &Rig) -> (ProviderState, Option<String>) {
    rig.query(AGENT, &ProviderStatuses {})
        .into_iter()
        .find(|status| status.provider == format!("ds9/{BOX}"))
        .map(|status| (status.state, status.detail))
        .expect("a status")
}

fn preparing(rig: &Rig, data: &Path) {
    let file = data.join(format!("boxes/{BOX}.status"));
    std::fs::write(&file, format!(r#"{{"preparing":"{INSTALLING}"}}"#)).unwrap();
    rig.wait_for::<ProviderChanged>(AGENT, |changed| {
        changed.status.provider == format!("ds9/{BOX}")
            && changed.status.state == ProviderState::Preparing
            && changed.status.detail.as_deref() == Some(INSTALLING)
    });
}

fn wait_ready(rig: &Rig) {
    let mut waited = 0;
    while state_of(rig) != (ProviderState::Ready, None) {
        assert!(waited < 100, "still {:?}", state_of(rig));
        std::thread::sleep(std::time::Duration::from_millis(100));
        waited += 1;
    }
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn the_carriers_status_file_says_preparing_with_its_line_and_then_ready() {
    let rig = started();
    assert_eq!(
        rig.request(IN_SANDBOX, &UseSandbox { name: BOX.into() }),
        UseSandboxReply::Ok { value: () }
    );
    prompt(&rig, IN_SANDBOX);
    let probe = rig.spawned();
    probe.send_line("/opt/homebrew/bin/node");
    probe.exit(Some(0));
    let _carrier = rig.spawned();
    assert_eq!(state_of(&rig), (ProviderState::Ready, None));
    let data = data(&rig);
    preparing(&rig, &data);
    std::fs::remove_file(data.join(format!("boxes/{BOX}.status"))).unwrap();
    wait_ready(&rig);
}

#[test]
#[ignore = "loads the built ds9 extension, which the real tier builds"]
fn a_failed_start_clears_a_preparing_line_its_killed_carrier_left_behind() {
    let rig = started();
    assert_eq!(
        rig.request(IN_SANDBOX, &UseSandbox { name: BOX.into() }),
        UseSandboxReply::Ok { value: () }
    );
    prompt(&rig, IN_SANDBOX);
    let probe = rig.spawned();
    probe.send_line("/opt/homebrew/bin/node");
    probe.exit(Some(0));
    let _carrier = rig.spawned();
    let data = data(&rig);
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
    preparing(&rig, &data);
    rig.log(
        IN_SANDBOX,
        &SessionFailed {
            provider: format!("ds9/{BOX}"),
            fallback: false,
            reason: "ds9-api-k3x9q didn't start a session within 30 s".into(),
            name: None,
        },
    );
    rig.wait_for::<SandboxLeft>(DS9, |left| left.terminal == IN_SANDBOX);
    wait_ready(&rig);
    assert!(!data.join(format!("boxes/{BOX}.status")).exists());
}
