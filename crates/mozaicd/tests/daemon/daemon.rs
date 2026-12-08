use crate::common;

use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use common::{Client, Daemon, answer_where, built, spawn};
use mozaic_window::{Attach, ListContributions, Problem, ToDaemon, ToWindow, Watch};
use serde_json::json;

fn watch(id: u32, stream: &str, query: &str, args: serde_json::Value) -> ToDaemon {
    ToDaemon::Watch(Watch {
        id,
        strm: stream.into(),
        query: format!("mozaic:terminal/{query}"),
        args: args.to_string(),
    })
}

#[tokio::test]
#[ignore = "loads every built extension, which the real tier builds"]
async fn every_built_extension_loads_and_the_catalog_lists_it() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    common::watch(
        &mut client,
        1,
        "mozaic:catalog",
        "mozaic:catalog/installed",
        json!({}),
    )
    .await;
    let installed = answer_where(&mut client, 1, |answer| {
        answer.as_array().is_some_and(|listed| !listed.is_empty())
    })
    .await;
    let built = std::fs::read_dir(built("extensions"))
        .unwrap()
        .filter(|entry| entry.as_ref().unwrap().path().join("mozaic.toml").is_file())
        .count();
    assert_eq!(installed.as_array().unwrap().len(), built);
}

#[tokio::test]
#[ignore = "loads every built extension, which the real tier builds"]
async fn a_window_gets_every_extensions_tables_of_a_kind() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client
        .send(&ToDaemon::ListContributions(ListContributions {
            id: 1,
            kind: "theme".into(),
        }))
        .await;
    let listed = client
        .until(|message| match message {
            ToWindow::Contributions(listed) if listed.id == 1 => Some(listed.clone()),
            _ => None,
        })
        .await;
    let themes: Vec<(String, String)> = listed
        .offered
        .iter()
        .map(|offered| {
            let table: serde_json::Value = serde_json::from_str(&offered.table).unwrap();
            (
                offered.pkg.clone(),
                table["id"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        themes,
        [
            ("mozaic:canvas", "frappe"),
            ("mozaic:canvas", "latte"),
            ("mozaic:canvas", "macchiato"),
            ("mozaic:canvas", "mocha"),
            ("mozaic:deckard-theme", "deckard"),
        ]
        .map(|(pkg, id)| (pkg.to_owned(), id.to_owned()))
    );
}

async fn contributions(
    client: &mut Client,
    id: u32,
    kind: &str,
) -> Vec<(String, serde_json::Value)> {
    client
        .send(&ToDaemon::ListContributions(ListContributions {
            id,
            kind: kind.into(),
        }))
        .await;
    client
        .until(|message| match message {
            ToWindow::Contributions(listed) if listed.id == id => Some(
                listed
                    .offered
                    .iter()
                    .map(|offered| {
                        (
                            offered.pkg.clone(),
                            serde_json::from_str(&offered.table).unwrap(),
                        )
                    })
                    .collect(),
            ),
            _ => None,
        })
        .await
}

#[tokio::test]
#[ignore = "loads every built extension, which the real tier builds"]
async fn extensions_offer_places_and_fill_each_others() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let places: Vec<String> = contributions(&mut client, 1, "place")
        .await
        .into_iter()
        .map(|(pkg, place)| format!("{pkg}/{}", place["id"].as_str().unwrap()))
        .collect();
    assert_eq!(
        places,
        [
            "mozaic:canvas/suggestions",
            "mozaic:file/root",
            "mozaic:terminal/prompt.head",
            "mozaic:terminal/prompt.where",
            "mozaic:terminal/prompt.status",
            "mozaic:workspace/row",
        ]
    );
    let items: Vec<String> = contributions(&mut client, 2, "item")
        .await
        .into_iter()
        .map(|(pkg, item)| {
            format!(
                "{pkg}/{} in {}",
                item["query"].as_str().unwrap(),
                item["place"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        items,
        [
            "mozaic:attention/waiting-in in mozaic:workspace/row",
            "mozaic:containers/chip in mozaic:terminal/prompt.where",
            "mozaic:git/current-branch in mozaic:terminal/prompt.where",
            "mozaic:git/current-branch in mozaic:file/root",
            "mozaic:terminal/folder in mozaic:terminal/prompt.head",
            "mozaic:terminal/port-chips in mozaic:terminal/prompt.where",
            "mozaic:workspace/suggestion in mozaic:canvas/suggestions",
        ]
    );
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn health_reports_a_live_writer() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client.send(&ToDaemon::Health).await;
    let ToWindow::Health(health) = client.receive().await else {
        panic!("expected a health report");
    };
    assert_eq!(health.writer, "ok");
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn a_watch_answers_at_once() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client
        .send(&watch(1, "terminal:new", "current-session", json!({})))
        .await;
    let ToWindow::Answer(answer) = client.receive().await else {
        panic!("expected an answer");
    };
    assert_eq!((answer.id, answer.answer.as_str()), (1, "null"));
    client
        .send(&watch(
            2,
            "terminal:new",
            "last-blocks",
            json!({"count": 50}),
        ))
        .await;
    let ToWindow::Answer(answer) = client.receive().await else {
        panic!("expected an answer");
    };
    assert_eq!((answer.id, answer.answer.as_str()), (2, "[]"));
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn a_watch_of_an_unknown_query_is_unanswered() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client
        .send(&watch(3, "terminal:new", "no-such-query", json!({})))
        .await;
    let ToWindow::Unanswered(unanswered) = client.receive().await else {
        panic!("expected an unanswered watch");
    };
    assert_eq!(unanswered.id, 3);
    assert!(!unanswered.stopped);
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn an_unreadable_message_gets_an_error() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client.send_text("{\"_tag\": \"surprise\"}".into()).await;
    assert!(matches!(
        client.receive().await,
        ToWindow::Error(Problem { id: None, .. })
    ));
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn a_failed_request_is_answered_with_its_id() {
    let daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client
        .send(&ToDaemon::Attach(Attach {
            id: 17,
            strm: "terminal:none".into(),
        }))
        .await;
    let ToWindow::Error(problem) = client.receive().await else {
        panic!("expected an error");
    };
    assert_eq!(problem.id, Some(17));
    assert_eq!(problem.reason, "no terminal is open on `terminal:none`");
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn only_the_owner_can_open_the_socket_and_its_folder() {
    let daemon = Daemon::start();
    let mode = |path: &Path| std::fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&daemon.paths.socket()), 0o600);
    assert_eq!(mode(&daemon.paths.data), 0o700);
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn a_second_daemon_refuses_to_start_while_one_serves() {
    let daemon = Daemon::start();
    let error = spawn(daemon.paths.clone()).join().unwrap().unwrap_err();
    assert!(error.to_string().contains("already running"), "{error}");
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn stop_ends_the_daemon_and_removes_its_socket() {
    let mut daemon = Daemon::start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client.send(&ToDaemon::Stop).await;
    daemon.join().unwrap();
    assert!(!daemon.paths.socket().exists());
}

#[tokio::test]
#[ignore = "loads target/extensions/terminal/folds.wasm, which the real tier builds"]
async fn a_socket_left_by_a_crashed_daemon_is_replaced() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path()).unwrap();
    drop(std::os::unix::net::UnixListener::bind(dir.path().join("mozaicd.sock")).unwrap());
    let mut daemon = Daemon::start_with(dir, |_| {});
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    client.send(&ToDaemon::Stop).await;
    daemon.join().unwrap();
}
