use mozaic_ui::{Banner, Block, EmptyState, Stored, Tone};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::mozaic_workbook_board::{
    BoardClosed, BoardDrawn, BoardFolderReply, BoardKeyReply, BoardNameReply, BoardOpened,
    BoardReply, BoardShowingReply, BoardUnavailable, BoardWatched, Fold, MoveFailed, ReadFailed,
    Showing, Unavailable, Upcasters, WatchedReply,
};

const TITLE: &str = "Workbook board";
const MOST_WATCHED: usize = 200;

#[derive(Default, Serialize, Deserialize)]
pub struct Boards {
    opened: Option<BoardOpened>,
    drawn: Option<BoardDrawn>,
    failed: Option<String>,
    #[serde(default)]
    move_failed: Option<String>,
    unavailable: Option<BoardUnavailable>,
    #[serde(default)]
    watched: Vec<BoardWatched>,
}

fn last_name(path: &str) -> &str {
    path.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}

fn empty(icon: &str, title: String, detail: String) -> Block {
    Block::Empty(EmptyState {
        icon: Some(icon.to_owned()),
        title,
        detail: Some(detail),
        action: None,
    })
}

fn unavailable(board: &BoardUnavailable) -> Block {
    let folder = &board.folder;
    match board.why {
        Unavailable::OutsideGit => empty(
            "folder",
            "Not a Git repository".to_owned(),
            format!("{} isn't inside a Git repository, and Workbook keeps its tasks in one. Open a board on a folder in a repository.", last_name(folder)),
        ),
        Unavailable::Uninitialized => empty(
            "list",
            format!("No Workbook in {}", last_name(folder)),
            "This repository doesn't track tasks with Workbook yet. Run workbook setup in a terminal there, then open the board again.".to_owned(),
        ),
        Unavailable::MissingCommand => empty(
            "list",
            "Workbook isn't installed".to_owned(),
            "The board reads tasks with the workbook command line, which isn't on your PATH. Install it, or set Command in this board's settings to where it is, then open the board again.".to_owned(),
        ),
    }
}

fn move_failed(reason: &str) -> Block {
    Block::Banner(Banner {
        tone: Tone::Warn,
        title: "Couldn't move the card".to_owned(),
        detail: Some(
            "The board shows the tasks as they were last read. It reads again when a task changes."
                .to_owned(),
        ),
        output: Some(reason.to_owned()),
        primary: None,
        actions: Vec::new(),
    })
}

fn failed(reason: &str) -> Block {
    Block::Banner(Banner {
        tone: Tone::Warn,
        title: "Couldn't read the tasks again".to_owned(),
        detail: Some(
            "This is the board as it was last read. It reads again when a task changes.".to_owned(),
        ),
        output: Some(reason.to_owned()),
        primary: None,
        actions: Vec::new(),
    })
}

impl Fold for Boards {
    fn board_opened(&mut self, event: Event<BoardOpened>) -> Result<(), String> {
        self.opened = Some(event.payload);
        self.unavailable = None;
        Ok(())
    }

    fn board_watched(&mut self, event: Event<BoardWatched>) -> Result<(), String> {
        let watched = event.payload;
        self.watched.retain(|each| each.panel != watched.panel);
        self.watched.push(watched);
        if self.watched.len() > MOST_WATCHED {
            self.watched.remove(0);
        }
        Ok(())
    }

    fn board_closed(&mut self, event: Event<BoardClosed>) -> Result<(), String> {
        self.watched
            .retain(|each| each.panel != event.payload.panel);
        Ok(())
    }

    fn board_drawn(&mut self, event: Event<BoardDrawn>) -> Result<(), String> {
        self.drawn = Some(event.payload);
        self.failed = None;
        self.move_failed = None;
        self.unavailable = None;
        Ok(())
    }

    fn move_failed(&mut self, event: Event<MoveFailed>) -> Result<(), String> {
        self.move_failed = Some(event.payload.reason);
        self.unavailable = None;
        Ok(())
    }

    fn read_failed(&mut self, event: Event<ReadFailed>) -> Result<(), String> {
        self.failed = Some(event.payload.reason);
        self.unavailable = None;
        Ok(())
    }

    fn board_unavailable(&mut self, event: Event<BoardUnavailable>) -> Result<(), String> {
        self.unavailable = Some(event.payload);
        self.failed = None;
        self.move_failed = None;
        Ok(())
    }

    fn board(&self) -> BoardReply {
        if let Some(board) = &self.unavailable {
            return vec![unavailable(board)];
        }
        let Some(opened) = &self.opened else {
            return vec![Block::Text {
                value: "Finding the repository…".to_owned(),
            }];
        };
        let mut blocks = vec![Block::Text {
            value: format!("Workbook tasks in {}", opened.root),
        }];
        if let Some(reason) = &self.failed {
            blocks.push(failed(reason));
        }
        if let Some(reason) = &self.move_failed {
            blocks.push(move_failed(reason));
        }
        blocks.push(match &self.drawn {
            Some(drawn) => Block::Stored(Stored {
                content: drawn.blocks.hash.clone(),
            }),
            None if self.failed.is_none() && self.move_failed.is_none() => Block::Text {
                value: "Reading the tasks…".to_owned(),
            },
            None => return blocks,
        });
        blocks
    }

    fn board_name(&self) -> BoardNameReply {
        let root = self
            .opened
            .as_ref()
            .map(|opened| opened.root.as_str())
            .or_else(|| self.unavailable.as_ref().map(|board| board.folder.as_str()));
        root.map_or_else(
            || TITLE.to_owned(),
            |root| format!("{} board", last_name(root)),
        )
    }

    fn board_key(&self) -> BoardKeyReply {
        self.opened.as_ref().map(|opened| opened.root.clone())
    }

    fn board_folder(&self) -> BoardFolderReply {
        self.opened
            .as_ref()
            .map(|opened| opened.root.clone())
            .or_else(|| self.unavailable.as_ref().map(|board| board.folder.clone()))
    }

    fn board_showing(&self) -> BoardShowingReply {
        Showing {
            head: self.drawn.as_ref().map(|drawn| drawn.head.clone()),
            blocks: self.drawn.as_ref().map(|drawn| drawn.blocks.clone()),
            statuses: self.drawn.as_ref().map(|drawn| drawn.statuses.clone()),
            failed: self.failed.clone().or_else(|| self.move_failed.clone()),
            unavailable: self.unavailable.as_ref().map(|board| board.why),
        }
    }

    fn watched(&self) -> WatchedReply {
        self.watched.clone()
    }
}

impl Upcasters for Boards {}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    const ROOT: &str = "/work/example";

    fn folded() -> Folded<Boards> {
        mozaic_fold::folded!(Boards, crate::mozaic_workbook_board).on("panel:board")
    }

    fn opened(folded: &mut Folded<Boards>) {
        folded.fold(
            "board-opened",
            json!({ "root": ROOT, "commonDir": "/work/example/.git" }),
        );
    }

    fn drawn(hash: &str) -> Value {
        json!({
            "root": ROOT,
            "head": "h1",
            "blocks": { "hash": hash, "bytes": "120" },
            "statuses": { "hash": "s1", "bytes": "40" },
        })
    }

    #[test]
    fn an_opened_board_is_named_and_keyed_by_its_repository_and_draws_its_stored_blocks() {
        let mut folded = folded();
        assert_eq!(folded.ask("board-name", json!({})), TITLE);
        assert_eq!(folded.ask("board-key", json!({})), Value::Null);
        opened(&mut folded);
        assert_eq!(folded.ask("board-name", json!({})), "example board");
        assert_eq!(folded.ask("board-key", json!({})), ROOT);
        assert_eq!(folded.ask("board-folder", json!({})), ROOT);
        assert_eq!(
            folded.ask("board", json!({}))[1]["value"],
            "Reading the tasks…"
        );
        folded.fold("board-drawn", drawn("b1"));
        let board = folded.ask("board", json!({}));
        assert_eq!(board[0]["value"], "Workbook tasks in /work/example");
        assert_eq!(board[1], json!({ "_tag": "stored", "content": "b1" }));
        assert_eq!(board.as_array().map(Vec::len), Some(2));
        let showing = folded.ask("board-showing", json!({}));
        assert_eq!(showing["head"], "h1");
        assert_eq!(showing["blocks"]["hash"], "b1");
    }

    #[test]
    fn a_failed_read_draws_a_banner_over_the_last_good_board_until_it_draws_again() {
        let mut folded = folded();
        opened(&mut folded);
        folded.fold("board-drawn", drawn("b1"));
        folded.fold(
            "read-failed",
            json!({ "root": ROOT, "reason": "workbook list exited with 2" }),
        );
        let board = folded.ask("board", json!({}));
        assert_eq!(board[1]["_tag"], "banner");
        assert_eq!(board[1]["output"], "workbook list exited with 2");
        assert_eq!(board[2], json!({ "_tag": "stored", "content": "b1" }));
        assert_eq!(
            folded.ask("board-showing", json!({}))["failed"],
            "workbook list exited with 2"
        );
        folded.fold("board-drawn", drawn("b1"));
        let board = folded.ask("board", json!({}));
        assert_eq!(board.as_array().map(Vec::len), Some(2));
        assert_eq!(board[1]["_tag"], "stored");
    }

    #[test]
    fn a_failed_move_draws_a_banner_over_the_board_until_it_draws_again() {
        let mut folded = folded();
        opened(&mut folded);
        folded.fold("board-drawn", drawn("b1"));
        folded.fold(
            "move-failed",
            json!({ "root": ROOT, "card": "EX-1", "reason": "workbook update refused (not-found): no such task" }),
        );
        let board = folded.ask("board", json!({}));
        assert_eq!(board[1]["_tag"], "banner");
        assert_eq!(board[1]["title"], "Couldn't move the card");
        assert_eq!(
            board[1]["output"],
            "workbook update refused (not-found): no such task"
        );
        assert_eq!(board[2], json!({ "_tag": "stored", "content": "b1" }));
        assert_eq!(
            folded.ask("board-showing", json!({}))["failed"],
            "workbook update refused (not-found): no such task"
        );
        folded.fold("board-drawn", drawn("b1"));
        let board = folded.ask("board", json!({}));
        assert_eq!(board.as_array().map(Vec::len), Some(2));
        assert_eq!(board[1]["_tag"], "stored");
        assert_eq!(
            folded.ask("board-showing", json!({}))["failed"],
            Value::Null
        );
    }

    fn shown_for(why: &str, folder: &str, opened_first: bool) -> Value {
        let mut folded = folded();
        if opened_first {
            opened(&mut folded);
        }
        folded.fold("board-unavailable", json!({ "folder": folder, "why": why }));
        let board = folded.ask("board", json!({}));
        assert_eq!(board.as_array().map(Vec::len), Some(1));
        assert_eq!(folded.ask("board-showing", json!({}))["unavailable"], why);
        board[0].clone()
    }

    #[test]
    fn each_reason_a_board_cant_show_tasks_has_its_own_empty_state() {
        let not_git = shown_for("outsideGit", "/Users/me/Downloads", false);
        assert_eq!(not_git["_tag"], "empty");
        assert_eq!(not_git["title"], "Not a Git repository");
        let not_initialized = shown_for("uninitialized", ROOT, true);
        assert_eq!(not_initialized["title"], "No Workbook in example");
        let not_installed = shown_for("missingCommand", ROOT, true);
        assert_eq!(not_installed["title"], "Workbook isn't installed");
        assert!(
            not_installed["detail"]
                .as_str()
                .is_some_and(|detail| detail.contains("Install it"))
        );
    }

    #[test]
    fn the_boards_watched_are_those_opened_and_not_yet_closed() {
        let mut folded =
            mozaic_fold::folded!(Boards, crate::mozaic_workbook_board).on("mozaic:workbook-board");
        for panel in ["panel:a", "panel:b"] {
            folded.fold(
                "board-watched",
                json!({ "panel": panel, "root": ROOT, "commonDir": "/work/example/.git" }),
            );
        }
        folded.fold("board-closed", json!({ "panel": "panel:a" }));
        let watched = folded.ask("watched", json!({}));
        assert_eq!(watched.as_array().map(Vec::len), Some(1));
        assert_eq!(watched[0]["panel"], "panel:b");
    }
}
