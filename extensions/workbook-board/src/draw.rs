use std::collections::BTreeMap;

use mozaic_ui::{Badge, Block, Board, BoardCard, BoardColumn, Sent, Tone};

use crate::moves::StatusMap;
use crate::mozaic_workbook_board::PACKAGE;
use crate::tasks::{Status, Statuses, Task, Tasks};

pub const MOST_CARDS: usize = 50;
const SHORTEST_ID: usize = 8;

fn color_of(priority: Option<&str>) -> Option<String> {
    let color = match priority? {
        "urgent" | "critical" => "red",
        "high" => "orange",
        "medium" => "yellow",
        "low" => "blue",
        _ => return None,
    };
    Some(color.to_owned())
}

fn shared(one: &str, other: &str) -> usize {
    one.chars()
        .zip(other.chars())
        .take_while(|(left, right)| left == right)
        .count()
}

fn short_ids(tasks: &[Task]) -> BTreeMap<&str, String> {
    let mut ids: Vec<&str> = tasks.iter().map(|task| task.id.as_str()).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.iter()
        .enumerate()
        .map(|(at, id)| {
            let key = id.find('-').map_or(0, |dash| dash + 1);
            let before = at.checked_sub(1).map_or(0, |at| shared(id, ids[at]));
            let after = ids.get(at + 1).map_or(0, |next| shared(id, next));
            let length = (before.max(after) + 1).max(key + SHORTEST_ID);
            (*id, id.chars().take(length).collect())
        })
        .collect()
}

fn badges(task: &Task) -> Vec<Badge> {
    let labels = task.labels.iter().map(|label| Badge {
        text: label.clone(),
        tone: None,
        color: None,
    });
    let due = task.due.as_ref().map(|due| Badge {
        text: format!("Due {due}"),
        tone: task.overdue.then_some(Tone::Bad),
        color: None,
    });
    labels.chain(due).collect()
}

fn card(task: &Task, short: Option<&String>) -> BoardCard {
    BoardCard {
        key: task.id.clone(),
        title: task.title.clone(),
        kind: short.cloned(),
        color: color_of(task.priority.as_deref()),
        people: task.assignees.clone(),
        badges: badges(task),
        links: Vec::new(),
        actions: Vec::new(),
        current: false,
        popup: Some(Sent {
            request: "card-details".to_owned(),
            payload: serde_json::json!({ "card": task.id }).to_string(),
        }),
        open: None,
        menu: Vec::new(),
        tags: task.labels.clone(),
    }
}

fn column(status: &Status, tasks: &[Task], shorts: &BTreeMap<&str, String>) -> BoardColumn {
    if status.is_done() {
        return BoardColumn {
            key: status.status.clone(),
            title: status.label.clone(),
            cards: Vec::new(),
            total: Some(status.tasks),
            empty: Some(format!("{} done", status.tasks)),
        };
    }
    let held: Vec<&Task> = tasks
        .iter()
        .filter(|task| task.status == status.status)
        .collect();
    let count = u32::try_from(held.len())
        .unwrap_or(u32::MAX)
        .max(status.tasks);
    let cards: Vec<BoardCard> = held
        .into_iter()
        .take(MOST_CARDS)
        .map(|task| card(task, shorts.get(task.id.as_str())))
        .collect();
    let shown = u32::try_from(cards.len()).unwrap_or(u32::MAX);
    BoardColumn {
        key: status.status.clone(),
        title: status.label.clone(),
        cards,
        total: (count > shown).then_some(count),
        empty: Some("No tasks".to_owned()),
    }
}

pub fn board(label: &str, statuses: &Statuses, tasks: &[Task]) -> Vec<Block> {
    let shorts = short_ids(tasks);
    vec![Block::Board(Board {
        label: label.to_owned(),
        columns: statuses
            .ordered()
            .into_iter()
            .map(|status| column(status, tasks, &shorts))
            .collect(),
        r#move: Some(format!("{PACKAGE}/move-card")),
        compact: None,
    })]
}

pub fn status_map(listed: &Tasks) -> StatusMap {
    listed
        .tasks
        .iter()
        .map(|task| (task.id.clone(), task.status.clone()))
        .chain(listed.finished.iter().cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tasks::tests::{LIST, read_statuses, read_tasks};

    type Column<'a> = (&'a str, &'a str, usize, Option<u32>, Option<&'a str>);

    fn drawn() -> (Vec<Block>, String) {
        let statuses = read_statuses();
        let tasks = read_tasks(LIST, &statuses.done());
        let blocks = board("example tasks", &statuses, &tasks.tasks);
        let map = serde_json::to_string(&status_map(&tasks)).expect("a map encodes");
        (blocks, map)
    }

    #[test]
    fn the_board_has_a_column_for_each_status_in_order_with_done_as_a_count() {
        let (blocks, _) = drawn();
        let [Block::Board(board)] = blocks.as_slice() else {
            panic!("one board: {blocks:?}");
        };
        assert_eq!(
            board.r#move.as_deref(),
            Some("mozaic:workbook-board/move-card")
        );
        let columns: Vec<Column> = board
            .columns
            .iter()
            .map(|column| {
                (
                    column.key.as_str(),
                    column.title.as_str(),
                    column.cards.len(),
                    column.total,
                    column.empty.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            columns,
            [
                ("backlog", "Backlog", 2, None, Some("No tasks")),
                ("ready", "Ready", 0, None, Some("No tasks")),
                ("in-progress", "In Progress", 1, None, Some("No tasks")),
                ("done", "Done", 0, Some(142), Some("142 done")),
            ]
        );
        let first = &board.columns[0].cards[0];
        assert_eq!(first.key, "EX-01M9AY54NKY1AAAAAAAAAAAAAA");
        assert_eq!(first.kind.as_deref(), Some("EX-01M9AY54NKY1A"));
        assert_eq!(first.title, "Write the board's parser");
        assert_eq!(first.color.as_deref(), Some("orange"));
        assert_eq!(first.people, ["ada@example.com"]);
        let badges: Vec<(&str, Option<Tone>)> = first
            .badges
            .iter()
            .map(|badge| (badge.text.as_str(), badge.tone))
            .collect();
        assert_eq!(
            badges,
            [
                ("board", None),
                ("parser", None),
                ("Due 2026-12-01", Some(Tone::Bad))
            ]
        );
        assert_eq!(
            board.columns[2].cards[0].kind.as_deref(),
            Some("EX-01M9B1PV")
        );
    }

    #[test]
    fn no_description_reaches_the_drawn_board_or_the_status_map() {
        let (blocks, map) = drawn();
        let drawn = serde_json::to_string(&blocks).expect("blocks encode");
        assert!(!drawn.contains("SECRET"), "{drawn}");
        assert!(!map.contains("SECRET"));
        assert!(!map.contains("parser"));
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&map).expect("JSON"),
            json!({
                "EX-01M9AY54NKY1AAAAAAAAAAAAAA": "backlog",
                "EX-01M9AY54NKY1BBBBBBBBBBBBBB": "backlog",
                "EX-01M9B1PVK804CCCCCCCCCCCCCC": "in-progress",
                "EX-01M9B1PVK804DDDDDDDDDDDDDD": "done",
            })
        );
    }

    #[test]
    fn a_column_shows_fifty_cards_and_counts_the_rest() {
        let statuses = read_statuses();
        let tasks: Vec<Task> = (0..MOST_CARDS + 7)
            .map(|at| Task {
                id: format!("EX-{at:026}"),
                title: format!("Task {at}"),
                status: "ready".to_owned(),
                priority: None,
                labels: Vec::new(),
                assignees: Vec::new(),
                due: None,
                overdue: false,
            })
            .collect();
        let drawn = board("tasks", &statuses, &tasks);
        let [Block::Board(board)] = drawn.as_slice() else {
            panic!("a board");
        };
        let ready = &board.columns[1];
        assert_eq!(ready.cards.len(), MOST_CARDS);
        assert_eq!(ready.total, Some(57));
    }
}
