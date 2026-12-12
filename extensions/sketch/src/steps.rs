use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use crate::expand::{BLOCKS, Context, STATE, chosen_at, expand, is_picks, option_values, wanted};
use crate::mozaic_sketch::Problem;
use crate::picks;

pub const STEP_KEY: &str = "#step";
pub const STEP: &str = "mozaic:sketch/step";
const CHOOSE_BY_PICKING: &str = "pick";
const MOVE: &str = "step";
const REVIEW: &str = "review";
const ANSWERED: &str = "✓ ";

#[derive(Debug, PartialEq, Eq)]
struct Question {
    lead: Vec<Value>,
    block: Value,
    key: String,
    title: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Question(usize),
    Review,
}

impl Step {
    fn name(self) -> String {
        match self {
            Step::Question(at) => at.to_string(),
            Step::Review => REVIEW.to_owned(),
        }
    }
}

struct Plan {
    questions: Vec<Question>,
    tail: Vec<Value>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Asking {
    pub total: usize,
    pub answered: usize,
}

pub fn asking(blocks: &[Value], remembered: &BTreeMap<String, String>) -> Asking {
    let plan = Plan::of(blocks);
    Asking {
        total: plan.questions.len(),
        answered: plan.answered(remembered).count(),
    }
}

pub fn first_unanswered(blocks: &[Value], remembered: &BTreeMap<String, String>) -> String {
    let plan = Plan::of(blocks);
    plan.questions
        .iter()
        .position(|question| !remembered.contains_key(&question.key))
        .map_or(Step::Review, Step::Question)
        .name()
}

pub fn is_step(chosen: &str, blocks: &[Value]) -> bool {
    Plan::of(blocks).step_named(chosen).is_some()
}

pub fn expand_in_steps(
    blocks: Vec<Value>,
    context: &Context,
    closing: Vec<Value>,
) -> (Vec<Value>, Vec<Problem>) {
    if !blocks.iter().any(|block| state_of(block).is_some()) {
        let (mut shown, problems) = expand(blocks, context);
        shown.extend(closing);
        return (shown, problems);
    }
    let plan = Plan::of(&blocks);
    let (_, problems) = expand(blocks.clone(), context);
    let step = plan.step_in(context);
    let mut shown = vec![plan.chips(step, context)];
    shown.extend(match step {
        Step::Question(at) => plan.asking(at, context),
        Step::Review => plan.reviewing(&blocks, context, closing),
    });
    (shown, problems)
}

impl Plan {
    fn of(blocks: &[Value]) -> Plan {
        let mut questions = Vec::new();
        let mut lead = Vec::new();
        let mut heading: Option<String> = None;
        for block in blocks {
            let Some(key) = state_of(block) else {
                if let Some(text) = heading_of(block) {
                    heading = Some(text);
                }
                lead.push(block.clone());
                continue;
            };
            let title = label_of(block)
                .or_else(|| heading.clone())
                .unwrap_or_else(|| key.clone());
            questions.push(Question {
                lead: std::mem::take(&mut lead),
                block: block.clone(),
                key,
                title,
            });
        }
        Plan {
            questions,
            tail: lead,
        }
    }

    fn answered<'a>(
        &'a self,
        remembered: &'a BTreeMap<String, String>,
    ) -> impl Iterator<Item = &'a Question> {
        self.questions
            .iter()
            .filter(|question| remembered.contains_key(&question.key))
    }

    fn step_named(&self, name: &str) -> Option<Step> {
        if name == REVIEW {
            return Some(Step::Review);
        }
        name.parse::<usize>()
            .ok()
            .filter(|at| *at < self.questions.len())
            .map(Step::Question)
    }

    fn step_in(&self, context: &Context) -> Step {
        wanted(STEP_KEY, context)
            .as_ref()
            .and_then(Value::as_str)
            .and_then(|name| self.step_named(name))
            .unwrap_or(Step::Question(0))
    }

    fn chips(&self, step: Step, context: &Context) -> Value {
        let questions = self.questions.iter().enumerate().map(|(at, question)| {
            let mark = if context.remembered.contains_key(&question.key) {
                ANSWERED
            } else {
                ""
            };
            json!({ "value": Step::Question(at).name(), "label": format!("{mark}{}", question.title) })
        });
        let review = json!({ "value": Step::Review.name(), "label": "Review" });
        json!({
            "_tag": "tabs",
            "label": "Questions",
            "options": questions.chain([review]).collect::<Vec<_>>(),
            "chosen": step.name(),
            "sent": { "request": MOVE, "payload": "{}" },
        })
    }

    fn asking(&self, at: usize, context: &Context) -> Vec<Value> {
        let question = &self.questions[at];
        let mut shown = expand(question.lead.clone(), context).0;
        shown.extend(options_of(question, context));
        let next = if at + 1 < self.questions.len() {
            ("Next", Step::Question(at + 1))
        } else {
            ("Review", Step::Review)
        };
        shown.extend(back_from(at.checked_sub(1).map(Step::Question)));
        shown.push(go("primary", next.0, next.1));
        shown
    }

    fn reviewing(&self, blocks: &[Value], context: &Context, closing: Vec<Value>) -> Vec<Value> {
        let mut shown: Vec<Value> = picks::walked(blocks, context)
            .iter()
            .map(|pick| json!({ "_tag": "markdown", "value": summary(pick) }))
            .collect();
        shown.extend(expand(self.tail.clone(), context).0);
        shown.extend(back_from(
            self.questions.len().checked_sub(1).map(Step::Question),
        ));
        shown.extend(closing);
        shown
    }
}

fn summary(pick: &picks::Pick) -> String {
    let note = pick
        .note
        .as_ref()
        .map(|note| format!("\n\n> {note}"))
        .unwrap_or_default();
    format!("**{}**\n\n{}{note}", pick.question, pick.answer)
}

fn back_from(before: Option<Step>) -> Option<Value> {
    before.map(|step| go("action", "Back", step))
}

fn go(tag: &str, label: &str, step: Step) -> Value {
    json!({
        "_tag": tag,
        "label": label,
        "request": STEP,
        "payload": json!({ "chosen": step.name() }).to_string(),
        "strm": null,
        "confirm": null,
    })
}

fn options_of(question: &Question, context: &Context) -> Vec<Value> {
    let Some(object) = question.block.as_object() else {
        return Vec::new();
    };
    if is_picks(object) {
        return expand(vec![question.block.clone()], context).0;
    }
    let values = option_values(&object["options"]);
    let at = chosen_at(object, &question.key, context);
    let mut shown = expand(vec![radios(object, &question.key)], context).0;
    let notes = shown.split_off(1);
    shown[0]["chosen"] = json!(values.get(at).into_iter().collect::<Vec<_>>());
    shown.extend(expand(preview_of(object, at), context).0);
    shown.extend(notes);
    shown
}

fn radios(object: &Map<String, Value>, key: &str) -> Value {
    let options: Vec<Value> = object["options"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|option| {
            json!({
                "value": option["value"],
                "label": option["label"],
                "description": option.get("description").cloned().unwrap_or(Value::Null),
            })
        })
        .collect();
    json!({
        "_tag": "picks",
        "label": null,
        "picks": { "options": options, "many": false },
        "chosen": [],
        "sent": { "request": CHOOSE_BY_PICKING, "payload": json!({ "key": key }).to_string() },
        STATE: key,
    })
}

fn preview_of(object: &Map<String, Value>, at: usize) -> Vec<Value> {
    object
        .get(BLOCKS)
        .and_then(|shown| shown.get(at))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn state_of(block: &Value) -> Option<String> {
    block.get(STATE).and_then(Value::as_str).map(str::to_owned)
}

fn label_of(block: &Value) -> Option<String> {
    block
        .get("label")
        .and_then(Value::as_str)
        .filter(|label| !label.trim().is_empty())
        .map(str::to_owned)
}

fn heading_of(block: &Value) -> Option<String> {
    (block.get("_tag").and_then(Value::as_str) == Some("heading"))
        .then(|| block.get("value").and_then(Value::as_str))
        .flatten()
        .map(picks::unnumbered)
}
#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::expand::note_key;

    fn tabs(key: &str, label: Option<&str>, under: [&str; 2]) -> Value {
        json!({
            "_tag": "tabs", "label": label, "chosen": "", STATE: key,
            "options": [{ "value": "a", "label": "A" }, { "value": "b", "label": "B" }],
            BLOCKS: [
                [{ "_tag": "text", "value": under[0] }],
                [{ "_tag": "text", "value": under[1] }],
            ],
        })
    }

    fn checklist(key: &str) -> Value {
        json!({
            "_tag": "picks", "label": "Also", "chosen": [], STATE: key,
            "picks": { "many": true, "options": [
                { "value": "x", "label": "X", "description": "does x" },
                { "value": "y", "label": "Y", "description": null },
            ] },
        })
    }

    fn heading(text: &str) -> Value {
        json!({ "_tag": "heading", "value": text })
    }

    fn text(value: &str) -> Value {
        json!({ "_tag": "text", "value": value })
    }

    fn sketch() -> Vec<Value> {
        vec![
            text("intro"),
            heading("1. Layout"),
            text("how apps share"),
            tabs("layout", None, ["one at a time", "tiled"]),
            heading("2. Drop"),
            tabs("drop", Some("While dragging"), ["lights up", "ghost"]),
            heading("3. Also"),
            checklist("also"),
            text("that is all"),
        ]
    }

    fn drawn(blocks: Vec<Value>, initial: Value, remembered: &[(&str, &str)]) -> Vec<Value> {
        let initial = initial.as_object().cloned().unwrap_or_default();
        let remembered: BTreeMap<String, String> = remembered
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect();
        let context = Context {
            pictures: &|_| Err("none".to_owned()),
            initial: &initial,
            remembered: &remembered,
            terminals: &[],
            home: None,
            confirms: false,
            notes: true,
        };
        expand_in_steps(blocks, &context, vec![text("closing")]).0
    }

    fn tags(blocks: &[Value]) -> Vec<&str> {
        blocks
            .iter()
            .map(|block| block["_tag"].as_str().unwrap_or_default())
            .collect()
    }

    fn labels(blocks: &[Value]) -> Vec<&str> {
        blocks
            .iter()
            .filter_map(|block| block["label"].as_str())
            .collect()
    }

    fn chip_labels(chips: &Value) -> Vec<&str> {
        chips["options"]
            .as_array()
            .expect("options")
            .iter()
            .filter_map(|option| option["label"].as_str())
            .collect()
    }

    #[test]
    fn the_first_question_shows_its_lead_its_options_its_preview_a_note_and_next() {
        let shown = drawn(sketch(), json!({}), &[]);
        assert_eq!(
            tags(&shown),
            [
                "tabs", "text", "heading", "text", "picks", "text", "ask", "primary"
            ]
        );
        assert_eq!(shown[1]["value"], "intro");
        assert_eq!(shown[3]["value"], "how apps share");
        assert_eq!(shown[4]["picks"]["many"], false);
        assert_eq!(shown[4]["chosen"], json!(["a"]));
        assert_eq!(shown[5]["value"], "one at a time");
        assert_eq!(shown[7]["label"], "Next");
        assert_eq!(shown[7]["payload"], r#"{"chosen":"1"}"#);
    }

    #[test]
    fn the_row_has_a_chip_for_each_question_marked_once_answered_and_one_for_the_review() {
        let shown = drawn(sketch(), json!({}), &[("drop", r#""b""#)]);
        assert_eq!(
            chip_labels(&shown[0]),
            ["Layout", "✓ While dragging", "Also", "Review"]
        );
        assert_eq!(shown[0]["chosen"], "0");
        assert_eq!(shown[0]["sent"]["request"], "step");
    }

    #[test]
    fn a_remembered_step_shows_that_question_with_the_option_picked_and_back_and_next() {
        let shown = drawn(
            sketch(),
            json!({}),
            &[(STEP_KEY, r#""1""#), ("drop", r#""b""#)],
        );
        assert_eq!(shown[0]["chosen"], "1");
        let at = tags(&shown);
        assert_eq!(&at[at.len() - 2..], ["action", "primary"]);
        assert!(shown.iter().any(|block| block["value"] == "ghost"));
        assert!(!shown.iter().any(|block| block["value"] == "lights up"));
        assert_eq!(shown[shown.len() - 2]["label"], "Back");
        assert_eq!(shown[shown.len() - 2]["payload"], r#"{"chosen":"0"}"#);
        assert_eq!(shown[shown.len() - 1]["label"], "Next");
    }

    #[test]
    fn a_checklist_question_lists_its_options_and_the_last_one_leads_to_the_review() {
        let shown = drawn(sketch(), json!({}), &[(STEP_KEY, r#""2""#)]);
        assert_eq!(shown[2]["picks"]["options"][0]["description"], "does x");
        let last = &shown[shown.len() - 1];
        assert_eq!(last["label"], "Review");
        assert_eq!(last["payload"], r#"{"chosen":"review"}"#);
    }

    #[test]
    fn the_review_gives_each_pick_and_note_then_what_follows_the_last_question_then_back() {
        let note = note_key("drop");
        let shown = drawn(
            sketch(),
            json!({ "also": ["y"] }),
            &[
                (STEP_KEY, r#""review""#),
                ("drop", r#""b""#),
                (&note, r#""soft""#),
            ],
        );
        assert_eq!(shown[0]["chosen"], "review");
        assert_eq!(
            tags(&shown),
            [
                "tabs", "markdown", "markdown", "markdown", "text", "action", "text"
            ]
        );
        assert_eq!(shown[1]["value"], "**Layout**\n\nA");
        assert_eq!(shown[2]["value"], "**Drop**\n\nB\n\n> soft");
        assert_eq!(shown[3]["value"], "**Also**\n\nY");
        assert_eq!(shown[4]["value"], "that is all");
        assert_eq!(shown[5]["payload"], r#"{"chosen":"2"}"#);
        assert_eq!(shown[6]["value"], "closing");
    }

    #[test]
    fn what_closes_a_prototype_shows_on_the_review_and_on_no_question() {
        for step in ["0", "1", "2"] {
            let shown = drawn(sketch(), json!({}), &[(STEP_KEY, &format!("\"{step}\""))]);
            assert!(shown.iter().all(|block| block["value"] != "closing"));
        }
        let shown = drawn(sketch(), json!({}), &[(STEP_KEY, r#""review""#)]);
        assert_eq!(
            shown.last().map(|block| &block["value"]),
            Some(&json!("closing"))
        );
    }

    #[test]
    fn a_step_that_is_not_in_the_sketch_shows_the_first_question() {
        let shown = drawn(sketch(), json!({}), &[(STEP_KEY, r#""9""#)]);
        assert_eq!(shown[0]["chosen"], "0");
        assert!(is_step("2", &sketch()));
        assert!(is_step("review", &sketch()));
        assert!(!is_step("3", &sketch()));
        assert!(!is_step("later", &sketch()));
    }

    #[test]
    fn a_question_with_no_label_or_heading_is_named_by_its_state() {
        let shown = drawn(vec![tabs("only", None, ["x", "y"])], json!({}), &[]);
        assert_eq!(chip_labels(&shown[0]), ["only", "Review"]);
        assert_eq!(labels(&shown[1..]), ["Add a note…", "Review"]);
    }

    #[test]
    fn a_sketch_with_no_state_draws_as_it_always_did() {
        let blocks = vec![heading("Hi"), text("there")];
        let mut expected = blocks.clone();
        expected.push(text("closing"));
        assert_eq!(drawn(blocks, json!({}), &[]), expected);
    }

    fn remembered(keys: &[&str]) -> BTreeMap<String, String> {
        keys.iter()
            .map(|key| ((*key).to_owned(), r#""x""#.to_owned()))
            .collect()
    }

    #[test]
    fn the_questions_asked_and_answered_count_only_the_ones_picked() {
        assert_eq!(
            asking(&sketch(), &remembered(&["drop", STEP_KEY])),
            Asking {
                total: 3,
                answered: 1
            }
        );
        assert_eq!(
            asking(&[text("hi")], &remembered(&[])),
            Asking {
                total: 0,
                answered: 0
            }
        );
    }

    #[test]
    fn the_first_unanswered_question_is_where_the_sketch_opens_or_its_review_once_all_are_answered()
    {
        assert_eq!(first_unanswered(&sketch(), &remembered(&[])), "0");
        assert_eq!(first_unanswered(&sketch(), &remembered(&["layout"])), "1");
        assert_eq!(
            first_unanswered(&sketch(), &remembered(&["layout", "also"])),
            "1"
        );
        assert_eq!(
            first_unanswered(&sketch(), &remembered(&["layout", "drop", "also"])),
            "review"
        );
    }
}
