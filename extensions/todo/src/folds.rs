use std::collections::{HashMap, HashSet};

use mozaic_ui::{
    Action, Block, EmptyState, Form, FormField, FormInput, PickList, PickOption, Picks,
    SectionHeading, Sent,
};
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::limits::{KEPT_DONE, KEPT_REMOVED, SHOWN};
use crate::mozaic_todo::{
    BadgeReply, Checked, CheckedRankingReply, DayTurned, DigestSet, FindReply, Fold, Found,
    PACKAGE, PanelReply, Ranked, SameAsReply, StandingReply, State, Tally, Todo, TodoAdded,
    TodoChanged, TodoDone, TodoList, TodoRemoved, TodoReopened, TodoView, TodosRanked, TodosReply,
    Upcasters,
};

const SECONDS_A_DAY: i64 = 24 * 60 * 60;
const RANKED_TITLE: &str = "Today, ranked by agent";
const UNRANKED_TITLE: &str = "Today";

#[derive(Clone, Serialize, Deserialize)]
struct Held {
    seq: u64,
    todo: Todo,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Todos {
    next: u64,
    open: Vec<Held>,
    done: Vec<Held>,
    removed: Vec<Held>,
    ranking: Vec<Ranked>,
    ranked_at: Option<u64>,
    digest: Option<String>,
    today: Option<String>,
    offset_minutes: Option<i32>,
}

fn take(held: &mut Vec<Held>, id: &str) -> Option<Held> {
    let at = held.iter().position(|held| held.todo.id == id)?;
    Some(held.remove(at))
}

fn keep(held: &mut Vec<Held>, kept: Held, most: usize) {
    held.insert(0, kept);
    held.truncate(most);
}

fn view(held: &Held, why: Option<&str>, done: bool) -> TodoView {
    TodoView {
        id: held.todo.id.clone(),
        text: held.todo.text.clone(),
        due: held.todo.due.clone(),
        from: held.todo.from,
        why: why.map(str::to_owned),
        done,
    }
}

fn local_clock(at: u64, offset_minutes: i32) -> String {
    let seconds = i64::try_from(at / 1000).unwrap_or(0) + i64::from(offset_minutes) * 60;
    let in_day = seconds.rem_euclid(SECONDS_A_DAY);
    format!("{:02}:{:02}", in_day / 3600, in_day % 3600 / 60)
}

fn button(label: &str, request: &str, payload: &str) -> Action {
    Action {
        label: label.to_owned(),
        request: format!("{PACKAGE}/{request}"),
        payload: payload.to_owned(),
        strm: None,
        confirm: None,
    }
}

impl Todos {
    fn ordered(&self) -> Vec<(&Held, Option<&str>)> {
        let open: HashMap<&str, &Held> = self
            .open
            .iter()
            .map(|held| (held.todo.id.as_str(), held))
            .collect();
        let mut seen = HashSet::new();
        let mut ordered = Vec::with_capacity(self.open.len());
        for ranked in &self.ranking {
            if let Some(held) = open
                .get(ranked.id.as_str())
                .filter(|_| seen.insert(&ranked.id))
            {
                ordered.push((*held, Some(ranked.why.as_str())));
            }
        }
        ordered.extend(
            self.open
                .iter()
                .rev()
                .filter(|held| !seen.contains(&held.todo.id))
                .map(|held| (held, None)),
        );
        ordered
    }

    fn due_by_today(&self, held: &Held) -> bool {
        match (&self.today, &held.todo.due) {
            (Some(today), Some(due)) => due <= today,
            _ => false,
        }
    }

    fn due_words(&self, due: &str) -> String {
        match &self.today {
            Some(today) if due == today => "due today".to_owned(),
            Some(today) if due < today.as_str() => format!("overdue, was due {due}"),
            _ => format!("due {due}"),
        }
    }

    fn option(&self, held: &Held, why: Option<&str>) -> PickOption {
        let detail: Vec<String> = [
            why.filter(|why| !why.is_empty()).map(str::to_owned),
            held.todo.due.as_deref().map(|due| self.due_words(due)),
        ]
        .into_iter()
        .flatten()
        .collect();
        PickOption {
            value: held.todo.id.clone(),
            label: held.todo.text.clone(),
            description: (!detail.is_empty()).then(|| detail.join(" · ")),
        }
    }

    fn ranked_line(&self) -> Option<String> {
        match (self.ranked_at, self.offset_minutes) {
            (Some(at), Some(offset)) => Some(format!("Ranked {}", local_clock(at, offset))),
            (Some(_), None) => Some("Ranked".to_owned()),
            (None, _) if !self.open.is_empty() => Some("Not ranked yet".to_owned()),
            (None, _) => None,
        }
    }

    fn open_list(&self) -> Vec<Block> {
        let ordered = self.ordered();
        let options: Vec<PickOption> = ordered
            .iter()
            .take(SHOWN)
            .map(|(held, why)| self.option(held, *why))
            .collect();
        let mut blocks = Vec::new();
        if options.is_empty() {
            blocks.push(Block::Empty(EmptyState {
                icon: None,
                title: "Nothing open".to_owned(),
                detail: Some("Add a task below, or ask your agent to.".to_owned()),
                action: None,
            }));
            return blocks;
        }
        blocks.push(Block::Picks(PickList {
            label: None,
            picks: Picks {
                options,
                many: true,
            },
            chosen: self.done.iter().map(|held| held.todo.id.clone()).collect(),
            sent: Sent {
                request: "tick".to_owned(),
                payload: r#"{"done":false}"#.to_owned(),
            },
        }));
        if ordered.len() > SHOWN {
            blocks.push(Block::Text {
                value: format!("and {} more open", ordered.len() - SHOWN),
            });
        }
        blocks
    }

    fn done_list(&self) -> Vec<Block> {
        if self.done.is_empty() {
            return Vec::new();
        }
        let options: Vec<PickOption> = self
            .done
            .iter()
            .map(|held| PickOption {
                value: held.todo.id.clone(),
                label: held.todo.text.clone(),
                description: None,
            })
            .collect();
        let chosen = options.iter().map(|option| option.value.clone()).collect();
        vec![
            Block::Section(SectionHeading {
                title: "Done".to_owned(),
                count: Some(self.done.len().to_string()),
                folds: Some(1),
                closed: Some(true),
                sort: None,
                actions: Vec::new(),
            }),
            Block::Picks(PickList {
                label: None,
                picks: Picks {
                    options,
                    many: true,
                },
                chosen,
                sent: Sent {
                    request: "tick".to_owned(),
                    payload: r#"{"done":true}"#.to_owned(),
                },
            }),
        ]
    }

    fn adding() -> Block {
        Block::Form(Form {
            fields: vec![FormField {
                name: "text".to_owned(),
                label: "Add a task".to_owned(),
                input: FormInput::Line {
                    value: "What needs doing".to_owned(),
                },
                value: String::new(),
                segmented: None,
            }],
            buttons: vec![button("Add", "add", r#"{"from":"you"}"#)],
            off: None,
            preview: None,
        })
    }
}

impl Fold for Todos {
    fn todo_added(&mut self, event: Event<TodoAdded>) -> Result<(), String> {
        let todo = event.payload.todo;
        let known = self
            .open
            .iter()
            .chain(&self.done)
            .chain(&self.removed)
            .any(|held| held.todo.id == todo.id);
        if known {
            return Ok(());
        }
        self.next += 1;
        self.open.push(Held {
            seq: self.next,
            todo,
        });
        Ok(())
    }

    fn todo_changed(&mut self, event: Event<TodoChanged>) -> Result<(), String> {
        let TodoChanged { id, text, due } = event.payload;
        for held in self.open.iter_mut().chain(&mut self.done) {
            if held.todo.id == id {
                held.todo.text = text;
                held.todo.due = due;
                break;
            }
        }
        Ok(())
    }

    fn todo_done(&mut self, event: Event<TodoDone>) -> Result<(), String> {
        if let Some(held) = take(&mut self.open, &event.payload.id) {
            keep(&mut self.done, held, KEPT_DONE);
        }
        Ok(())
    }

    fn todo_reopened(&mut self, event: Event<TodoReopened>) -> Result<(), String> {
        let id = &event.payload.id;
        let Some(held) = take(&mut self.done, id).or_else(|| take(&mut self.removed, id)) else {
            return Ok(());
        };
        let at = self.open.partition_point(|open| open.seq < held.seq);
        self.open.insert(at, held);
        Ok(())
    }

    fn todo_removed(&mut self, event: Event<TodoRemoved>) -> Result<(), String> {
        let id = &event.payload.id;
        if let Some(held) = take(&mut self.open, id).or_else(|| take(&mut self.done, id)) {
            keep(&mut self.removed, held, KEPT_REMOVED);
        }
        Ok(())
    }

    fn todos_ranked(&mut self, event: Event<TodosRanked>) -> Result<(), String> {
        self.ranking = event.payload.order;
        self.ranked_at = Some(event.ts);
        Ok(())
    }

    fn digest_set(&mut self, event: Event<DigestSet>) -> Result<(), String> {
        self.digest = Some(event.payload.text);
        Ok(())
    }

    fn day_turned(&mut self, event: Event<DayTurned>) -> Result<(), String> {
        self.today = Some(event.payload.date);
        self.offset_minutes = event.payload.offset_minutes;
        Ok(())
    }

    fn todos(&self) -> TodosReply {
        let ordered = self.ordered();
        TodoList {
            today: self.today.clone(),
            open_count: u32::try_from(ordered.len()).unwrap_or(u32::MAX),
            open: ordered
                .iter()
                .take(SHOWN)
                .map(|(held, why)| view(held, *why, false))
                .collect(),
            done: self
                .done
                .iter()
                .map(|held| view(held, None, true))
                .collect(),
            digest: self.digest.clone(),
            ranked_at: self.ranked_at.map(U64),
        }
    }

    fn panel(&self) -> PanelReply {
        let mut blocks = Vec::new();
        if let Some(line) = self.ranked_line() {
            blocks.push(Block::Text { value: line });
        }
        if let Some(digest) = &self.digest {
            blocks.push(Block::Markdown {
                value: digest.clone(),
            });
        }
        blocks.push(Block::Section(SectionHeading {
            title: if self.ranked_at.is_some() {
                RANKED_TITLE
            } else {
                UNRANKED_TITLE
            }
            .to_owned(),
            count: Some(format!(
                "{} open, {} done",
                self.open.len(),
                self.done.len()
            )),
            folds: None,
            closed: None,
            sort: None,
            actions: Vec::new(),
        }));
        blocks.extend(self.open_list());
        blocks.extend(self.done_list());
        blocks.push(Self::adding());
        blocks.push(Block::Action(button("Rank with agent", "ask-agent", "{}")));
        blocks
    }

    fn badge(&self) -> BadgeReply {
        let due = self
            .open
            .iter()
            .filter(|held| self.due_by_today(held))
            .count();
        u32::try_from(due).unwrap_or(u32::MAX)
    }

    fn find(&self, id: String) -> FindReply {
        let found = |held: &Held, state| Found {
            state,
            text: held.todo.text.clone(),
            due: held.todo.due.clone(),
        };
        let wherever = |held: &Vec<Held>, state| {
            held.iter()
                .find(|held| held.todo.id == id)
                .map(|held| found(held, state))
        };
        wherever(&self.open, State::Open)
            .or_else(|| wherever(&self.done, State::Done))
            .or_else(|| wherever(&self.removed, State::Removed))
    }

    fn same_as(&self, text: String) -> SameAsReply {
        let wanted = text.trim().to_lowercase();
        self.open
            .iter()
            .find(|held| held.todo.text.trim().to_lowercase() == wanted)
            .map(|held| held.todo.id.clone())
    }

    fn standing(&self) -> StandingReply {
        Tally {
            open: u32::try_from(self.open.len()).unwrap_or(u32::MAX),
            today: self.today.clone(),
            digest: self.digest.clone(),
        }
    }

    fn checked_ranking(&self, order: Vec<Ranked>) -> CheckedRankingReply {
        let open: HashSet<&str> = self.open.iter().map(|held| held.todo.id.as_str()).collect();
        let mut seen = HashSet::new();
        let order: Vec<Ranked> = order
            .into_iter()
            .filter(|ranked| open.contains(ranked.id.as_str()) && seen.insert(ranked.id.clone()))
            .collect();
        let mut seen = HashSet::new();
        let before: Vec<&Ranked> = self
            .ranking
            .iter()
            .filter(|ranked| open.contains(ranked.id.as_str()) && seen.insert(ranked.id.as_str()))
            .collect();
        let changed = before.len() != order.len()
            || before
                .iter()
                .zip(&order)
                .any(|(before, now)| *before != now);
        Checked { order, changed }
    }
}

impl Upcasters for Todos {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    type Folded = mozaic_fold::testing::Folded<Todos>;

    fn folded() -> Folded {
        mozaic_fold::folded!(Todos, crate::mozaic_todo)
    }

    fn add(folded: &mut Folded, id: &str, due: Option<&str>) {
        let todo = json!({ "id": id, "text": format!("task {id}"), "due": due, "from": "you" });
        folded.fold("todo-added", json!({ "todo": todo }));
    }

    fn ranked(folded: &mut Folded, ids: &[&str]) {
        let order: Vec<Value> = ids
            .iter()
            .map(|id| json!({ "id": id, "why": format!("because {id}") }))
            .collect();
        folded.fold("todos-ranked", json!({ "order": order }));
    }

    fn open(folded: &Folded) -> Vec<String> {
        let list = folded.ask("todos", json!({}));
        list["open"]
            .as_array()
            .expect("open todos")
            .iter()
            .map(|todo| todo["id"].as_str().expect("an id").to_owned())
            .collect()
    }

    #[test]
    fn the_latest_ranking_comes_first_with_unknown_ids_dropped_and_the_unranked_newest_first() {
        let mut folded = folded();
        for id in ["a", "b", "c", "d"] {
            add(&mut folded, id, None);
        }
        assert_eq!(open(&folded), ["d", "c", "b", "a"]);
        ranked(&mut folded, &["ghost", "b", "a", "b"]);
        assert_eq!(open(&folded), ["b", "a", "d", "c"]);
        let list = folded.ask("todos", json!({}));
        assert_eq!(list["open"][0]["why"], "because b");
        assert_eq!(list["open"][2]["why"], Value::Null);
        add(&mut folded, "e", None);
        assert_eq!(open(&folded), ["b", "a", "e", "d", "c"]);
    }

    #[test]
    fn facts_in_any_order_lose_and_duplicate_nothing() {
        let mut folded = folded();
        folded.fold("todo-done", json!({ "id": "a" }));
        folded.fold(
            "todo-changed",
            json!({ "id": "a", "text": "x", "due": null }),
        );
        folded.fold("todo-removed", json!({ "id": "a" }));
        add(&mut folded, "a", None);
        add(&mut folded, "a", None);
        add(&mut folded, "b", None);
        add(&mut folded, "c", None);
        ranked(&mut folded, &["c", "a"]);
        folded.fold("todo-done", json!({ "id": "c" }));
        folded.fold("todo-done", json!({ "id": "c" }));
        folded.fold(
            "todo-changed",
            json!({ "id": "a", "text": "changed", "due": "2026-12-09" }),
        );
        folded.fold("todo-removed", json!({ "id": "b" }));
        assert_eq!(open(&folded), ["a"]);
        let list = folded.ask("todos", json!({}));
        assert_eq!(list["open"][0]["text"], "changed");
        assert_eq!(list["done"].as_array().map(Vec::len), Some(1));
        folded.fold("todo-reopened", json!({ "id": "c" }));
        folded.fold("todo-reopened", json!({ "id": "b" }));
        folded.fold("todo-reopened", json!({ "id": "b" }));
        assert_eq!(open(&folded), ["c", "a", "b"]);
        assert_eq!(folded.ask("find", json!({ "id": "c" }))["state"], "open");
        assert_eq!(folded.ask("find", json!({ "id": "zzz" })), Value::Null);
    }

    #[test]
    fn what_is_due_today_or_overdue_counts_once_the_day_is_known() {
        let mut folded = folded();
        add(&mut folded, "late", Some("2026-12-01"));
        add(&mut folded, "now", Some("2026-12-08"));
        add(&mut folded, "soon", Some("2026-12-20"));
        add(&mut folded, "none", None);
        assert_eq!(folded.ask("badge", json!({})), 0);
        folded.fold(
            "day-turned",
            json!({ "date": "2026-12-08", "offsetMinutes": -300 }),
        );
        assert_eq!(folded.ask("badge", json!({})), 2);
        let panel = folded.ask("panel", json!({}));
        let text = panel.to_string();
        assert!(text.contains("overdue, was due 2026-12-01"), "{text}");
        assert!(text.contains("due today"), "{text}");
        assert!(text.contains("due 2026-12-20"), "{text}");
        folded.fold(
            "day-turned",
            json!({ "date": "2026-12-09", "offsetMinutes": -300 }),
        );
        assert_eq!(folded.ask("badge", json!({})), 2);
        folded.fold(
            "day-turned",
            json!({ "date": "2026-12-21", "offsetMinutes": null }),
        );
        assert_eq!(folded.ask("badge", json!({})), 3);
    }

    #[test]
    fn done_keeps_the_last_fifty_and_removed_the_last_twenty() {
        let mut folded = folded();
        for number in 0..60 {
            let id = format!("t{number}");
            add(&mut folded, &id, None);
            folded.fold("todo-done", json!({ "id": id }));
        }
        let list = folded.ask("todos", json!({}));
        let done = list["done"].as_array().expect("done");
        assert_eq!(done.len(), 50);
        assert_eq!(done[0]["id"], "t59");
        assert_eq!(done[49]["id"], "t10");
        for number in 10..40 {
            folded.fold("todo-removed", json!({ "id": format!("t{number}") }));
        }
        assert_eq!(
            folded.ask("find", json!({ "id": "t39" }))["state"],
            "removed"
        );
        assert_eq!(folded.ask("find", json!({ "id": "t10" })), Value::Null);
    }

    #[test]
    fn the_app_shows_the_ranking_time_the_digest_the_ticks_and_the_done_fold() {
        let mut folded = folded();
        add(&mut folded, "a", None);
        add(&mut folded, "b", None);
        folded.fold(
            "day-turned",
            json!({ "date": "2026-12-08", "offsetMinutes": -300 }),
        );
        ranked(&mut folded, &["b", "a"]);
        folded.fold("digest-set", json!({ "text": "Ship the **board**." }));
        folded.fold("todo-done", json!({ "id": "a" }));
        let panel = folded.ask("panel", json!({}));
        let blocks = panel.as_array().expect("blocks");
        assert_eq!(blocks[0]["value"], "Ranked 17:13");
        assert_eq!(blocks[1]["_tag"], "markdown");
        assert_eq!(blocks[2]["title"], "Today, ranked by agent");
        assert_eq!(blocks[2]["count"], "1 open, 1 done");
        assert_eq!(blocks[3]["picks"]["options"][0]["description"], "because b");
        assert_eq!(blocks[3]["picks"]["many"], true);
        assert_eq!(blocks[3]["chosen"], json!(["a"]));
        assert_eq!(blocks[4]["title"], "Done");
        assert_eq!(blocks[4]["folds"], 1);
        assert_eq!(blocks[5]["chosen"], json!(["a"]));
        assert_eq!(blocks[6]["_tag"], "form");
        assert_eq!(blocks[6]["buttons"][0]["request"], "mozaic:todo/add");
        assert_eq!(blocks[7]["label"], "Rank with agent");
        assert_eq!(blocks[7]["request"], "mozaic:todo/ask-agent");
    }

    #[test]
    fn a_ranking_that_changes_nothing_is_told_apart_from_one_that_does() {
        let mut folded = folded();
        add(&mut folded, "a", None);
        add(&mut folded, "b", None);
        let order = |ids: &[&str], why: &str| {
            let order: Vec<Value> = ids
                .iter()
                .map(|id| json!({ "id": id, "why": why }))
                .collect();
            json!({ "order": order })
        };
        let first = folded.ask("checked-ranking", order(&["b", "ghost", "a"], "x"));
        assert_eq!(first["changed"], true);
        assert_eq!(first["order"].as_array().map(Vec::len), Some(2));
        ranked(&mut folded, &["b", "a"]);
        let same = folded.ask("checked-ranking", order(&["b", "ghost", "a"], "because b"));
        assert_eq!(same["changed"], true);
        folded.fold(
            "todos-ranked",
            json!({ "order": [{ "id": "b", "why": "x" }, { "id": "a", "why": "x" }] }),
        );
        let same = folded.ask("checked-ranking", order(&["b", "ghost", "a"], "x"));
        assert_eq!(same["changed"], false);
        let swapped = folded.ask("checked-ranking", order(&["a", "b"], "x"));
        assert_eq!(swapped["changed"], true);
    }
}
