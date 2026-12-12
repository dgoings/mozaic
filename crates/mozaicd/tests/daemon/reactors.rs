use crate::common;

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use common::{
    Client, Daemon, answer_where, built, copy_dir, open, open_in, rebuild_reactor, repo, run, watch,
};
use mozaic_window::{
    ActivityItem, ActivityKind, ActivityShows, ReadContent, Request, ToDaemon, ToWindow,
    WatchActivity,
};
use serde_json::{Value, json};

const ECHO: &str = "fixtures/extensions/echo";

fn start() -> (Daemon, PathBuf) {
    start_with_settings("")
}

fn start_with_settings(settings: &str) -> (Daemon, PathBuf) {
    start_with_echo(settings, |echo| {
        std::os::unix::fs::symlink(built(ECHO), echo).unwrap();
    })
}

fn start_with_copied_echo() -> (Daemon, PathBuf, PathBuf) {
    let mut copied = PathBuf::new();
    let (daemon, home) = start_with_echo("", |echo| {
        copy_dir(&built(ECHO), echo);
        copied = echo.to_owned();
    });
    (daemon, home, copied)
}

fn start_with_echo(settings: &str, place: impl FnOnce(&Path)) -> (Daemon, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let home = mozaic_testing::throwaway_home(dir.path(), "reactors");
    let builtins = dir.path().join("builtins");
    std::fs::create_dir_all(&builtins).unwrap();
    std::os::unix::fs::symlink(built("extensions/terminal"), builtins.join("terminal")).unwrap();
    place(&builtins.join("echo"));
    let daemon = Daemon::start_with(dir, |paths| {
        paths.home.clone_from(&home);
        paths.builtins = builtins;
        paths.login_shell = PathBuf::from("/bin/zsh");
        std::fs::create_dir_all(&paths.config).unwrap();
        std::fs::write(paths.settings(), settings).unwrap();
    });
    (daemon, home)
}

fn sleeping(seconds: u32) -> bool {
    Command::new("pgrep")
        .args(["-f", &format!("^/bin/sleep {seconds}$")])
        .output()
        .unwrap()
        .status
        .success()
}

async fn request(client: &mut Client, id: u32, type_name: &str, payload: Value) -> Value {
    client
        .send(&ToDaemon::Request(Request {
            id,
            strm: "fixture:echo".into(),
            typ: type_name.into(),
            payload: payload.to_string(),
        }))
        .await;
    client
        .until(|message| match message {
            ToWindow::Replied(replied) if replied.id == id => {
                Some(serde_json::from_str(&replied.reply).unwrap())
            }
            _ => None,
        })
        .await
}

fn wait_until(what: &str, done: impl Fn() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "no {what} within 10 s"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[tokio::test]
#[ignore = "drives a real zsh with your config through the daemon, so it runs in the real tier"]
async fn a_launcher_starts_the_shell_its_way_in_the_folders_it_chooses() {
    let (daemon, home) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let chosen = home.join("echo-launched");
    std::fs::create_dir_all(&chosen).unwrap();
    let launched = open_in(&mut client, None, chosen.to_str()).await;
    let elsewhere = open_in(&mut client, None, home.to_str()).await;
    for (id, stream) in [(2, &launched), (3, &elsewhere)] {
        watch(
            &mut client,
            id,
            stream,
            "mozaic:terminal/current-session",
            json!({}),
        )
        .await;
    }
    answer_where(&mut client, 2, |session| session["shell"] == "echo:zsh").await;
    answer_where(&mut client, 3, |session| session["shell"] == "/bin/zsh").await;
    let said = chosen.join("said");
    run(
        &mut client,
        &launched,
        &format!("print -r -- $MOZAIC_ECHO_LAUNCHED > {}", said.display()),
    )
    .await;
    let deadline = Instant::now() + Duration::from_secs(60);
    while std::fs::read_to_string(&said).unwrap_or_default().trim() != "yes" {
        assert!(
            Instant::now() < deadline,
            "the launcher's variable never reached the shell"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_reactor_runs_a_process_with_the_login_shells_environment_and_a_window_sees_what_it_logged()
 {
    let before = mozaic_testing::real_history();
    let (daemon, home) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    watch(
        &mut client,
        2,
        &stream,
        "fixture:echo/echoes",
        json!({"count": 5}),
    )
    .await;
    run(&mut client, &stream, "printenv HOME").await;
    answer_where(&mut client, 2, |echoes| {
        echoes == &json!([home.to_str().unwrap()])
    })
    .await;
    run(&mut client, &stream, "slow after its block finished").await;
    answer_where(&mut client, 2, |echoes| {
        echoes == &json!([home.to_str().unwrap(), "after its block finished"])
    })
    .await;
    drop(daemon);
    assert_eq!(before, mozaic_testing::real_history());
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_reactor_that_crashes_is_restarted_and_every_window_hears_why() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    run(&mut client, &stream, "trap").await;
    let notice = client
        .until(|message| match message {
            ToWindow::Notice(notice) if notice.pkg == "fixture:echo" => Some(notice.clone()),
            _ => None,
        })
        .await;
    assert!(!notice.failed);
    assert!(
        notice.reason.starts_with("crashed and restarted: "),
        "{}",
        notice.reason
    );
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_reactor_runs_on_the_call_fuel_your_settings_give_it_and_its_crash_is_logged() {
    let (daemon, _) = start_with_settings("[folds.\"fixture:echo\"]\ncall-fuel = 5_000_000\n");
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    run(&mut client, &stream, "spin").await;
    let notice = client
        .until(|message| match message {
            ToWindow::Notice(notice) if notice.pkg == "fixture:echo" => Some(notice.clone()),
            _ => None,
        })
        .await;
    let reason =
        "crashed and restarted: ran out of fuel: its budget of 5000000 comes from your settings";
    assert_eq!(notice.reason, reason);
    let log = mozaic_host::stderr_log(&daemon.paths.logs(), "fixture:echo");
    let logged = std::fs::read_to_string(&log).unwrap();
    assert!(logged.contains(&format!("mozaicd: {reason}")), "{logged}");
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_rebuilt_extension_reloads_in_place_and_windows_hear_it_restarted() {
    let (daemon, _, echo) = start_with_copied_echo();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    let seconds = 60_000 + std::process::id() % 10_000;
    run(&mut client, &stream, &format!("hold {seconds}")).await;
    wait_until("held process", || sleeping(seconds));
    rebuild_reactor(&echo);
    client
        .until(|message| match message {
            ToWindow::Restarted { value } if value == "fixture:echo" => Some(()),
            _ => None,
        })
        .await;
    wait_until("the old instance's process stopped", || !sleeping(seconds));
    run(&mut client, &stream, &format!("hold {}", seconds + 1)).await;
    wait_until("the fresh instance's process", || sleeping(seconds + 1));
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_reactor_whose_code_did_not_change_keeps_running_through_a_reload() {
    let (daemon, _, echo) = start_with_copied_echo();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    let seconds = 60_000 + std::process::id() % 10_000;
    run(&mut client, &stream, &format!("hold {seconds}")).await;
    wait_until("held process", || sleeping(seconds));
    std::fs::write(
        echo.join("mozaic.toml"),
        "[budgets]\ncall-fuel = 2_000_000_000\n",
    )
    .unwrap();
    let heard = client
        .until(|message| match message {
            ToWindow::Restarted { value } if value == "fixture:echo" => Some("restarted"),
            ToWindow::ExtensionsChanged => Some("changed"),
            _ => None,
        })
        .await;
    assert_eq!(heard, "changed");
    assert!(sleeping(seconds));
    run(&mut client, &stream, &format!("hold {}", seconds + 1)).await;
    wait_until("the same instance's process", || sleeping(seconds + 1));
    assert!(sleeping(seconds));
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_broken_build_says_why_and_keeps_the_running_extension() {
    let (daemon, _, echo) = start_with_copied_echo();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    std::fs::write(echo.join("folds.wasm"), b"not a component").unwrap();
    let error = client
        .until(|message| match message {
            ToWindow::Error(problem) if problem.id.is_none() => Some(problem.reason.clone()),
            _ => None,
        })
        .await;
    assert!(
        error.starts_with("reloading extensions: ")
            && error.ends_with("the ones already running stay"),
        "{error}"
    );
    let seconds = 50_000 + std::process::id() % 10_000;
    run(&mut client, &stream, &format!("hold {seconds}")).await;
    wait_until("held process", || sleeping(seconds));
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn processes_a_reactor_started_stop_with_the_daemon() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    let seconds = 70_000 + std::process::id() % 10_000;
    run(&mut client, &stream, &format!("hold {seconds}")).await;
    wait_until("held process", || sleeping(seconds));
    drop(client);
    drop(daemon);
    wait_until("stopped process", || !sleeping(seconds));
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_reactor_logs_a_fact_of_another_package_its_wit_lists() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    watch(
        &mut client,
        2,
        &stream,
        "fixture:echo/echoes",
        json!({"count": 5}),
    )
    .await;
    run(&mut client, &stream, "log-cwd /tmp").await;
    answer_where(&mut client, 2, |echoes| echoes == &json!(["logged /tmp"])).await;
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn what_a_reactor_puts_in_the_content_store_a_window_can_read() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let kept = request(
        &mut client,
        1,
        "fixture:echo/keep",
        json!({"text": "kept words"}),
    )
    .await;
    let (hash, bytes) = kept["value"].as_str().unwrap().split_once(' ').unwrap();
    assert_eq!(bytes, "10");
    client
        .send(&ToDaemon::ReadContent(ReadContent {
            id: 2,
            hash: hash.into(),
        }))
        .await;
    let text = client
        .until(|message| match message {
            ToWindow::Content(content) if content.id == 2 => Some(content.text.clone()),
            _ => None,
        })
        .await;
    assert_eq!(text.as_deref(), Some("kept words"));
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_reactor_learns_its_folders_the_daemon_socket_and_the_cli_folder() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let id = "fixture:echo";
    for (index, (name, dir)) in [
        ("MOZAIC_EXTENSION_DATA", daemon.paths.extension_data(id)),
        ("MOZAIC_EXTENSION_CACHE", daemon.paths.extension_cache(id)),
        ("MOZAIC_EXTENSION", built("fixtures/extensions/echo")),
        ("MOZAIC_SOCKET", daemon.paths.socket()),
        ("MOZAIC_BIN", repo().join("target/debug")),
    ]
    .into_iter()
    .enumerate()
    {
        let answer = request(
            &mut client,
            u32::try_from(index).unwrap(),
            "fixture:echo/variable",
            json!({ "name": name }),
        )
        .await;
        let found = PathBuf::from(answer["value"].as_str().unwrap());
        assert_eq!(found.canonicalize().unwrap(), dir.canonicalize().unwrap());
    }
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_window_watching_a_stream_hears_its_live_updates() {
    let (daemon, _) = start();
    let mut watching = Client::connect(&daemon.paths.socket()).await.unwrap();
    let mut elsewhere = Client::connect(&daemon.paths.socket()).await.unwrap();
    watch(
        &mut watching,
        2,
        "fixture:echo",
        "fixture:echo/echoes",
        json!({"count": 5}),
    )
    .await;
    answer_where(&mut watching, 2, |_| true).await;
    watch(
        &mut elsewhere,
        2,
        "fixture:other",
        "fixture:echo/echoes",
        json!({"count": 5}),
    )
    .await;
    answer_where(&mut elsewhere, 2, |_| true).await;
    watching
        .send(&ToDaemon::Request(Request {
            id: 3,
            strm: "fixture:echo".into(),
            typ: "fixture:echo/murmur".into(),
            payload: json!({"text": "psst"}).to_string(),
        }))
        .await;
    let mut heard = Vec::new();
    let reply = watching
        .until(|message| match message {
            ToWindow::Live(live) => {
                heard.push(live.clone());
                None
            }
            ToWindow::Replied(replied) if replied.id == 3 => Some(replied.reply.clone()),
            _ => None,
        })
        .await;
    assert_eq!(reply, r#"{"_tag":"ok","value":null}"#);
    let heard: Vec<_> = heard
        .iter()
        .map(|live| (live.strm.as_str(), live.typ.as_str(), live.payload.as_str()))
        .collect();
    assert_eq!(
        heard,
        [(
            "fixture:echo",
            "fixture:echo/murmured",
            r#"{"text":"psst"}"#
        )]
    );
    elsewhere
        .send(&ToDaemon::Request(Request {
            id: 4,
            strm: "fixture:other".into(),
            typ: "fixture:echo/shout".into(),
            payload: json!({"text": "after"}).to_string(),
        }))
        .await;
    let first = elsewhere
        .until(|message| match message {
            ToWindow::Live(_) | ToWindow::Replied(_) => Some(message.clone()),
            _ => None,
        })
        .await;
    assert!(matches!(first, ToWindow::Replied(_)), "{first:?}");
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_window_asks_a_reactor_and_hears_its_reply() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    assert_eq!(
        request(&mut client, 1, "fixture:echo/shout", json!({"text": "hi"})).await,
        json!({"_tag": "ok", "value": "HI"})
    );
    assert_eq!(
        request(
            &mut client,
            2,
            "fixture:echo/delayed",
            json!({"text": "done", "afterMs": 50, "withinMs": 5000})
        )
        .await,
        json!({"_tag": "ok", "value": "done"})
    );
    assert_eq!(
        request(
            &mut client,
            3,
            "fixture:echo/delayed",
            json!({"text": "invalid", "afterMs": 0, "withinMs": 300})
        )
        .await,
        json!({"_tag": "failed", "value": "fixture:echo said it would answer within 0.3 s and didn't"})
    );
    let invalid = request(&mut client, 4, "fixture:echo/shout", json!({"words": "hi"})).await;
    assert_eq!(invalid["_tag"], "failed");
    assert!(
        invalid["value"]
            .as_str()
            .unwrap()
            .starts_with("`fixture:echo/shout`'s request isn't valid: "),
        "{invalid}"
    );
    assert_eq!(
        request(&mut client, 5, "fixture:none/ask", json!({})).await,
        json!({"_tag": "failed", "value": "nothing answers `fixture:none/ask`: fixture:none has no running reactor"})
    );
}

#[tokio::test]
#[ignore = "loads the built echo extension and starts a real Python server, so it runs in the real tier"]
async fn a_server_an_extension_starts_for_a_terminal_shows_in_its_ports() {
    let (daemon, _home) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    watch(&mut client, 2, &stream, "mozaic:terminal/ports", json!({})).await;
    run(&mut client, &stream, "listen-for-me").await;
    let ports = answer_where(&mut client, 2, |ports| {
        ports.as_array().is_some_and(|ports| !ports.is_empty())
    })
    .await;
    assert!(
        ports[0]["port"].as_u64().is_some_and(|port| port > 0),
        "{ports}"
    );
}

#[tokio::test]
#[ignore = "loads the built attention extension, which the real tier builds"]
async fn a_signal_that_needs_you_is_announced_to_windows_once_and_one_that_finished_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let builtins = dir.path().join("builtins");
    std::fs::create_dir_all(&builtins).unwrap();
    std::os::unix::fs::symlink(built("extensions/attention"), builtins.join("attention")).unwrap();
    let daemon = Daemon::start_with(dir, |paths| paths.builtins = builtins);
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let raised = [
        ("build", "bad", "make failed"),
        ("build", "bad", "make failed again"),
        ("tests", "ok", "tests passed"),
        ("ask", "warn", "Claude needs your approval"),
    ];
    let mut announced = Vec::new();
    for (id, (key, severity, title)) in (1..).zip(raised) {
        client
            .send(&ToDaemon::Request(Request {
                id,
                strm: "mozaic:attention".into(),
                typ: "mozaic:attention/raise".into(),
                payload: json!({
                    "key": key,
                    "severity": severity,
                    "title": title,
                    "panel": null,
                    "workspace": null,
                    "actions": [],
                })
                .to_string(),
            }))
            .await;
        client
            .until(|message| match message {
                ToWindow::Notify(notification) => {
                    announced.push(notification.body.clone());
                    None
                }
                ToWindow::Replied(replied) if replied.id == id => Some(()),
                _ => None,
            })
            .await;
    }
    let approval = "Claude needs your approval";
    if !announced.iter().any(|body| body == approval) {
        client
            .until(|message| match message {
                ToWindow::Notify(notification) => {
                    announced.push(notification.body.clone());
                    (notification.body == approval).then_some(())
                }
                _ => None,
            })
            .await;
    }
    assert_eq!(announced, ["make failed", approval]);
}

async fn activity(client: &mut Client, id: u32) -> Vec<ActivityItem> {
    client
        .until(|message| match message {
            ToWindow::Activity(activity) if activity.id == id => Some(activity.items.clone()),
            _ => None,
        })
        .await
}

async fn records_until(
    client: &mut Client,
    id: u32,
    done: impl Fn(&[(ActivityKind, String)]) -> bool,
) -> Vec<(ActivityKind, String)> {
    let driven = ["fixture:echo/shout", "/cwd-changed", "/echoed"];
    let mut seen = Vec::new();
    while !done(&seen) {
        seen.extend(activity(client, id).await.into_iter().filter_map(|item| {
            match item {
                ActivityItem::Record(record)
                    if driven
                        .iter()
                        .any(|type_name| record.typ.contains(type_name)) =>
                {
                    Some((record.kind, record.typ))
                }
                ActivityItem::Record(_) | ActivityItem::Line { .. } => None,
            }
        }));
    }
    seen
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_window_follows_an_extensions_records_each_by_its_kind_until_it_stops() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let stream = open(&mut client, None).await;
    request(&mut client, 2, "fixture:echo/shout", json!({"text": "hi"})).await;
    let follow = ToDaemon::WatchActivity(WatchActivity {
        id: 3,
        pkg: "fixture:echo".into(),
        shows: ActivityShows::Records,
        count: 10,
    });
    client.send(&follow).await;
    let shout = "fixture:echo/shout".to_owned();
    let answered = "fixture:echo/shout#reply".to_owned();
    let first = records_until(&mut client, 3, |seen| seen.len() >= 2).await;
    assert_eq!(
        first,
        [
            (ActivityKind::Request, shout.clone()),
            (ActivityKind::Reply, answered.clone())
        ]
    );
    request(&mut client, 4, "fixture:echo/shout", json!({"text": ""})).await;
    request(
        &mut client,
        5,
        "fixture:echo/shout",
        json!({"text": "fail"}),
    )
    .await;
    run(&mut client, &stream, "log-cwd /tmp").await;
    let more = records_until(&mut client, 3, |seen| seen.len() >= 6).await;
    assert_eq!(
        more,
        [
            (ActivityKind::Request, shout.clone()),
            (ActivityKind::Refused, answered.clone()),
            (ActivityKind::Request, shout),
            (ActivityKind::Failed, answered),
            (ActivityKind::Fact, "mozaic:terminal/cwd-changed".to_owned()),
            (ActivityKind::Fact, "fixture:echo/echoed".to_owned()),
        ]
    );
    client.send(&ToDaemon::Unwatch { value: 3 }).await;
    request(
        &mut client,
        6,
        "fixture:echo/shout",
        json!({"text": "again"}),
    )
    .await;
    let after = tokio::time::timeout(Duration::from_secs(2), activity(&mut client, 3)).await;
    assert!(after.is_err(), "still following after unwatch: {after:?}");
}

#[tokio::test]
#[ignore = "drives a real zsh with your config and the echo fixture extension, so it runs in the real tier"]
async fn a_window_follows_what_an_extensions_reactor_prints() {
    let (daemon, _) = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client
        .send(&ToDaemon::WatchActivity(WatchActivity {
            id: 2,
            pkg: "fixture:echo".into(),
            shows: ActivityShows::Log,
            count: 50,
        }))
        .await;
    request(
        &mut client,
        3,
        "fixture:echo/shout",
        json!({"text": "trap"}),
    )
    .await;
    let mut lines = Vec::new();
    while !lines
        .iter()
        .any(|line: &String| line.contains("asked to trap"))
    {
        lines.extend(
            activity(&mut client, 2)
                .await
                .into_iter()
                .filter_map(|item| match item {
                    ActivityItem::Line { value } => Some(value),
                    ActivityItem::Record(_) => None,
                }),
        );
    }
}
