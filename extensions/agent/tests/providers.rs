use std::path::Path;

use mozaic_agent::{
    AgentWanted, AutomaticPicked, ChooseProvider, ChooseProviderReply, CurrentSession, Items,
    Prompt, PromptReply, Prompted, Provider, ProviderChanged, ProviderPicks, ProviderPicksReply,
    ProviderReady, ProviderState, ProviderStatus, ProvidersListed, ResumeWanted, ResumeWantedReply,
    RetryStart, RetryStartReply, SessionBar, SessionEnded, SessionFailed, SessionStarted,
    StreamProvider, TurnFinished, TurnStarted,
};
use mozaic_test::{Line, Player, Rig, Spawned, Transcript};
use serde_json::json;

const PROVIDERS: &str = "mozaic:agent";
const FIRST: &str = "terminal:a";
const SECOND: &str = "terminal:b";
const CLAUDE: &str = "claude-agent-acp";
const FIXTURE_B: &str = "fixture-b";
const REMOTE: &str = "remote";

fn launched(spawned: &Spawned) -> &str {
    assert_eq!(spawned.program, "/bin/sh");
    &spawned.args[4]
}

fn transcript(name: &str) -> Transcript {
    Transcript::load(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/transcripts/{name}.jsonl")),
    )
}

fn started() -> Rig {
    let rig = Rig::new(&[
        "extensions/agent",
        "extensions/terminal",
        "fixtures/extensions/provider",
    ]);
    rig.log(
        PROVIDERS,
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
    rig
}

fn choose(rig: &Rig, stream: &str, provider: &str) {
    let reply = rig.request(
        stream,
        &ChooseProvider {
            provider: provider.into(),
        },
    );
    assert_eq!(reply, ChooseProviderReply::Ok { value: () });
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

fn answered(rig: &Rig, stream: &str, program: &str) -> Player {
    let spawned: Spawned = rig.spawned();
    assert_eq!(launched(&spawned), program);
    let mut player = spawned.play(transcript("read-file"));
    rig.wait_for::<TurnFinished>(stream, |_| true);
    player.finished().unwrap();
    player
}

fn session_provider(rig: &Rig, stream: &str) -> String {
    let session = rig.query(stream, &CurrentSession {}).expect("a session");
    assert_eq!(session.ended, None);
    session.provider
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn two_terminals_run_their_own_providers_side_by_side() {
    let rig = started();
    prompt(&rig, FIRST);
    let _first = answered(&rig, FIRST, CLAUDE);
    choose(&rig, SECOND, FIXTURE_B);
    assert_eq!(rig.query(SECOND, &StreamProvider {}), FIXTURE_B);
    prompt(&rig, SECOND);
    let _second = answered(&rig, SECOND, FIXTURE_B);
    assert_eq!(session_provider(&rig, FIRST), "claude");
    assert_eq!(session_provider(&rig, SECOND), FIXTURE_B);
    assert_eq!(rig.query(FIRST, &StreamProvider {}), "claude");
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn automatic_keeps_the_first_provider_once_another_is_offered_for_a_terminal_that_chose_it() {
    let rig = started();
    choose(&rig, SECOND, FIXTURE_B);
    prompt(&rig, SECOND);
    let _second = answered(&rig, SECOND, FIXTURE_B);
    prompt(&rig, FIRST);
    let _first = answered(&rig, FIRST, CLAUDE);
    assert_eq!(rig.query(FIRST, &StreamProvider {}), "claude");
    let logged: Vec<String> = rig
        .facts::<AutomaticPicked>(PROVIDERS)
        .into_iter()
        .map(|picked| picked.provider)
        .collect();
    assert_eq!(logged, ["claude"]);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn choosing_another_provider_ends_an_idle_session_so_the_next_prompt_starts_with_it() {
    let rig = started();
    prompt(&rig, FIRST);
    let first = answered(&rig, FIRST, CLAUDE);
    choose(&rig, FIRST, FIXTURE_B);
    let ended = rig.wait_for::<SessionEnded>(FIRST, |_| true);
    assert_eq!(ended.reason, "switched to fixture-b");
    assert!(first.process().killed());
    prompt(&rig, FIRST);
    let _again = answered(&rig, FIRST, FIXTURE_B);
    assert_eq!(session_provider(&rig, FIRST), FIXTURE_B);
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn switching_to_a_provider_that_has_not_offered_yet_names_it_from_its_status() {
    let rig = started();
    rig.log(
        PROVIDERS,
        &ProviderChanged {
            status: ProviderStatus {
                provider: "later".into(),
                name: "Later".into(),
                state: ProviderState::Ready,
                detail: None,
            },
        },
    );
    prompt(&rig, FIRST);
    let _first = answered(&rig, FIRST, CLAUDE);
    choose(&rig, FIRST, "later");
    let ended = rig.wait_for::<SessionEnded>(FIRST, |_| true);
    assert_eq!(ended.reason, "switched to Later");
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn choosing_another_provider_mid_turn_is_refused_and_keeps_the_turn() {
    let rig = started();
    prompt(&rig, FIRST);
    let spawned = rig.spawned();
    let lines = transcript("read-file");
    let asked = lines
        .position(
            |line| matches!(line, Line::Client(message) if message["method"] == "session/prompt"),
        )
        .expect("the transcript prompts");
    let mut player = spawned.play(lines.through(asked + 1));
    player.finished().unwrap();
    rig.wait_for::<TurnStarted>(FIRST, |_| true);
    let reply = rig.request(
        FIRST,
        &ChooseProvider {
            provider: FIXTURE_B.into(),
        },
    );
    assert_eq!(
        reply,
        ChooseProviderReply::Err {
            value: "Stop Claude's turn first".into()
        }
    );
    assert!(!player.process().killed());
    assert_eq!(rig.query(FIRST, &StreamProvider {}), "claude");
}

fn logged_session(rig: &Rig, stream: &str, provider: &str) {
    rig.log(
        stream,
        &SessionStarted {
            provider: provider.into(),
            session_id: format!("{stream}-session"),
            cwd: "/work".into(),
            agent_version: "1.0.0".into(),
            adapter_version: None,
            mode: Some("default".into()),
            modes: vec!["default".into()],
            steering: true,
            options: Vec::new(),
            place: None,
        },
    );
}

fn resumed() -> Transcript {
    let mut lines = transcript("read-file").through(2);
    lines.lines.extend([
        Line::Client(json!({"jsonrpc": "2.0", "id": "r1", "method": "session/resume"})),
        Line::Agent(json!({"jsonrpc": "2.0", "id": "r1", "result": {
            "modes": {"currentModeId": "default", "availableModes": [{"id": "default", "name": "Manual"}]},
            "configOptions": [],
        }})),
    ]);
    lines
}

fn resume(rig: &Rig, stream: &str, program: &str) {
    let reply = rig.request(stream, &ResumeWanted {});
    assert!(matches!(reply, ResumeWantedReply::Ok { .. }));
    let spawned = rig.spawned();
    assert_eq!(launched(&spawned), program);
    let mut player = spawned.play(resumed());
    player.finished().unwrap();
    let sent = player.sent("session/resume");
    assert_eq!(sent[0]["params"]["sessionId"], format!("{stream}-session"));
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_restart_resumes_each_terminal_with_the_provider_that_started_it() {
    let rig = started();
    logged_session(&rig, FIRST, "claude");
    choose(&rig, FIRST, FIXTURE_B);
    choose(&rig, SECOND, FIXTURE_B);
    logged_session(&rig, SECOND, FIXTURE_B);
    choose(&rig, SECOND, "");
    resume(&rig, FIRST, CLAUDE);
    resume(&rig, SECOND, FIXTURE_B);
    assert_eq!(rig.query(FIRST, &StreamProvider {}), "claude");
    assert_eq!(rig.query(SECOND, &StreamProvider {}), FIXTURE_B);
}

fn remote() -> ProviderReady {
    ProviderReady {
        provider: Provider {
            provider: REMOTE.into(),
            name: "Remote".into(),
            program: REMOTE.into(),
            args: Vec::new(),
            env: Vec::new(),
            agent_version: "1.0.0".into(),
            adapter_version: None,
            adapter: None,
            meta: None,
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: Some("/sandbox/work".into()),
            place: Some("sandbox ds9-x, cloud".into()),
        },
    }
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_provider_that_runs_elsewhere_works_in_its_folder_and_says_where_it_runs() {
    let rig = started();
    rig.log(PROVIDERS, &remote());
    choose(&rig, FIRST, REMOTE);
    prompt(&rig, FIRST);
    let spawned = rig.spawned();
    assert_eq!(spawned.cwd, "/work");
    assert!(
        spawned
            .env
            .contains(&("MOZAIC_STREAM".to_owned(), FIRST.to_owned()))
    );
    let mut player = spawned.play(transcript("read-file"));
    rig.wait_for::<TurnFinished>(FIRST, |_| true);
    player.finished().unwrap();
    assert_eq!(
        player.sent("session/new")[0]["params"]["cwd"],
        "/sandbox/work"
    );
    let session = rig.query(FIRST, &CurrentSession {}).expect("a session");
    assert_eq!(session.place.as_deref(), Some("sandbox ds9-x, cloud"));
    let logged = rig.facts::<ProviderReady>(PROVIDERS);
    assert!(logged.iter().all(|ready| ready.provider.env.is_empty()));
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_provider_that_couldnt_start_says_so_and_retry_starts_it_again() {
    let rig = started();
    choose(&rig, FIRST, FIXTURE_B);
    prompt(&rig, FIRST);
    let failing = rig.spawned();
    assert_eq!(launched(&failing), FIXTURE_B);
    failing.exit(Some(1));
    let failed = rig.wait_for::<SessionFailed>(FIRST, |_| true);
    assert_eq!(failed.name.as_deref(), Some("Fixture B"));
    let items = rig.query(FIRST, &Items { count: 10 });
    let line = serde_json::to_value(items.last().expect("a line")).unwrap();
    assert_eq!(
        line["title"],
        format!("Fixture B couldn't start: {}", failed.reason)
    );
    assert_eq!(line["buttons"][0]["label"], "Retry");
    let reply = rig.request(FIRST, &RetryStart {});
    assert_eq!(reply, RetryStartReply::Ok { value: () });
    let _again = answered(&rig, FIRST, FIXTURE_B);
    assert_eq!(session_provider(&rig, FIRST), FIXTURE_B);
    assert!(rig.query(FIRST, &Items { count: 10 }).iter().all(|item| {
        !serde_json::to_value(item).unwrap()["title"]
            .as_str()
            .is_some_and(|title| title.contains("couldn't start"))
    }));
}

fn picks(rig: &Rig, stream: &str) -> Vec<mozaic_ui::Entry> {
    match rig.request(stream, &ProviderPicks {}) {
        ProviderPicksReply::Ok { value } => value,
        ProviderPicksReply::Err { value } => panic!("the picks were refused: {value}"),
    }
}

fn provider_on_bar(rig: &Rig, stream: &str) -> Option<mozaic_ui::Item> {
    rig.query(stream, &SessionBar {})
        .into_iter()
        .find_map(|item| match item.block {
            mozaic_ui::Block::Menu(menu) if item.key == "provider" => Some(menu),
            _ => None,
        })
}

#[test]
#[ignore = "loads the built agent extension, which the real tier builds"]
fn a_fresh_terminal_picks_a_provider_before_any_session_and_its_bar_names_it() {
    let rig = started();
    choose(&rig, SECOND, FIXTURE_B);
    prompt(&rig, SECOND);
    let _fixture = answered(&rig, SECOND, FIXTURE_B);
    for (provider, name) in [("claude", "Claude"), (FIXTURE_B, "Fixture B")] {
        rig.log(
            PROVIDERS,
            &ProviderChanged {
                status: ProviderStatus {
                    provider: provider.into(),
                    name: name.into(),
                    state: ProviderState::Ready,
                    detail: None,
                },
            },
        );
    }
    assert!(provider_on_bar(&rig, FIRST).is_none());
    let before = picks(&rig, FIRST);
    let labels: Vec<&str> = before.iter().map(|pick| pick.label.as_str()).collect();
    assert_eq!(
        labels.len(),
        3,
        "Automatic and both providers, got {labels:?}"
    );
    assert!(before[0].current && before[0].description.is_none());
    choose(&rig, FIRST, FIXTURE_B);
    let after = picks(&rig, FIRST);
    let current: Vec<bool> = after.iter().map(|pick| pick.current).collect();
    assert_eq!(current, [false, false, true]);
    assert_eq!(
        after[0].description.as_deref(),
        Some("Starts a new conversation")
    );
    assert_eq!(
        rig.request(
            FIRST,
            &AgentWanted {
                cwd: "/work".into()
            }
        ),
        mozaic_agent::AgentWantedReply::Ok { value: () }
    );
    let listed = rig.wait_for::<ProvidersListed>(FIRST, |listed| listed.providers.len() == 2);
    let names: Vec<&str> = listed
        .providers
        .iter()
        .map(|pick| pick.name.as_str())
        .collect();
    assert_eq!(names, ["Claude", "Fixture B"]);
    let item = provider_on_bar(&rig, FIRST).expect("the provider on the bar");
    assert_eq!(item.text, "Fixture B");
    assert_eq!(item.more.as_deref(), Some("provider-picks"));
}
