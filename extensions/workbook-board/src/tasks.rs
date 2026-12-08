use std::collections::HashSet;
use std::fmt;

use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::Value;

pub const MOST_PARSED: usize = 500;
pub const MOST_FINISHED: usize = 5_000;
const RESULT: &str = "workbook.result";
const LONGEST_MESSAGE: usize = 200;

#[derive(Debug, Deserialize)]
pub struct Status {
    pub status: String,
    pub label: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub tasks: u32,
}

impl Status {
    pub fn is_done(&self) -> bool {
        self.tags.iter().any(|tag| tag == "done")
    }
}

#[derive(Debug, Deserialize)]
pub struct Statuses {
    pub head: String,
    pub statuses: Vec<Status>,
}

impl Statuses {
    pub fn ordered(&self) -> Vec<&Status> {
        let mut ordered: Vec<&Status> = self.statuses.iter().collect();
        ordered.sort_by_key(|status| status.order);
        ordered
    }

    pub fn done(&self) -> HashSet<String> {
        self.statuses
            .iter()
            .filter(|status| status.is_done())
            .map(|status| status.status.clone())
            .collect()
    }
}

#[derive(Debug, Deserialize)]
struct Assignment {
    principal: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Listed {
    id: String,
    #[serde(default)]
    title: String,
    status: String,
    #[serde(default)]
    priority: Option<String>,
    #[serde(default)]
    labels: Vec<String>,
    #[serde(default)]
    assignments: Option<Vec<Assignment>>,
    #[serde(default)]
    due: Option<Value>,
    #[serde(default)]
    overdue: bool,
    #[serde(default)]
    deleted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Task {
    pub id: String,
    pub title: String,
    pub status: String,
    pub priority: Option<String>,
    pub labels: Vec<String>,
    pub assignees: Vec<String>,
    pub due: Option<String>,
    pub overdue: bool,
}

pub const LONGEST_TITLE: usize = 140;

fn cut(text: &str, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text.to_owned();
    }
    let kept: String = text.chars().take(longest - 1).collect();
    format!("{}…", kept.trim_end())
}

impl From<Listed> for Task {
    fn from(listed: Listed) -> Self {
        let due = listed.due.and_then(|due| match due {
            Value::String(text) => Some(text),
            Value::Null => None,
            other => Some(other.to_string()),
        });
        Task {
            title: cut(&listed.title, LONGEST_TITLE),
            id: listed.id,
            status: listed.status,
            priority: listed.priority,
            labels: listed.labels,
            assignees: listed
                .assignments
                .unwrap_or_default()
                .into_iter()
                .map(|assignment| assignment.principal)
                .collect(),
            due,
            overdue: listed.overdue,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Refused {
    pub category: String,
    pub message: String,
}

impl Refused {
    pub fn not_initialized(&self) -> bool {
        self.category == "not-initialized"
    }
}

#[derive(Debug, Deserialize)]
struct Problem {
    #[serde(default)]
    category: String,
    #[serde(default)]
    message: String,
}

impl From<Problem> for Refused {
    fn from(problem: Problem) -> Self {
        Refused {
            category: problem.category,
            message: cut(&problem.message, LONGEST_MESSAGE),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum Answered<T> {
    Read(T),
    Refused(Refused),
}

#[derive(Debug, Deserialize)]
struct Envelope<T> {
    format: String,
    #[serde(default = "Option::default")]
    data: Option<T>,
    #[serde(default)]
    error: Option<Problem>,
}

fn not_json(error: &serde_json::Error) -> String {
    let kind = match error.classify() {
        serde_json::error::Category::Io => "couldn't be read",
        serde_json::error::Category::Syntax => "isn't JSON",
        serde_json::error::Category::Data => "isn't Workbook's JSON",
        serde_json::error::Category::Eof => "ended early",
    };
    format!("{kind} (line {}, column {})", error.line(), error.column())
}

fn settled<T>(
    format: &str,
    data: Option<T>,
    error: Option<Problem>,
) -> Result<Answered<T>, String> {
    match (format == RESULT, data, error) {
        (true, Some(data), _) => Ok(Answered::Read(data)),
        (_, _, Some(problem)) => Ok(Answered::Refused(problem.into())),
        (true, None, None) => Err("has no `data`".to_owned()),
        (false, _, None) => Err(format!("is `{format}`, not `{RESULT}`")),
    }
}

#[derive(Debug, Deserialize)]
struct Said {
    #[serde(default)]
    author: String,
    #[serde(default)]
    body: String,
    #[serde(default, rename = "createdAt")]
    created_at: String,
}

#[derive(Debug, Deserialize)]
pub struct Shown {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub priority: Option<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    comments: Vec<Said>,
}

impl Shown {
    pub fn comments(&self) -> impl Iterator<Item = (&str, &str, &str)> {
        self.comments.iter().map(|said| {
            (
                said.author.as_str(),
                said.body.as_str(),
                said.created_at.as_str(),
            )
        })
    }

    pub fn comment_count(&self) -> usize {
        self.comments.len()
    }
}

pub fn shown(bytes: &[u8]) -> Result<Answered<Shown>, String> {
    let envelope: Envelope<Shown> =
        serde_json::from_slice(bytes).map_err(|error| not_json(&error))?;
    settled(&envelope.format, envelope.data, envelope.error)
}

pub fn refused(bytes: &[u8]) -> Option<Refused> {
    let envelope: Envelope<IgnoredAny> = serde_json::from_slice(bytes).ok()?;
    envelope.error.map(Refused::from)
}

pub fn statuses(bytes: &[u8]) -> Result<Answered<Statuses>, String> {
    let envelope: Envelope<Statuses> =
        serde_json::from_slice(bytes).map_err(|error| not_json(&error))?;
    settled(&envelope.format, envelope.data, envelope.error)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tasks {
    pub tasks: Vec<Task>,
    pub finished: Vec<(String, String)>,
    pub left_out: usize,
}

impl Tasks {
    pub fn complete(&self) -> bool {
        self.left_out == 0
    }
}

struct TasksSeed<'a> {
    done: &'a HashSet<String>,
}

impl<'de> Visitor<'de> for TasksSeed<'_> {
    type Value = Tasks;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a list of tasks")
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Tasks, A::Error> {
        let mut tasks = Tasks::default();
        while let Some(listed) = seq.next_element::<Listed>()? {
            if listed.deleted {
                continue;
            }
            if !self.done.contains(&listed.status) {
                if tasks.tasks.len() < MOST_PARSED {
                    tasks.tasks.push(listed.into());
                } else {
                    tasks.left_out += 1;
                }
            } else if tasks.finished.len() < MOST_FINISHED {
                tasks.finished.push((listed.id, listed.status));
            } else {
                tasks.left_out += 1;
            }
        }
        Ok(tasks)
    }
}

impl<'de> DeserializeSeed<'de> for TasksSeed<'_> {
    type Value = Tasks;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Tasks, D::Error> {
        deserializer.deserialize_seq(self)
    }
}

struct ListSeed<'a> {
    done: &'a HashSet<String>,
}

struct ListEnvelope {
    format: String,
    data: Option<Tasks>,
    error: Option<Problem>,
}

impl<'de> Visitor<'de> for ListSeed<'_> {
    type Value = ListEnvelope;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("Workbook's answer")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<ListEnvelope, A::Error> {
        let mut envelope = ListEnvelope {
            format: String::new(),
            data: None,
            error: None,
        };
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "format" => envelope.format = map.next_value()?,
                "data" => {
                    envelope.data = Some(map.next_value_seed(TasksSeed { done: self.done })?);
                }
                "error" => envelope.error = map.next_value()?,
                _ => {
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(envelope)
    }
}

impl<'de> DeserializeSeed<'de> for ListSeed<'_> {
    type Value = ListEnvelope;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<ListEnvelope, D::Error> {
        deserializer.deserialize_map(self)
    }
}

pub fn tasks(bytes: &[u8], done: &HashSet<String>) -> Result<Answered<Tasks>, String> {
    let mut deserializer = serde_json::Deserializer::from_slice(bytes);
    let envelope = ListSeed { done }
        .deserialize(&mut deserializer)
        .and_then(|envelope| deserializer.end().map(|()| envelope))
        .map_err(|error| not_json(&error))?;
    settled(&envelope.format, envelope.data, envelope.error)
}

#[cfg(test)]
pub mod tests {
    use serde_json::json;

    use super::*;

    pub const STATUS_LIST: &str = include_str!("../tests/fixtures/status-list.json");
    pub const LIST: &str = include_str!("../tests/fixtures/list.json");
    const NOT_INITIALIZED: &str = include_str!("../tests/fixtures/not-initialized.json");

    pub fn read_statuses() -> Statuses {
        match statuses(STATUS_LIST.as_bytes()) {
            Ok(Answered::Read(statuses)) => statuses,
            other => panic!("the status list reads: {other:?}"),
        }
    }

    pub fn read_tasks(text: &str, done: &HashSet<String>) -> Tasks {
        match tasks(text.as_bytes(), done) {
            Ok(Answered::Read(tasks)) => tasks,
            other => panic!("the list reads: {other:?}"),
        }
    }

    #[test]
    fn the_status_list_reads_its_head_and_its_statuses_in_order_with_done_tagged() {
        let statuses = read_statuses();
        assert_eq!(statuses.head, "1111111111111111111111111111111111111111");
        let ordered: Vec<&str> = statuses
            .ordered()
            .iter()
            .map(|status| status.status.as_str())
            .collect();
        assert_eq!(ordered, ["backlog", "ready", "in-progress", "done"]);
        assert_eq!(statuses.done(), HashSet::from(["done".to_owned()]));
    }

    #[test]
    fn the_list_keeps_what_a_card_shows_and_leaves_out_done_tasks() {
        let tasks = read_tasks(LIST, &read_statuses().done());
        let ids: Vec<&str> = tasks.tasks.iter().map(|task| task.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "EX-01M9AY54NKY1AAAAAAAAAAAAAA",
                "EX-01M9AY54NKY1BBBBBBBBBBBBBB",
                "EX-01M9B1PVK804CCCCCCCCCCCCCC"
            ]
        );
        assert_eq!(
            tasks.tasks[0],
            Task {
                id: "EX-01M9AY54NKY1AAAAAAAAAAAAAA".to_owned(),
                title: "Write the board's parser".to_owned(),
                status: "backlog".to_owned(),
                priority: Some("high".to_owned()),
                labels: vec!["board".to_owned(), "parser".to_owned()],
                assignees: vec!["ada@example.com".to_owned()],
                due: Some("2026-12-01".to_owned()),
                overdue: true,
            }
        );
        assert!(!format!("{tasks:?}").contains("SECRET"));
    }

    #[test]
    fn at_most_five_hundred_tasks_are_kept_and_the_rest_are_only_counted() {
        let many: Vec<_> = (0..MOST_PARSED + 20)
            .map(|at| {
                json!({
                    "id": format!("EX-{at:026}"),
                    "title": "x".repeat(400),
                    "description": "SECRET".repeat(100),
                    "status": "backlog",
                })
            })
            .collect();
        let text = json!({ "format": "workbook.result", "version": 1, "data": many }).to_string();
        let tasks = read_tasks(&text, &HashSet::new());
        assert_eq!(tasks.tasks.len(), MOST_PARSED);
        assert_eq!(tasks.left_out, 20);
        assert_eq!(tasks.tasks[0].title.chars().count(), LONGEST_TITLE);
        assert!(tasks.tasks[0].title.ends_with('…'));
    }

    #[test]
    fn a_repository_without_workbook_answers_not_initialized() {
        let Ok(Answered::Refused(answer)) = statuses(NOT_INITIALIZED.as_bytes()) else {
            panic!("not-initialized reads as refused");
        };
        assert!(answer.not_initialized());
        assert!(matches!(
            tasks(NOT_INITIALIZED.as_bytes(), &HashSet::new()),
            Ok(Answered::Refused(_))
        ));
        assert!(refused(NOT_INITIALIZED.as_bytes()).is_some_and(|answer| answer.not_initialized()));
        assert_eq!(refused(b"Error: no such thing"), None);
    }

    #[test]
    fn output_that_isnt_workbooks_json_says_where_without_echoing_it() {
        let reason = statuses(b"{\"format\": \"workbook.result\", \"data\": {\"head\": 5, \"statuses\": [\"Secret title\"]}}")
            .expect_err("a number isn't a head");
        assert!(reason.starts_with("isn't Workbook's JSON"), "{reason}");
        assert!(!reason.contains("Secret"));
        assert!(statuses(b"Error: something").is_err());
    }
}
