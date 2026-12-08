use std::path::Path;
use std::time::Duration;

use mozaic_agent::{
    ChooseProvider, ChooseProviderReply, Prompt, PromptReply, Provider, ProviderReady,
    ProviderState, ProviderStatuses, ProviderWanted, Providers, SessionFailed,
};
use mozaic_test::{Rig, Spawned, until};

const PROVIDERS: &str = "mozaic:agent";
const FIRST: &str = "terminal:a";
const SECOND: &str = "terminal:b";
const ENTRY: &str = "node_modules/@agentclientprotocol/codex-acp/dist/index.js";
const QUIET: Duration = Duration::from_secs(1);

fn launched(spawned: &Spawned) -> (String, Vec<String>) {
    let pid_written = spawned.program == "/bin/sh"
        && spawned
            .args
            .get(1)
            .is_some_and(|script| script.starts_with("echo $$ >"));
    if !pid_written {
        return (spawned.program.clone(), spawned.args.clone());
    }
    (spawned.args[4].clone(), spawned.args[5..].to_vec())
}

fn claude_offered() -> Rig {
    let rig = Rig::new(&[
        "extensions/agent",
        "extensions/terminal",
        "extensions/codex",
    ]);
    rig.log(
        PROVIDERS,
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
    rig
}

fn asked(rig: &Rig, stream: &str) -> PromptReply {
    let asked = Prompt {
        text: "Reply with the word ready".into(),
        cwd: "/work".into(),
        attachment: None,
        excerpts: Vec::new(),
    };
    rig.request(stream, &asked)
}

fn prompt(rig: &Rig, stream: &str) {
    assert!(matches!(asked(rig, stream), PromptReply::Ok { .. }));
}

fn choose_codex(rig: &Rig, stream: &str) {
    choose(rig, stream, "codex");
}

fn choose(rig: &Rig, stream: &str, provider: &str) {
    let chosen = ChooseProvider {
        provider: provider.into(),
    };
    assert_eq!(
        rig.request(stream, &chosen),
        ChooseProviderReply::Ok { value: () }
    );
}

fn codex_status(rig: &Rig) -> Option<(ProviderState, Option<String>)> {
    status_of(rig, "codex")
}

fn status_of(rig: &Rig, provider: &str) -> Option<(ProviderState, Option<String>)> {
    rig.query(PROVIDERS, &ProviderStatuses {})
        .into_iter()
        .find(|status| status.provider == provider)
        .map(|status| (status.state, status.detail))
}

fn keychain(rig: &Rig, found: bool) {
    answer_keychain(&rig.spawned(), found);
}

fn answer_keychain(probe: &Spawned, found: bool) {
    assert_eq!(
        (probe.program.as_str(), probe.args.clone()),
        (
            "/usr/bin/security",
            [
                "find-generic-password",
                "-s",
                "mozaic.openai",
                "-a",
                "api-key"
            ]
            .map(str::to_owned)
            .to_vec()
        )
    );
    probe.exit(Some(if found { 0 } else { 44 }));
}

fn probed(rig: &Rig) -> Spawned {
    let probe = rig.spawned();
    assert_eq!(probe.program, "/bin/sh");
    assert!(
        probe.args[1].contains("command -v node"),
        "{:?}",
        probe.args
    );
    probe.send_line("node\t/usr/local/bin/node");
    probe.send_line("codex\t/usr/local/bin/codex");
    probe.exit(Some(0));
    let npm = rig.spawned();
    assert!(
        npm.args[1].contains("npm install")
            && npm.args[1].contains("'@agentclientprotocol/codex-acp@2.13.0'"),
        "{:?}",
        npm.args
    );
    npm
}

fn installed(npm: &Spawned) -> String {
    let dir = Path::new(&npm.cwd).join("adapters/2.13.0");
    let entry = dir.join(ENTRY);
    std::fs::create_dir_all(entry.parent().unwrap()).unwrap();
    std::fs::write(&entry, "").unwrap();
    let bundled = dir.join("node_modules/@openai/codex");
    std::fs::create_dir_all(&bundled).unwrap();
    std::fs::write(bundled.join("package.json"), r#"{"version":"0.172.0"}"#).unwrap();
    npm.exit(Some(0));
    entry.to_string_lossy().into_owned()
}

#[test]
#[ignore = "loads the built codex extension, which the real tier builds"]
fn a_terminal_on_automatic_runs_claude_and_codex_prepares_nothing_for_it() {
    let rig = claude_offered();
    prompt(&rig, FIRST);
    let mut spawned = [rig.spawned(), rig.spawned()];
    spawned.sort_by_key(|each| launched(each).0);
    let [probe, claude] = spawned;
    assert_eq!(launched(&claude).0, "claude-agent-acp");
    answer_keychain(&probe, false);
    rig.wait_for::<ProviderWanted>(PROVIDERS, |wanted| wanted.strm == FIRST);
    assert!(rig.spawned_within(QUIET).is_none());
    assert_eq!(
        until("Codex (API key)'s status", || status_of(&rig, "codex-key")),
        (
            ProviderState::Unavailable,
            Some("API key: run mozaic key set openai in a terminal".into())
        )
    );
    assert_eq!(
        codex_status(&rig),
        Some((
            ProviderState::Ready,
            Some("sets itself up the first time a terminal uses it".into())
        ))
    );
    assert!(
        rig.query(PROVIDERS, &Providers {})
            .iter()
            .all(|provider| provider.provider != "codex")
    );
}

#[test]
#[ignore = "loads the built codex extension, which the real tier builds"]
fn a_terminal_that_chose_codex_installs_the_adapter_once_and_runs_it_with_no_browser() {
    let rig = claude_offered();
    choose_codex(&rig, FIRST);
    prompt(&rig, FIRST);
    keychain(&rig, false);
    let entry = installed(&probed(&rig));
    let adapter = rig.spawned();
    assert_eq!(
        launched(&adapter),
        ("/usr/local/bin/node".into(), vec![entry.clone()])
    );
    assert!(adapter.env.contains(&("NO_BROWSER".into(), "1".into())));
    assert!(
        adapter
            .env
            .iter()
            .all(|(name, _)| ["PATH", "NO_BROWSER", "MOZAIC_STREAM"].contains(&name.as_str())),
        "{:?}",
        adapter.env
    );
    assert_eq!(codex_status(&rig), Some((ProviderState::Ready, None)));
    choose_codex(&rig, SECOND);
    prompt(&rig, SECOND);
    let second = rig.spawned();
    assert_eq!(
        launched(&second),
        ("/usr/local/bin/node".into(), vec![entry])
    );
}

#[test]
#[ignore = "loads the built codex extension, which the real tier builds"]
fn a_failed_install_is_not_tried_again_at_once() {
    let rig = claude_offered();
    choose_codex(&rig, FIRST);
    prompt(&rig, FIRST);
    keychain(&rig, false);
    let npm = probed(&rig);
    npm.send_line("npm error network");
    npm.exit(Some(1));
    until("Codex unavailable", || {
        codex_status(&rig).filter(|(state, _)| *state == ProviderState::Unavailable)
    });
    choose_codex(&rig, SECOND);
    let refused = asked(&rig, SECOND);
    assert!(
        matches!(&refused, PromptReply::Err { value } if value.contains("npm error network")),
        "{refused:?}"
    );
    assert!(rig.spawned_within(QUIET).is_none());
    assert_eq!(codex_status(&rig).unwrap().0, ProviderState::Unavailable);
}

#[test]
#[ignore = "loads the built codex extension, which the real tier builds"]
fn a_codex_session_refused_for_authentication_leaves_codex_unavailable_saying_to_sign_in() {
    let rig = claude_offered();
    rig.log(
        FIRST,
        &SessionFailed {
            provider: "codex".into(),
            fallback: false,
            reason: "Authentication required".into(),
            name: Some("Codex".into()),
        },
    );
    let (state, detail) = until("Codex unavailable", || codex_status(&rig));
    assert_eq!(state, ProviderState::Unavailable);
    assert_eq!(
        detail.as_deref(),
        Some("Codex isn't signed in: run codex login in a terminal, then ask again")
    );
}

#[test]
#[ignore = "loads the built codex extension, which the real tier builds"]
fn a_terminal_that_chose_codex_with_an_api_key_runs_it_through_the_keychain_wrapper() {
    let rig = claude_offered();
    choose(&rig, FIRST, "codex-key");
    prompt(&rig, FIRST);
    let entry = installed(&probed(&rig));
    keychain(&rig, true);
    let home = rig.spawned();
    assert_eq!(home.program, "/bin/sh");
    assert!(home.args[1].contains("umask 077"), "{:?}", home.args);
    home.exit(Some(0));
    let adapter = rig.spawned();
    let (program, args) = launched(&adapter);
    assert_eq!(program, "/bin/sh");
    assert_eq!(
        args[2..],
        [
            "sh",
            "mozaic.openai",
            "openai",
            "CODEX_API_KEY",
            "/usr/local/bin/node",
            entry.as_str()
        ]
    );
    assert!(args[1].contains("/usr/bin/security find-generic-password"));
    let cache = Path::new(&home.cwd);
    let keyed_home = cache.join("keyed-home").to_string_lossy().into_owned();
    let mut names: Vec<&str> = adapter.env.iter().map(|(name, _)| name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "CODEX_HOME",
            "CODEX_PATH",
            "DEFAULT_AUTH_REQUEST",
            "MOZAIC_STREAM",
            "NO_BROWSER",
            "PATH"
        ]
    );
    assert!(
        adapter
            .env
            .contains(&("CODEX_HOME".into(), keyed_home.clone()))
    );
    let wrapper = std::fs::read_to_string(cache.join("keyed-home/codex")).unwrap();
    assert!(
        wrapper.contains("cli_auth_credentials_store=\"ephemeral\""),
        "{wrapper}"
    );
    assert_eq!(
        status_of(&rig, "codex-key"),
        Some((ProviderState::Ready, None))
    );
    assert!(
        rig.query(PROVIDERS, &Providers {})
            .iter()
            .all(|provider| provider.provider != "codex")
    );
}
