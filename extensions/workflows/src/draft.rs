use serde_json::Value;

use crate::limits::MOST_STEPS;
use crate::mozaic_workflows::{Draft, DraftStep, Step, StepKind, Trigger, WhenKind, Workflow};

const REQUESTS: &str = "interface requests";

pub fn of(workflow: &Workflow) -> Draft {
    Draft {
        when: match workflow.when {
            Trigger::Manual => WhenKind::Manual,
            Trigger::Schedule { .. } => WhenKind::Schedule,
            Trigger::Fact(_) => WhenKind::Event,
        },
        steps: workflow
            .steps
            .iter()
            .map(|step| match step {
                Step::Prompt(_) => bare(StepKind::Prompt),
                Step::Request(step) => DraftStep {
                    kind: StepKind::Request,
                    request: Some(step.r#type.clone()),
                    args: None,
                },
                Step::Signal(_) => bare(StepKind::Signal),
            })
            .collect(),
    }
}

pub fn bare(kind: StepKind) -> DraftStep {
    DraftStep {
        kind,
        request: None,
        args: None,
    }
}

pub fn fresh() -> Draft {
    Draft {
        when: WhenKind::Manual,
        steps: Vec::new(),
    }
}

pub fn with_when(draft: &Draft, when: WhenKind) -> Draft {
    Draft {
        when,
        steps: draft.steps.clone(),
    }
}

pub fn with_step(draft: &Draft, step: DraftStep) -> Result<Draft, String> {
    if draft.steps.len() >= MOST_STEPS {
        return Err(format!("A workflow has at most {MOST_STEPS} steps"));
    }
    let mut steps = draft.steps.clone();
    steps.push(step);
    Ok(Draft {
        when: draft.when,
        steps,
    })
}

pub fn without_last(draft: &Draft) -> Result<Draft, String> {
    if draft.steps.is_empty() {
        return Err("There is no step to remove".to_owned());
    }
    let mut steps = draft.steps.clone();
    steps.pop();
    Ok(Draft {
        when: draft.when,
        steps,
    })
}

fn camel(name: &str) -> String {
    let mut parts = name.split('-');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |key, part| {
        let mut letters = part.chars();
        letters.next().map_or(key.clone(), |initial| {
            format!("{key}{}{}", initial.to_uppercase(), letters.as_str())
        })
    })
}

fn body_of<'a>(text: &'a str, from: &str) -> Option<&'a str> {
    let start = text.find(from)?;
    let open = start + text[start..].find('{')?;
    let mut depth = 0usize;
    for (at, letter) in text[open..].char_indices() {
        match letter {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&text[open + 1..open + at]);
                }
            }
            _ => {}
        }
    }
    None
}

fn parameters_of(body: &str, request: &str) -> Option<Vec<(String, String)>> {
    let head = format!("{request}: func(");
    let mut from = 0;
    let open = loop {
        let at = from + body[from..].find(&head)?;
        let before = body[..at].chars().next_back();
        if before.is_none_or(|letter| letter.is_whitespace()) {
            break at + head.len();
        }
        from = at + head.len();
    };
    let mut depth = 1usize;
    let mut close = None;
    for (at, letter) in body[open..].char_indices() {
        match letter {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + at);
                    break;
                }
            }
            _ => {}
        }
    }
    let inner = &body[open..close?];
    let mut parts = Vec::new();
    let (mut angle, mut start) = (0usize, 0usize);
    for (at, letter) in inner.char_indices() {
        match letter {
            '<' | '(' => angle += 1,
            '>' | ')' => angle = angle.saturating_sub(1),
            ',' if angle == 0 => {
                parts.push(&inner[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);
    Some(
        parts
            .into_iter()
            .filter_map(|part| {
                let (name, kind) = part.trim().split_once(':')?;
                let name = name.trim().trim_start_matches('%');
                (!name.is_empty()).then(|| (name.to_owned(), kind.trim().to_owned()))
            })
            .collect(),
    )
}

fn sample(kind: &str) -> Value {
    match kind {
        "string" => Value::String(String::new()),
        "bool" => Value::Bool(false),
        "u8" | "u16" | "u32" | "u64" | "s8" | "s16" | "s32" | "s64" | "f32" | "f64" => 0.into(),
        other if other.starts_with("list<") => Value::Array(Vec::new()),
        _ => Value::Null,
    }
}

pub fn sample_args(wit: &str, request: &str) -> Option<String> {
    let body = body_of(wit, REQUESTS)?;
    let parameters = parameters_of(body, request)?;
    if parameters.is_empty() {
        return Some("{}".to_owned());
    }
    let lines: Vec<String> = parameters
        .iter()
        .map(|(name, kind)| {
            let key = serde_json::to_string(&camel(name)).unwrap_or_default();
            format!("  {key}: {}", sample(kind))
        })
        .collect();
    Some(format!("{{\n{}\n}}", lines.join(",\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIT: &str = r#"
package mozaic:todo@0.1.0;

interface queries {
  /// Every todo.
  add: func() -> list<string>;
}

interface requests {
  /// Adds a todo.
  add: func(text: string, repo: option<string>, catch-up: option<u32>, how-many: u32) -> result<string, string>;
  /// Marks done.
  done: func(
    id: string,
    tags: list<string>,
    urgent: bool,
    spec: record-of-something,
  ) -> result<_, string>;
  /// Nothing to say.
  clear: func() -> result<_, string>;
  readd: func(text: string) -> result<_, string>;
}
"#;

    #[test]
    fn the_args_start_with_each_parameters_name_as_the_payload_writes_it() {
        let sample = sample_args(WIT, "add").unwrap();
        let value: Value = serde_json::from_str(&sample).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"text": "", "repo": null, "catchUp": null, "howMany": 0})
        );
        assert!(sample.starts_with("{\n  \"text\": \"\""), "{sample}");
    }

    #[test]
    fn parameters_over_several_lines_get_a_value_of_their_kind() {
        let value: Value = serde_json::from_str(&sample_args(WIT, "done").unwrap()).unwrap();
        assert_eq!(
            value,
            serde_json::json!({"id": "", "tags": [], "urgent": false, "spec": null})
        );
    }

    #[test]
    fn a_request_with_no_parameters_starts_with_nothing_and_an_unknown_one_with_no_sample() {
        assert_eq!(sample_args(WIT, "clear").as_deref(), Some("{}"));
        assert_eq!(sample_args(WIT, "gone"), None);
        assert_eq!(sample_args("package x@0.1.0;", "add"), None);
    }

    #[test]
    fn a_query_or_another_request_of_a_longer_name_is_not_mistaken_for_the_request() {
        let wit = "interface queries {\n  add: func(wrong: string) -> string;\n}\ninterface requests {\n  readd: func(text: string) -> result<_, string>;\n  add: func(text: string) -> result<_, string>;\n}";
        let value: Value = serde_json::from_str(&sample_args(wit, "add").unwrap()).unwrap();
        assert_eq!(value, serde_json::json!({"text": ""}));
    }

    #[test]
    fn a_draft_can_have_up_to_five_steps_and_changes_leave_the_one_before_alone() {
        let first = fresh();
        assert_eq!(first.steps.len(), 0);
        let mut draft = first.clone();
        for _ in 0..MOST_STEPS {
            draft = with_step(&draft, bare(StepKind::Signal)).unwrap();
        }
        assert_eq!(draft.steps.len(), MOST_STEPS);
        assert!(with_step(&draft, bare(StepKind::Signal)).is_err());
        assert_eq!(first.steps.len(), 0);
        let shorter = without_last(&draft).unwrap();
        assert_eq!(shorter.steps.len(), MOST_STEPS - 1);
        assert!(without_last(&first).is_err());
        assert_eq!(with_when(&first, WhenKind::Event).when, WhenKind::Event);
    }
}
