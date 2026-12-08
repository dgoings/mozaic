#[allow(dead_code)]
mod mozaic_workbook_board {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use std::path::Path;

use mozaic_test::{Rig, Spawned};
use mozaic_ui::Block;
use mozaic_wit_json::WitResult;
use mozaic_workbook_board::{
    Board, BoardClosed, BoardDrawn, BoardOpened, BoardWatched, CloseBoard, MoveCard, MoveFailed,
    OpenBoard, PACKAGE, ReadFailed, TaskMoved,
};

const PANEL: &str = "panel:board";
const STATUS_LIST: &str = include_str!("fixtures/status-list.json");
const LIST: &str = include_str!("fixtures/list.json");

fn answer(process: &Spawned, text: &str) {
    for line in text.lines() {
        process.send_line(line);
    }
    process.exit(Some(0));
}

fn runs(process: &Spawned, args: &[&str]) {
    assert_eq!(process.program, "/bin/sh");
    assert_eq!(process.args[2], "workbook");
    assert_eq!(&process.args[3..], args);
}

#[test]
#[ignore = "loads the built workbook-board extension, which the real tier builds"]
fn opening_a_board_on_a_repository_draws_its_statuses_as_columns_and_closing_it_lets_go() {
    let rig = Rig::new(&["extensions/workbook-board"]);
    let repo = rig.dir().join("home/source/example");
    let common = repo.join(".git");
    std::fs::create_dir_all(common.join("refs/workbook")).expect("a repository's refs");
    let repo = repo.display().to_string();
    let common = common.display().to_string();
    let open = OpenBoard {
        folder: Some(repo.clone()),
        here: None,
    };
    assert_eq!(rig.request(PANEL, &open), WitResult::Ok { value: () });

    let git = rig.spawned();
    assert!(git.args.iter().any(|arg| arg == "--git-common-dir"));
    answer(&git, &format!("{repo}\n{common}"));
    let status = rig.spawned();
    runs(&status, &["status", "list", "--json"]);
    assert_eq!(status.cwd, repo);
    answer(&status, STATUS_LIST);
    let list = rig.spawned();
    runs(&list, &["list", "--json"]);
    answer(&list, LIST);

    let drawn = rig.wait_for::<BoardDrawn>(PANEL, |_| true);
    let [opened]: [BoardOpened; 1] = rig.facts(PANEL).try_into().expect("one opened");
    assert_eq!(
        (opened.root, opened.common_dir),
        (repo.clone(), common.clone())
    );
    assert_eq!(drawn.head, "1111111111111111111111111111111111111111");
    let blocks: Vec<Block> =
        serde_json::from_str(&rig.read(&drawn.blocks.hash)).expect("the board decodes");
    let [Block::Board(board)] = blocks.as_slice() else {
        panic!("one board: {blocks:?}");
    };
    let columns: Vec<(&str, usize)> = board
        .columns
        .iter()
        .map(|column| (column.title.as_str(), column.cards.len()))
        .collect();
    assert_eq!(
        columns,
        [
            ("Backlog", 2),
            ("Ready", 0),
            ("In Progress", 1),
            ("Done", 0)
        ]
    );
    assert_eq!(board.columns[3].empty.as_deref(), Some("142 done"));
    let statuses = rig.read(&drawn.statuses.hash);
    assert!(!statuses.contains("SECRET") && !statuses.contains("parser"));
    let body = rig.query(PANEL, &Board {});
    assert!(
        matches!(body.as_slice(), [Block::Text { .. }, Block::Stored(stored)] if stored.content == drawn.blocks.hash)
    );
    assert!(rig.facts::<ReadFailed>(PANEL).is_empty());
    let [watched]: [BoardWatched; 1] = rig.facts(PACKAGE).try_into().expect("watched");
    assert_eq!(watched.panel, PANEL);

    std::fs::write(Path::new(&common).join("refs/workbook/task"), "a").expect("a ref moves");
    let status = rig.spawned();
    runs(&status, &["status", "list", "--json"]);
    answer(&status, &STATUS_LIST.replace("1111", "2222"));
    let list = rig.spawned();
    runs(&list, &["list", "--json"]);
    answer(
        &list,
        &LIST.replace("Draw the board", "Draw the board again"),
    );
    let redrawn = rig.wait_for::<BoardDrawn>(PANEL, |redrawn| redrawn.head != drawn.head);
    assert!(
        rig.read(&redrawn.blocks.hash)
            .contains("Draw the board again")
    );

    assert_eq!(
        rig.request(PANEL, &CloseBoard {}),
        WitResult::Ok { value: () }
    );
    let [closed]: [BoardClosed; 1] = rig.facts(PACKAGE).try_into().expect("closed");
    assert_eq!(closed.panel, PANEL);
}

fn serve_tasks(rig: &Rig, count: usize) {
    let repo = rig.dir().join("home/source/large");
    let common = repo.join(".git");
    std::fs::create_dir_all(common.join("refs/workbook")).expect("a repository's refs");
    let open = OpenBoard {
        folder: Some(repo.display().to_string()),
        here: None,
    };
    assert_eq!(rig.request(PANEL, &open), WitResult::Ok { value: () });
    answer(
        &rig.spawned(),
        &format!("{}\n{}", repo.display(), common.display()),
    );
    answer(&rig.spawned(), STATUS_LIST);
    let tasks: Vec<serde_json::Value> = (0..count)
        .map(|at| {
            serde_json::json!({
                "id": format!("EX-{at:026}"),
                "title": format!("Task {at} {}", "t".repeat(200)),
                "description": "d".repeat(4_000),
                "status": if at % 3 == 0 { "done" } else { "backlog" },
                "priority": "high",
                "labels": ["one", "two"],
                "assignments": [{ "principal": "ada@example.com" }],
                "due": null,
            })
        })
        .collect();
    let list = serde_json::json!({ "format": "workbook.result", "version": 1, "data": tasks });
    answer(&rig.spawned(), &list.to_string());
}

#[test]
#[ignore = "loads the built workbook-board extension, which the real tier builds"]
fn a_long_list_with_long_descriptions_draws_within_the_reactors_budget() {
    let rig = Rig::new(&["extensions/workbook-board"]);
    serve_tasks(&rig, 1_300);
    let drawn = rig.wait_for::<BoardDrawn>(PANEL, |_| true);
    let blocks: Vec<Block> =
        serde_json::from_str(&rig.read(&drawn.blocks.hash)).expect("the board decodes");
    let [Block::Board(board)] = blocks.as_slice() else {
        panic!("one board");
    };
    assert_eq!(board.columns[0].cards.len(), 50);
    assert_eq!(board.columns[0].total, Some(500));
}

#[test]
#[ignore = "loads the built workbook-board extension, which the real tier builds"]
fn a_list_too_large_to_parse_within_the_budget_is_refused_not_parsed() {
    let rig = Rig::new(&["extensions/workbook-board"]);
    serve_tasks(&rig, 2_400);
    let failed = rig.wait_for::<ReadFailed>(PANEL, |_| true);
    assert!(
        failed.reason.contains("more than 6 MB"),
        "{}",
        failed.reason
    );
}

const FIRST: &str = "EX-01M9AY54NKY1AAAAAAAAAAAAAA";
const THIRD: &str = "EX-01M9B1PVK804CCCCCCCCCCCCCC";
const WRITTEN: &str = r#"{"format":"workbook.result","version":1,"command":"update","data":{}}"#;
const REFUSED: &str = r#"{"format":"workbook.error","version":1,"command":"update","error":{"category":"not-found","message":"no such task"}}"#;

fn drawn_board(rig: &Rig) -> (String, BoardDrawn) {
    let repo = rig.dir().join("home/source/example");
    let common = repo.join(".git");
    std::fs::create_dir_all(common.join("refs/workbook")).expect("a repository's refs");
    let open = OpenBoard {
        folder: Some(repo.display().to_string()),
        here: None,
    };
    assert_eq!(rig.request(PANEL, &open), WitResult::Ok { value: () });
    answer(
        &rig.spawned(),
        &format!("{}\n{}", repo.display(), common.display()),
    );
    answer(&rig.spawned(), STATUS_LIST);
    answer(&rig.spawned(), LIST);
    let drawn = rig.wait_for::<BoardDrawn>(PANEL, |_| true);
    (common.display().to_string(), drawn)
}

fn list_with_first_in(status: &str) -> String {
    let mut list: serde_json::Value = serde_json::from_str(LIST).expect("the fixture is JSON");
    list["data"][0]["status"] = status.into();
    list.to_string()
}

fn reads_again(rig: &Rig, list: &str) {
    let status = rig.spawned();
    runs(&status, &["status", "list", "--json"]);
    answer(&status, &STATUS_LIST.replace("1111", "2222"));
    let listed = rig.spawned();
    runs(&listed, &["list", "--json"]);
    answer(&listed, list);
}

#[test]
#[ignore = "loads the built workbook-board extension, which the real tier builds"]
fn dragging_a_card_runs_update_then_move_and_one_task_moved_is_recorded_without_text() {
    let rig = Rig::new(&["extensions/workbook-board"]);
    let (_, first) = drawn_board(&rig);
    let drag = MoveCard {
        card: FIRST.to_owned(),
        column: "in-progress".to_owned(),
        before: Some(THIRD.to_owned()),
    };
    let (reply, ()) = rig.request_during(PANEL, &drag, || {
        let update = rig.spawned();
        runs(
            &update,
            &["update", FIRST, "--status", "in-progress", "--json"],
        );
        assert_eq!(
            update.cwd,
            rig.dir().join("home/source/example").display().to_string()
        );
        answer(&update, WRITTEN);
        let order = rig.spawned();
        runs(&order, &["move", FIRST, "--before", THIRD, "--json"]);
        answer(&order, WRITTEN);
        reads_again(&rig, &list_with_first_in("in-progress"));
    });
    assert_eq!(reply, WitResult::Ok { value: () });
    let moved = rig.wait_for::<TaskMoved>(PACKAGE, |_| true);
    assert_eq!(moved.id, FIRST);
    assert_eq!(moved.from.as_deref(), Some("backlog"));
    assert_eq!(moved.to.as_deref(), Some("in-progress"));
    let redrawn = rig.wait_for::<BoardDrawn>(PANEL, |redrawn| redrawn.head != first.head);
    assert_ne!(redrawn.statuses.hash, first.statuses.hash);
    let all: Vec<TaskMoved> = rig.facts(PACKAGE);
    assert_eq!(all.len(), 1);
    let recorded = serde_json::to_string(&all).expect("facts encode");
    assert!(!recorded.contains("parser") && !recorded.contains("SECRET"));
    assert!(rig.facts::<MoveFailed>(PANEL).is_empty());
}

#[test]
#[ignore = "loads the built workbook-board extension, which the real tier builds"]
fn a_refused_move_is_reported_and_runs_nothing_else_and_a_change_from_the_command_line_is_heard() {
    let rig = Rig::new(&["extensions/workbook-board"]);
    let (common, _) = drawn_board(&rig);
    let drag = MoveCard {
        card: FIRST.to_owned(),
        column: "ready".to_owned(),
        before: None,
    };
    let (reply, ()) = rig.request_during(PANEL, &drag, || {
        let update = rig.spawned();
        runs(&update, &["update", FIRST, "--status", "ready", "--json"]);
        update.send_line(REFUSED);
        update.exit(Some(1));
    });
    let WitResult::Err { value } = reply else {
        panic!("a refused move is an error: {reply:?}");
    };
    assert!(
        value.contains("not-found") && value.contains("no such task"),
        "{value}"
    );
    let failed = rig.wait_for::<MoveFailed>(PANEL, |_| true);
    assert_eq!(
        (failed.card.as_str(), failed.reason.as_str()),
        (FIRST, value.as_str())
    );
    assert!(rig.facts::<TaskMoved>(PACKAGE).is_empty());

    std::fs::write(Path::new(&common).join("refs/workbook/task"), "a").expect("a ref moves");
    reads_again(&rig, &list_with_first_in("ready"));
    let moved = rig.wait_for::<TaskMoved>(PACKAGE, |_| true);
    assert_eq!(
        (
            moved.id.as_str(),
            moved.from.as_deref(),
            moved.to.as_deref()
        ),
        (FIRST, Some("backlog"), Some("ready"))
    );
    assert_eq!(rig.facts::<TaskMoved>(PACKAGE).len(), 1);
}
