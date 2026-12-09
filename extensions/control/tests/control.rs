#[allow(dead_code)]
mod mozaic_control {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use std::time::Duration;

use mozaic_agent::SessionLive;
use mozaic_attention::{Severity, SignalRaised};
use mozaic_control::{ActionsKnown, ControlSeen, PACKAGE, ThreadState};
use mozaic_test::{Rig, until_within};
use serde_json::{Value, json};

const AGENT: &str = mozaic_agent::PACKAGE;
const ATTENTION: &str = mozaic_attention::PACKAGE;

fn rig() -> Rig {
    Rig::new(&[
        "extensions/control",
        "extensions/attention",
        "extensions/agent",
        "extensions/terminal",
        "extensions/catalog",
    ])
}

fn approval() -> SignalRaised {
    serde_json::from_value(json!({
        "source": "mozaic:agent", "key": "ask-1", "severity": "warn",
        "title": "Claude needs your approval", "panel": "terminal:a", "workspace": null,
        "actions": [{"label": "Allow", "strm": "terminal:a", "request": "mozaic:agent/answer-ask", "payload": "{}"}]
    }))
    .unwrap()
}

fn offering(pkg: &str, requests: &[&str]) -> mozaic_catalog::Extension {
    let requests: Vec<Value> = requests
        .iter()
        .map(|name| json!({"name": name, "doc": null}))
        .collect();
    serde_json::from_value(json!({
        "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
        "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [],
        "requests": requests, "queries": [], "hears": [], "settings": false,
        "apps": [], "scratches": [], "tools": [], "uses": [], "icon": null, "color": null
    }))
    .unwrap()
}

fn answer_date(rig: &Rig) {
    let process = until_within(Duration::from_secs(10), "the zone being read", || {
        rig.spawned_within(Duration::from_millis(200))
            .filter(|process| process.program == "/bin/date")
    });
    process.send_line("-0500");
    process.exit(Some(0));
}

#[test]
#[ignore = "loads the built control extension, which the real tier builds"]
fn a_raised_signal_shows_under_needs_you_with_its_answers_and_an_unchanged_list_records_nothing() {
    let rig = rig();
    rig.log(ATTENTION, &approval());
    let seen = rig.wait_for::<ControlSeen>(PACKAGE, |seen| !seen.needs.is_empty());
    assert_eq!(seen.needs[0].title, "Claude needs your approval");
    assert_eq!(seen.needs[0].severity, mozaic_control::Severity::Warn);
    assert_eq!(seen.needs[0].actions[0].label, "Allow");
    assert_eq!(seen.threads.len(), 0);

    let mut same = approval();
    same.severity = Severity::Warn;
    rig.log(ATTENTION, &same);
    std::thread::sleep(Duration::from_millis(2_500));
    assert_eq!(rig.facts::<ControlSeen>(PACKAGE).len(), 1);

    let badge: u32 = serde_json::from_value(
        serde_json::to_value(rig.query(PACKAGE, &mozaic_control::Needs {})).unwrap(),
    )
    .unwrap();
    assert_eq!(badge, 1);
}

#[test]
#[ignore = "loads the built control extension, which the real tier builds"]
fn a_session_shows_as_a_thread_and_the_buttons_known_follow_the_installed_extensions() {
    let rig = rig();
    rig.log(
        AGENT,
        &SessionLive {
            strm: "terminal:a".into(),
            provider: "claude".into(),
            cwd: "/work".into(),
            panel: "terminal:a".into(),
            workspace: "main".into(),
        },
    );
    answer_date(&rig);
    let seen = rig.wait_for::<ControlSeen>(PACKAGE, |seen| !seen.threads.is_empty());
    assert_eq!(seen.threads[0].state, ThreadState::Live);
    assert_eq!(seen.threads[0].workspace.as_deref(), Some("main"));
    assert_eq!(seen.threads[0].since_text.len(), 5);

    rig.log(
        mozaic_catalog::PACKAGE,
        &mozaic_catalog::ExtensionsLoaded {
            extensions: vec![offering(
                AGENT,
                &["stop-session", "resume-wanted", "end-session"],
            )],
        },
    );
    let known = rig.wait_for::<ActionsKnown>(PACKAGE, |known| known.stop);
    assert_eq!(
        (known.stop, known.resume, known.end, known.r#move),
        (true, true, true, false)
    );
}
