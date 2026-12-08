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
    let chosen = ChooseProvider {
        provider: "codex".into(),
    };
    assert_eq!(
        rig.request(stream, &chosen),
        ChooseProviderReply::Ok { value: () }
    );
}

fn codex_status(rig: &Rig) -> Option<(ProviderState, Option<String>)> {
    rig.query(PROVIDERS, &ProviderStatuses {})
        .into_iter()
        .find(|status| status.provider == "codex")
        .map(|status| (status.state, status.detail))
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
    assert_eq!(rig.spawned().program, "claude-agent-acp");
    rig.wait_for::<ProviderWanted>(PROVIDERS, |wanted| wanted.strm == FIRST);
    assert!(rig.spawned_within(QUIET).is_none());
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
    let entry = installed(&probed(&rig));
    let adapter = rig.spawned();
    assert_eq!(adapter.program, "/usr/local/bin/node");
    assert_eq!(adapter.args, std::slice::from_ref(&entry));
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
        (second.program.as_str(), second.args.clone()),
        ("/usr/local/bin/node", vec![entry])
    );
}

#[test]
#[ignore = "loads the built codex extension, which the real tier builds"]
fn a_failed_install_is_not_tried_again_at_once() {
    let rig = claude_offered();
    choose_codex(&rig, FIRST);
    prompt(&rig, FIRST);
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
