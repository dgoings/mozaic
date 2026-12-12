#![expect(clippy::disallowed_methods)]

mod common;

use std::collections::HashMap;
use std::process::Command;
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use mozaic_content::ContentRef;
use mozaic_host::{
    Asked, Budgets, Cache, Check, CorePackage, FoldHost, Origin, Outlets, ReactorHost,
    ReactorNotice, ReactorSpec, Role, Settings, Spec, SystemProcesses, engine,
};
use mozaic_log::{Durability, Log, NewEvent, Stored, StoredRow};
use mozaic_reply::Reply;
use serde_json::{Value, json};
use tempfile::TempDir;

const TERMINAL: &str = "mozaic:terminal";
const ECHO: &str = "fixture:echo";
const CORE: &str = "core:upper";
const STREAM: &str = "terminal:a";
const DEADLINE: Duration = Duration::from_secs(10);
const WINDOW: &str = "test window";

type Kept = Arc<Mutex<Vec<(String, Vec<u8>)>>>;
type Murmurs = Arc<Mutex<Vec<(String, String, String)>>>;

struct Rig {
    log: Arc<Log>,
    kept: Kept,
    murmurs: Murmurs,
    logs: std::path::PathBuf,
    notices: Receiver<anyhow::Result<ReactorNotice>>,
    reactors: ReactorHost,
    spec: ReactorSpec,
    _folds: FoldHost,
    _dir: TempDir,
}

impl Rig {
    fn new(check: Check) -> Self {
        let rig = Self::without_environment(check);
        rig.reactors.set_environment(environment());
        rig
    }

    fn without_environment(check: Check) -> Self {
        Self::after(check, |_| {})
    }

    fn after(check: Check, before: impl FnOnce(&Log)) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log =
            Arc::new(Log::open_with(&dir.path().join("log.sqlite"), Durability::Normal).unwrap());
        before(&log);
        let engine = engine().unwrap();
        let kept = Kept::default();
        let murmurs = Murmurs::default();
        let cache = Cache::new(dir.path().join("cache"), engine.clone());
        let terminal = cache
            .install(&common::built("extensions/terminal/folds.wasm"))
            .unwrap();
        let echo_folds = cache
            .install(&common::built("fixtures/extensions/echo/folds.wasm"))
            .unwrap();
        let echo = cache
            .install_reactor(&common::built("fixtures/extensions/echo/reactor.wasm"))
            .unwrap();
        let (folds, _) = FoldHost::spawn(
            engine.clone(),
            cache,
            Arc::clone(&log),
            Settings::default(),
            Duration::from_secs(60),
        )
        .unwrap();
        for (package, version, folded, installed) in [
            (TERMINAL, "0.3.0", "block-started", terminal),
            (ECHO, "0.1.0", "echoed", echo_folds),
        ] {
            folds
                .install(Spec {
                    package: package.into(),
                    version: version.into(),
                    folds: vec![format!("{package}/{folded}")],
                    installed,
                    budgets: Budgets::default(),
                })
                .wait()
                .unwrap();
        }
        let (reactors, notices) = ReactorHost::spawn(
            engine.clone(),
            Cache::new(dir.path().join("cache"), engine),
            Arc::clone(&log),
            folds.reader().unwrap(),
            dir.path().join("logs"),
            Outlets {
                emitted: Arc::new(|_| {}),
                put_content: {
                    let kept = Arc::clone(&kept);
                    Arc::new(move |kind, bytes| {
                        let mut kept = kept.lock().unwrap();
                        let bytes_len = bytes.len() as u64;
                        kept.push((kind.to_owned(), bytes));
                        Ok(ContentRef {
                            hash: format!("hash-{}", kept.len()),
                            bytes: bytes_len,
                        })
                    })
                },
                read_content: {
                    let kept = Arc::clone(&kept);
                    Arc::new(move |hash| {
                        let kept = kept.lock().unwrap();
                        Ok(hash
                            .strip_prefix("hash-")
                            .and_then(|index| index.parse::<usize>().ok())
                            .and_then(|index| kept.get(index.checked_sub(1)?))
                            .map(|(_, bytes)| bytes.clone()))
                    })
                },
                settings: Arc::new(|_| None),
                processes: Arc::new(SystemProcesses::default()),
                live: {
                    let murmurs = Arc::clone(&murmurs);
                    Arc::new(move |stream, type_name, payload| {
                        murmurs.lock().unwrap().push((
                            stream.to_owned(),
                            type_name.to_owned(),
                            payload.to_owned(),
                        ));
                    })
                },
                notify: Arc::new(|_, _, _| {}),
                show_panel: Arc::new(|_| {}),
                save_settings: Arc::new(|_, _| {
                    let (answer, reply) = mozaic_reply::channel("settings");
                    answer.send(Err(anyhow::anyhow!("these tests don't save settings")));
                    reply
                }),
                core: HashMap::from([(CORE.to_owned(), upper())]),
            },
        )
        .unwrap();
        let spec = ReactorSpec {
            package: ECHO.into(),
            version: "0.1.0".into(),
            reacts: vec![format!("{TERMINAL}/block-started")],
            requests: vec![
                format!("{ECHO}/shout"),
                format!("{ECHO}/delayed"),
                format!("{ECHO}/variable"),
                format!("{ECHO}/keep"),
                format!("{ECHO}/recall"),
                format!("{ECHO}/murmur"),
                format!("{ECHO}/relay"),
            ],
            installed: echo,
            fuel: 1_000_000_000,
            fuel_origin: Origin::Default,
            check,
            env: vec![("MOZAIC_EXTENSION_DATA".into(), "/data/echo".into())],
            logs: vec![(format!("{TERMINAL}/cwd-changed"), "0.3.0".into())],
        };
        reactors.install(spec.clone()).wait().unwrap();
        Rig {
            log,
            kept,
            murmurs,
            logs: dir.path().join("logs"),
            notices,
            reactors,
            spec,
            _folds: folds,
            _dir: dir,
        }
    }

    fn start_block(&self, command: &str) -> Stored {
        self.log
            .append(NewEvent {
                stream: STREAM,
                source: TERMINAL,
                caused_by: None,
                type_name: &format!("{TERMINAL}/block-started"),
                version: "0.3.0",
                payload: &json!({"command": command, "cwd": "/", "styledCommand": null}),
            })
            .wait()
            .unwrap()
    }

    fn emitted(&self, name: &str) -> Vec<StoredRow> {
        let type_name = format!("{ECHO}/{name}");
        let reader = self.log.reader().unwrap();
        [STREAM, ECHO]
            .into_iter()
            .flat_map(|stream| reader.after(stream, 0, 100).unwrap())
            .filter(|row| row.type_name == type_name)
            .collect()
    }

    fn wait_for(&self, name: &str) -> StoredRow {
        let mut found = None;
        wait_until(&format!("a {name}"), || {
            found = self.emitted(name).pop();
            found.is_some()
        });
        found.unwrap()
    }

    fn reload(&self) {
        self.reactors
            .install(self.spec.clone())
            .wait_timeout(DEADLINE)
            .expect("the reactor host didn't answer the reload within the deadline")
            .unwrap();
    }

    fn next_notice(&self) -> ReactorNotice {
        self.notices.recv_timeout(DEADLINE).unwrap().unwrap()
    }

    fn ask(&self, name: &str, payload: Value) -> Reply<String> {
        self.reactors.request(Asked {
            stream: STREAM.into(),
            type_name: format!("{ECHO}/{name}"),
            payload,
            source: WINDOW.into(),
        })
    }

    fn rows(&self) -> Vec<StoredRow> {
        self.log.reader().unwrap().after(STREAM, 0, 100).unwrap()
    }
}

fn upper() -> CorePackage {
    CorePackage {
        version: "0.2.0".into(),
        check: Arc::new(|_, _, payload| match payload.get("text") {
            Some(_) => Ok(()),
            None => Err("no text to upper-case".into()),
        }),
        answer: Arc::new(|asked: Asked| {
            let (answer, reply) = mozaic_reply::channel("the test's core package");
            let text = asked.payload["text"].as_str().unwrap_or_default();
            answer.send(Ok(json!({"_tag": "ok", "value": text.to_uppercase()})));
            reply
        }),
    }
}

fn replied(reply: Reply<String>) -> Value {
    serde_json::from_str(&reply.wait_timeout(DEADLINE).unwrap().unwrap()).unwrap()
}

fn failed(reply: Reply<String>) -> String {
    let reply = replied(reply);
    assert_eq!(reply["_tag"], "failed", "{reply}");
    reply["value"].as_str().unwrap().to_owned()
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < DEADLINE,
            "no {what} within {DEADLINE:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn sleeping(seconds: u32) -> bool {
    Command::new("pgrep")
        .args(["-f", &format!("^/bin/sleep {seconds}$")])
        .output()
        .unwrap()
        .status
        .success()
}

fn unique_seconds() -> u32 {
    80_000 + std::process::id() % 10_000
}

fn payload(row: &StoredRow) -> Value {
    serde_json::from_str(&row.payload).unwrap()
}

fn environment() -> Vec<(String, String)> {
    vec![
        ("PATH".into(), "/usr/bin:/bin".into()),
        (
            "MOZAIC_TEST_GREETING".into(),
            "hello from the login shell".into(),
        ),
    ]
}

fn accept_all() -> Check {
    Arc::new(|role, _, payload| match (role, payload["_tag"].as_str()) {
        (Role::Reply, Some("ok" | "err")) | (Role::Fact | Role::Live | Role::Request, _) => Ok(()),
        (Role::Reply, _) => Err(format!("{payload} isn't an ok or an err")),
    })
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_hears_a_fact_runs_a_process_and_emits_after_a_timer() {
    let rig = Rig::new(accept_all());
    let started = rig.start_block("hello there");
    let echoed = rig.wait_for("echoed");
    assert_eq!(payload(&echoed), json!({"text": "hello there"}));
    assert_eq!(echoed.caused_by, Some(started.id));
    assert_eq!(echoed.source, ECHO);
    assert_eq!(echoed.version, "0.1.0");
    let ticked = rig.wait_for("ticked");
    assert_eq!(payload(&ticked), json!({"afterMs": 20}));
    assert_eq!(ticked.caused_by, Some(started.id));
    assert!(ticked.ts >= echoed.ts + 20);
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_fact_the_check_refuses_is_not_logged() {
    let rig = Rig::new(Arc::new(|_, type_name, _| {
        if type_name == "fixture:echo/ticked" {
            Err("refused".into())
        } else {
            Ok(())
        }
    }));
    rig.start_block("one");
    rig.wait_for("echoed");
    std::thread::sleep(Duration::from_millis(200));
    assert!(rig.emitted("ticked").is_empty());
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_fact_over_64_kb_is_logged_and_flagged_once_in_the_extensions_log() {
    let rig = Rig::new(accept_all());
    let long = "x".repeat(70 * 1024);
    for _ in 0..2 {
        rig.start_block(&long);
    }
    wait_until("both long facts", || rig.emitted("echoed").len() == 2);
    let stderr = std::fs::read_to_string(rig.logs.join("fixture-echo.log")).unwrap();
    assert_eq!(
        stderr.matches("a `fixture:echo/echoed` was 70 KB").count(),
        1,
        "{stderr}"
    );
    assert!(stderr.contains("content store"), "{stderr}");
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_crashed_reactor_restarts_fresh_and_hears_why() {
    let rig = Rig::new(accept_all());
    rig.start_block("trap");
    let ReactorNotice::Restarted { package, reason } = rig.next_notice() else {
        panic!("expected a restart");
    };
    assert_eq!(package, ECHO);
    assert!(reason.contains("unreachable"), "{reason}");
    let mut heard = Vec::new();
    wait_until("the restart after the crash", || {
        heard = rig.emitted("recovered").iter().map(payload).collect();
        heard.contains(&json!({"reason": reason}))
    });
    assert_eq!(heard[0], json!({"reason": "Mozaic started"}));
    let stderr = std::fs::read_to_string(rig.logs.join("fixture-echo.log")).unwrap();
    assert!(stderr.contains("asked to trap"), "{stderr}");
    assert!(
        stderr.contains(&format!("mozaicd: crashed and restarted: {reason}")),
        "{stderr}"
    );
    rig.start_block("after");
    assert_eq!(payload(&rig.wait_for("echoed")), json!({"text": "after"}));
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_runs_on_the_fuel_it_is_given_while_it_runs_and_says_where_it_came_from() {
    let rig = Rig::new(accept_all());
    let seconds = unique_seconds() + 3;
    rig.start_block(&format!("hold {seconds}"));
    wait_until("held process", || sleeping(seconds));
    rig.reactors.set_fuel(ECHO, 5_000_000, Origin::Setting);
    rig.start_block("after");
    assert_eq!(payload(&rig.wait_for("echoed")), json!({"text": "after"}));
    assert!(sleeping(seconds), "setting its fuel restarted it");
    for _ in 0..2 {
        rig.start_block("spin");
        let ReactorNotice::Restarted { package, reason } = rig.next_notice() else {
            panic!("expected a restart");
        };
        assert_eq!(package, ECHO);
        assert_eq!(
            reason,
            "ran out of fuel: its budget of 5000000 comes from your settings"
        );
    }
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reloaded_reactor_starts_fresh_hears_why_and_its_old_work_stops() {
    let rig = Rig::new(accept_all());
    let seconds = unique_seconds() + 2;
    rig.start_block(&format!("hold {seconds}"));
    wait_until("held process", || sleeping(seconds));
    let waiting = rig.ask(
        "delayed",
        json!({"text": "late", "afterMs": 5000, "withinMs": 9000}),
    );
    wait_until("the request logged", || rig.rows().len() == 2);
    std::thread::sleep(Duration::from_millis(200));
    rig.reload();
    assert_eq!(
        rig.next_notice(),
        ReactorNotice::Reloaded {
            package: ECHO.into()
        }
    );
    assert_eq!(
        payload(&rig.wait_for("recovered")),
        json!({"reason": "it was reloaded"})
    );
    wait_until("killed process", || !sleeping(seconds));
    assert_eq!(failed(waiting), "fixture:echo was reloaded");
    rig.start_block("after");
    assert_eq!(payload(&rig.wait_for("echoed")), json!({"text": "after"}));
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_crash_kills_the_processes_the_reactor_started() {
    let rig = Rig::new(accept_all());
    let seconds = unique_seconds();
    rig.start_block(&format!("hold {seconds}"));
    wait_until("held process", || sleeping(seconds));
    rig.start_block("trap");
    wait_until("killed process", || !sleeping(seconds));
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn stopping_the_host_kills_the_processes_reactors_started() {
    let rig = Rig::new(accept_all());
    let seconds = unique_seconds() + 1;
    rig.start_block(&format!("hold {seconds}"));
    wait_until("held process", || sleeping(seconds));
    drop(rig);
    wait_until("killed process", || !sleeping(seconds));
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_that_crashes_three_times_in_five_minutes_stays_stopped() {
    let rig = Rig::new(accept_all());
    for _ in 0..2 {
        rig.start_block("trap");
        assert!(matches!(rig.next_notice(), ReactorNotice::Restarted { .. }));
    }
    rig.start_block("trap");
    let ReactorNotice::Failed { package, reason } = rig.next_notice() else {
        panic!("expected it to stay stopped");
    };
    assert_eq!(package, ECHO);
    assert!(reason.contains("3 times within 5 minutes"), "{reason}");
    let stderr = std::fs::read_to_string(rig.logs.join("fixture-echo.log")).unwrap();
    assert_eq!(
        stderr.matches("mozaicd: crashed and restarted: ").count(),
        2,
        "{stderr}"
    );
    assert!(
        stderr.contains(&format!("mozaicd: stopped: {reason}")),
        "{stderr}"
    );
    rig.start_block("later");
    std::thread::sleep(Duration::from_millis(200));
    assert!(rig.emitted("echoed").is_empty());
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn nothing_reaches_a_reactor_until_the_environment_is_set_and_then_nothing_is_missed() {
    let rig = Rig::without_environment(accept_all());
    rig.start_block("early");
    std::thread::sleep(Duration::from_millis(200));
    assert!(rig.emitted("echoed").is_empty());
    assert!(rig.emitted("recovered").is_empty());
    rig.reactors.set_environment(environment());
    assert_eq!(payload(&rig.wait_for("echoed")), json!({"text": "early"}));
    assert_eq!(
        payload(&rig.wait_for("recovered")),
        json!({"reason": "Mozaic started"})
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_process_gets_the_environment_it_was_given_and_nothing_else() {
    let rig = Rig::new(accept_all());
    rig.start_block("printenv MOZAIC_TEST_GREETING");
    let greeting = rig.wait_for("echoed");
    assert_eq!(
        payload(&greeting),
        json!({"text": "hello from the login shell"})
    );
    rig.start_block("printenv HOME");
    wait_until("a second echo", || rig.emitted("echoed").len() == 2);
    assert_eq!(payload(&rig.emitted("echoed")[1]), json!({"text": ""}));
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_request_answered_now_is_logged_with_its_reply_and_the_asker_hears_it() {
    let rig = Rig::new(accept_all());
    assert_eq!(
        replied(rig.ask("shout", json!({"text": "hi"}))),
        json!({"_tag": "ok", "value": "HI"})
    );
    let rows = rig.rows();
    let [request, reply] = rows.as_slice() else {
        panic!("expected a request and its reply: {rows:?}");
    };
    assert_eq!(
        (request.type_name.as_str(), request.source.as_str()),
        ("fixture:echo/shout", WINDOW)
    );
    assert_eq!(payload(request), json!({"text": "hi"}));
    assert_eq!(
        (
            reply.type_name.as_str(),
            reply.source.as_str(),
            reply.version.as_str()
        ),
        ("fixture:echo/shout#reply", ECHO, "0.1.0")
    );
    assert_eq!(reply.caused_by, Some(request.id));
    assert_eq!(
        replied(rig.ask("shout", json!({"text": ""}))),
        json!({"_tag": "err", "value": "nothing to shout"})
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_core_packages_request_is_checked_answered_by_the_daemon_and_logged_like_any_other() {
    let rig = Rig::new(accept_all());
    let ask = |payload: Value| {
        rig.reactors.request(Asked {
            stream: STREAM.into(),
            type_name: format!("{CORE}/upper"),
            payload,
            source: WINDOW.into(),
        })
    };
    assert_eq!(
        replied(ask(json!({"text": "hi"}))),
        json!({"_tag": "ok", "value": "HI"})
    );
    let rows = rig.rows();
    let [request, reply] = rows.as_slice() else {
        panic!("expected a request and its reply: {rows:?}");
    };
    assert_eq!(
        (
            request.type_name.as_str(),
            request.source.as_str(),
            request.version.as_str()
        ),
        ("core:upper/upper", WINDOW, "0.2.0")
    );
    assert_eq!(
        (reply.type_name.as_str(), reply.source.as_str()),
        ("core:upper/upper#reply", "mozaicd")
    );
    assert_eq!(reply.caused_by, Some(request.id));
    let refused = ask(json!({})).wait_timeout(DEADLINE).unwrap();
    assert_eq!(refused.unwrap_err().to_string(), "no text to upper-case");
    assert_eq!(rig.rows().len(), 2);
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_asks_a_request_of_its_own_and_hears_the_reply() {
    let rig = Rig::new(accept_all());
    assert_eq!(
        replied(rig.ask("relay", json!({"text": "hi"}))),
        json!({"_tag": "ok", "value": "relayed HI"})
    );
    let rows = rig.rows();
    let asked: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| (row.type_name.as_str(), row.source.as_str()))
        .collect();
    assert_eq!(
        asked,
        [
            ("fixture:echo/relay", WINDOW),
            ("fixture:echo/shout", ECHO),
            ("fixture:echo/shout#reply", ECHO),
            ("fixture:echo/relay#reply", ECHO),
        ]
    );
    assert_eq!(
        replied(rig.ask("relay", json!({"text": ""}))),
        json!({"_tag": "err", "value": "nothing to shout"})
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_logs_another_packages_fact_its_wit_lists_with_that_packages_version() {
    let rig = Rig::new(accept_all());
    let block = rig.start_block("log-cwd /tmp");
    let mut logged = None;
    wait_until("a logged cwd change", || {
        logged = rig
            .rows()
            .into_iter()
            .find(|row| row.type_name == format!("{TERMINAL}/cwd-changed"));
        logged.is_some()
    });
    let logged = logged.unwrap();
    assert_eq!(
        (logged.source.as_str(), logged.version.as_str()),
        (ECHO, "0.3.0")
    );
    assert_eq!(logged.caused_by, Some(block.id));
    assert_eq!(payload(&logged), json!({"cwd": "/tmp"}));
    rig.start_block("log-session");
    assert_eq!(
        payload(&rig.wait_for("refused")),
        json!({"reason": "a reactor logs its own package's facts and those its WIT lists in `logs`, and `mozaic:terminal/session-started` is neither for `fixture:echo`"})
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_puts_content_under_a_kind_named_for_its_package() {
    let rig = Rig::new(accept_all());
    assert_eq!(
        replied(rig.ask("keep", json!({"text": "hello"}))),
        json!({"_tag": "ok", "value": "hash-1 5"})
    );
    assert_eq!(
        *rig.kept.lock().unwrap(),
        [("fixture:echo/note".to_owned(), b"hello".to_vec())]
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_reads_back_content_and_hears_when_its_gone() {
    let rig = Rig::new(accept_all());
    replied(rig.ask("keep", json!({"text": "hello"})));
    assert_eq!(
        replied(rig.ask("recall", json!({"hash": "hash-1"}))),
        json!({"_tag": "ok", "value": "hello"})
    );
    assert_eq!(
        replied(rig.ask("recall", json!({"hash": "hash-9"}))),
        json!({"_tag": "err", "value": "content `hash-9` is gone"})
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_live_update_is_checked_and_handed_on_without_being_logged() {
    let rig = Rig::new(Arc::new(|role, type_name, _| match role {
        Role::Live if type_name == "fixture:echo/murmured" => Ok(()),
        Role::Live => Err(format!("`{type_name}` isn't a live update")),
        Role::Fact | Role::Request | Role::Reply => Ok(()),
    }));
    assert_eq!(
        replied(rig.ask("murmur", json!({"text": "psst"}))),
        json!({"_tag": "ok", "value": null})
    );
    assert_eq!(
        *rig.murmurs.lock().unwrap(),
        [(
            STREAM.to_owned(),
            "fixture:echo/murmured".to_owned(),
            r#"{"text":"psst"}"#.to_owned()
        )]
    );
    let logged: Vec<String> = rig.rows().into_iter().map(|row| row.type_name).collect();
    assert_eq!(logged, ["fixture:echo/murmur", "fixture:echo/murmur#reply"]);
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reactor_sees_only_the_environment_it_was_installed_with() {
    let rig = Rig::new(accept_all());
    assert_eq!(
        replied(rig.ask("variable", json!({"name": "MOZAIC_EXTENSION_DATA"}))),
        json!({"_tag": "ok", "value": "/data/echo"})
    );
    assert_eq!(
        replied(rig.ask("variable", json!({"name": "HOME"})))["_tag"],
        "err"
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_request_nothing_can_answer_is_refused_before_it_is_logged() {
    let rig = Rig::new(Arc::new(|role, _, _| match role {
        Role::Request => Err("not a shout".into()),
        Role::Fact | Role::Live | Role::Reply => Ok(()),
    }));
    let unknown = rig.reactors.request(Asked {
        stream: STREAM.into(),
        type_name: "fixture:none/ask".into(),
        payload: json!({}),
        source: WINDOW.into(),
    });
    assert_eq!(
        unknown
            .wait_timeout(DEADLINE)
            .unwrap()
            .unwrap_err()
            .to_string(),
        "nothing answers `fixture:none/ask`: fixture:none has no running reactor"
    );
    let invalid = rig.ask("shout", json!({"text": "hi"}));
    assert_eq!(
        invalid
            .wait_timeout(DEADLINE)
            .unwrap()
            .unwrap_err()
            .to_string(),
        "not a shout"
    );
    assert!(rig.rows().is_empty());
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn the_daemon_writes_the_reply_when_a_handler_errs_or_crashes() {
    let rig = Rig::new(accept_all());
    assert_eq!(
        failed(rig.ask("shout", json!({"text": "fail"}))),
        "asked to fail"
    );
    let crashed = failed(rig.ask("shout", json!({"text": "trap"})));
    assert!(
        crashed.starts_with("fixture:echo crashed: ") && crashed.contains("unreachable"),
        "{crashed}"
    );
    let replies: Vec<StoredRow> = rig
        .rows()
        .into_iter()
        .filter(|row| row.type_name == "fixture:echo/shout#reply")
        .collect();
    assert_eq!(replies.len(), 2);
    assert!(replies.iter().all(|reply| reply.source == "mozaicd"));
    assert_eq!(
        replied(rig.ask("shout", json!({"text": "again"}))),
        json!({"_tag": "ok", "value": "AGAIN"})
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn an_answer_given_later_arrives_through_reply() {
    let rig = Rig::new(accept_all());
    let started = Instant::now();
    let reply = rig.ask(
        "delayed",
        json!({"text": "done", "afterMs": 100, "withinMs": 5000}),
    );
    assert_eq!(replied(reply), json!({"_tag": "ok", "value": "done"}));
    assert!(started.elapsed() >= Duration::from_millis(100));
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reply_sent_before_a_later_handler_returns_answers_the_request() {
    let rig = Rig::new(accept_all());
    let reply = rig.ask(
        "delayed",
        json!({"text": "at once", "afterMs": 0, "withinMs": 60000}),
    );
    assert_eq!(replied(reply), json!({"_tag": "ok", "value": "at once"}));
    let replies: Vec<StoredRow> = rig
        .rows()
        .into_iter()
        .filter(|row| row.type_name == "fixture:echo/delayed#reply")
        .collect();
    assert_eq!(replies.len(), 1);
    assert_eq!(replies[0].source, ECHO);
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_request_not_answered_in_the_time_its_handler_asked_for_fails_and_a_late_reply_is_refused() {
    let rig = Rig::new(accept_all());
    let reply = rig.ask(
        "delayed",
        json!({"text": "slow", "afterMs": 2000, "withinMs": 50}),
    );
    assert_eq!(
        failed(reply),
        "fixture:echo said it would answer within 0.05 s and didn't"
    );
    let refused = payload(&rig.wait_for("refused"));
    assert!(
        refused["reason"]
            .as_str()
            .unwrap()
            .contains("isn't waiting for fixture:echo's answer"),
        "{refused}"
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_reply_the_check_refuses_leaves_the_request_waiting() {
    let rig = Rig::new(accept_all());
    let reply = rig.ask(
        "delayed",
        json!({"text": "invalid", "afterMs": 10, "withinMs": 300}),
    );
    let refused = payload(&rig.wait_for("refused"));
    assert!(
        refused["reason"]
            .as_str()
            .unwrap()
            .contains("isn't an ok or an err"),
        "{refused}"
    );
    assert_eq!(
        failed(reply),
        "fixture:echo said it would answer within 0.3 s and didn't"
    );
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn a_crash_fails_the_requests_waiting_on_that_reactor() {
    let rig = Rig::new(accept_all());
    let reply = rig.ask(
        "delayed",
        json!({"text": "never", "afterMs": 30000, "withinMs": 60000}),
    );
    std::thread::sleep(Duration::from_millis(100));
    rig.start_block("trap");
    let reason = failed(reply);
    assert!(reason.starts_with("fixture:echo crashed: "), "{reason}");
}

#[test]
#[ignore = "loads the echo fixture extension and the terminal fold, which the real tier builds"]
fn requests_left_unanswered_when_the_daemon_stopped_are_failed_when_their_reactor_starts() {
    let mut asked = None;
    let rig = Rig::after(accept_all(), |log| {
        asked = Some(
            log.append(NewEvent {
                stream: STREAM,
                source: WINDOW,
                caused_by: None,
                type_name: "fixture:echo/shout",
                version: "0.1.0",
                payload: &json!({"text": "before"}),
            })
            .wait()
            .unwrap(),
        );
    });
    let rows = rig.rows();
    let [_, reply] = rows.as_slice() else {
        panic!("expected the request and a reply: {rows:?}");
    };
    assert_eq!(reply.type_name, "fixture:echo/shout#reply");
    assert_eq!(reply.caused_by, asked.map(|asked| asked.id));
    assert_eq!(reply.source, "mozaicd");
    assert_eq!(
        payload(reply),
        json!({"_tag": "failed", "value": "mozaicd stopped before fixture:echo answered"})
    );
}
