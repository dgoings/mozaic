use serde_json::Value;

use crate::limits::{MOST_PAYLOAD, MOST_STEP_REPLY, MOST_STEPS};
use crate::time::iso;

pub struct Heard<'a> {
    pub stream: &'a str,
    pub at: i64,
}

pub struct Context<'a> {
    pub fact: Option<&'a Value>,
    pub event: Option<Heard<'a>>,
    pub now: i64,
    pub workflow: &'a str,
    pub replies: &'a [String],
}

enum Part<'a> {
    Text(&'a str),
    Hole(&'a str),
}

enum Source {
    Now,
    EventStream,
    EventAt,
    WorkflowName,
    Step(usize),
    Fact(Vec<String>),
}

const KNOWN: &str = "{{fact.<path>}}, {{event.stream}}, {{event.at}}, {{now}}, {{workflow.name}}, and {{steps.<n>.reply}}";

fn parts(text: &str) -> Result<Vec<Part<'_>>, String> {
    let mut parts = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find("{{") {
        if open > 0 {
            parts.push(Part::Text(&rest[..open]));
        }
        let after = &rest[open + 2..];
        let close = after
            .find("}}")
            .ok_or_else(|| "a {{ has no closing }}".to_owned())?;
        parts.push(Part::Hole(after[..close].trim()));
        rest = &after[close + 2..];
    }
    if !rest.is_empty() {
        parts.push(Part::Text(rest));
    }
    Ok(parts)
}

fn source(name: &str) -> Result<Source, String> {
    match name {
        "now" => return Ok(Source::Now),
        "event.stream" => return Ok(Source::EventStream),
        "event.at" => return Ok(Source::EventAt),
        "workflow.name" => return Ok(Source::WorkflowName),
        _ => {}
    }
    if let Some(path) = name.strip_prefix("fact.")
        && !path.is_empty()
        && path.split('.').all(|segment| !segment.is_empty())
    {
        return Ok(Source::Fact(path.split('.').map(str::to_owned).collect()));
    }
    if let Some(number) = name
        .strip_prefix("steps.")
        .and_then(|rest| rest.strip_suffix(".reply"))
        .and_then(|number| number.parse::<usize>().ok())
        .filter(|number| (1..=MOST_STEPS).contains(number))
    {
        return Ok(Source::Step(number));
    }
    Err(format!(
        "{{{{{name}}}}} isn't a placeholder; the ones that work are {KNOWN}"
    ))
}

fn holes_are(text: &str, any: bool, test: impl Fn(&Source) -> bool) -> bool {
    parts(text).is_ok_and(|parts| {
        let mut holes = parts.iter().filter_map(|part| match part {
            Part::Hole(name) => Some(source(name).is_ok_and(|source| test(&source))),
            Part::Text(_) => None,
        });
        if any {
            holes.any(|held| held)
        } else {
            holes.all(|held| held)
        }
    })
}

pub fn mentions_reply(text: &str) -> bool {
    holes_are(text, true, |source| matches!(source, Source::Step(_)))
}

pub fn mentions_fact(text: &str) -> bool {
    holes_are(text, true, |source| matches!(source, Source::Fact(_)))
}

pub fn only_now(text: &str) -> bool {
    holes_are(text, false, |source| matches!(source, Source::Now))
}

pub fn check(text: &str) -> Result<(), String> {
    for part in parts(text)? {
        if let Part::Hole(name) = part {
            source(name)?;
        }
    }
    Ok(())
}

fn has_hole(text: &str) -> bool {
    text.contains("{{")
}

pub fn check_static(text: &str, what: &str) -> Result<(), String> {
    if has_hole(text) {
        return Err(format!("{what} can't hold a placeholder"));
    }
    Ok(())
}

pub fn check_args(args: &str) -> Result<(), String> {
    let value: Value = serde_json::from_str(args)
        .map_err(|error| format!("args must be JSON, such as {{}}: {error}"))?;
    check_value(&value)
}

fn check_value(value: &Value) -> Result<(), String> {
    match value {
        Value::String(text) => check(text),
        Value::Array(items) => items.iter().try_for_each(check_value),
        Value::Object(map) => map.values().try_for_each(check_value),
        _ => Ok(()),
    }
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

fn kebab(name: &str) -> String {
    let mut text = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() {
            text.push('-');
            text.extend(letter.to_lowercase());
        } else {
            text.push(letter);
        }
    }
    text
}

pub fn lookup<'a>(root: &'a Value, path: &[String]) -> Option<&'a Value> {
    let mut at = root;
    for segment in path {
        at = match at {
            Value::Object(map) => [segment.clone(), camel(segment), kebab(segment)]
                .iter()
                .find_map(|name| map.get(name))?,
            Value::Array(items) => items.get(segment.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    (!at.is_null()).then_some(at)
}

fn resolve(source: &Source, name: &str, context: &Context) -> Result<Value, String> {
    match source {
        Source::Now => Ok(Value::String(iso(context.now))),
        Source::WorkflowName => Ok(Value::String(context.workflow.to_owned())),
        Source::EventStream => context
            .event
            .as_ref()
            .map(|heard| Value::String(heard.stream.to_owned()))
            .ok_or_else(|| {
                "this run wasn't started by an event, so there is no event.stream".to_owned()
            }),
        Source::EventAt => context
            .event
            .as_ref()
            .map(|heard| Value::String(iso(heard.at)))
            .ok_or_else(|| {
                "this run wasn't started by an event, so there is no event.at".to_owned()
            }),
        Source::Step(number) => context
            .replies
            .get(number - 1)
            .map(|reply| Value::String(crate::clean::cut(reply, MOST_STEP_REPLY)))
            .ok_or_else(|| format!("step {number} has no reply yet")),
        Source::Fact(path) => {
            let fact = context.fact.ok_or_else(|| {
                format!("this run wasn't started by a fact, so {{{{{name}}}}} has nothing to read")
            })?;
            lookup(fact, path)
                .cloned()
                .ok_or_else(|| format!("the fact has no {}", path.join(".")))
        }
    }
}

fn as_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

pub fn render(text: &str, context: &Context) -> Result<String, String> {
    let mut rendered = String::new();
    for part in parts(text)? {
        match part {
            Part::Text(text) => rendered.push_str(text),
            Part::Hole(name) => {
                rendered.push_str(&as_text(&resolve(&source(name)?, name, context)?));
            }
        }
    }
    Ok(rendered)
}

fn lone(text: &str) -> Option<&str> {
    let inner = text.strip_prefix("{{")?.strip_suffix("}}")?;
    (!inner.contains("{{") && !inner.contains("}}")).then_some(inner.trim())
}

fn render_value(value: &Value, context: &Context) -> Result<Value, String> {
    match value {
        Value::String(text) => match lone(text) {
            Some(name) => resolve(&source(name)?, name, context),
            None => render(text, context).map(Value::String),
        },
        Value::Array(items) => items
            .iter()
            .map(|item| render_value(item, context))
            .collect::<Result<Vec<_>, _>>()
            .map(Value::Array),
        Value::Object(map) => map
            .iter()
            .map(|(key, item)| Ok((key.clone(), render_value(item, context)?)))
            .collect::<Result<serde_json::Map<_, _>, String>>()
            .map(Value::Object),
        other => Ok(other.clone()),
    }
}

pub fn render_args(args: &str, context: &Context) -> Result<String, String> {
    let value: Value = serde_json::from_str(args)
        .map_err(|error| format!("args must be JSON, such as {{}}: {error}"))?;
    let rendered = render_value(&value, context)?.to_string();
    if rendered.len() > MOST_PAYLOAD {
        return Err(format!(
            "the request would be over {} KB",
            MOST_PAYLOAD / 1024
        ));
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn context<'a>(fact: Option<&'a Value>, replies: &'a [String]) -> Context<'a> {
        Context {
            fact,
            event: Some(Heard {
                stream: "terminal:a",
                at: 1_796_986_800_000,
            }),
            now: 0,
            workflow: "Morning",
            replies,
        }
    }

    #[test]
    fn a_lone_placeholder_in_args_keeps_its_json_type() {
        let fact = json!({"exitCode": 2, "ok": false, "tags": ["a"], "name": "x"});
        let rendered = render_args(
            r#"{"code": "{{fact.exitCode}}", "ok": "{{fact.ok}}", "tags": "{{fact.tags}}", "n": 4}"#,
            &context(Some(&fact), &[]),
        )
        .unwrap();
        let value: Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(
            value,
            json!({"code": 2, "ok": false, "tags": ["a"], "n": 4})
        );
    }

    #[test]
    fn a_placeholder_inside_a_longer_string_becomes_its_text() {
        let fact = json!({"exit-code": 2, "name": "build"});
        let rendered = render_args(
            r#"{"text": "{{fact.name}} exited {{fact.exitCode}} at {{event.at}} for {{workflow.name}}"}"#,
            &context(Some(&fact), &[]),
        )
        .unwrap();
        let value: Value = serde_json::from_str(&rendered).unwrap();
        assert_eq!(
            value["text"],
            "build exited 2 at 2026-12-11T11:00:00Z for Morning"
        );
    }

    #[test]
    fn paths_accept_wit_names_and_camel_case_and_go_inside_records_and_lists() {
        let fact =
            json!({"exitCode": 2, "block-id": "b1", "run": {"took-ms": "9"}, "list": [{"a": 1}]});
        let here = context(Some(&fact), &[]);
        assert_eq!(render("{{fact.exit-code}}", &here).unwrap(), "2");
        assert_eq!(render("{{fact.blockId}}", &here).unwrap(), "b1");
        assert_eq!(render("{{fact.run.tookMs}}", &here).unwrap(), "9");
        assert_eq!(render("{{ fact.list.0.a }}", &here).unwrap(), "1");
    }

    #[test]
    fn a_path_the_fact_lacks_fails_instead_of_sending_nothing() {
        let fact = json!({"code": 1, "none": null});
        let here = context(Some(&fact), &[]);
        assert_eq!(
            render("x {{fact.exitCode}}", &here),
            Err("the fact has no exitCode".to_owned())
        );
        assert_eq!(
            render_args(r#"{"a": "{{fact.exitCode}}"}"#, &here),
            Err("the fact has no exitCode".to_owned())
        );
        assert_eq!(
            render("{{fact.none}}", &here),
            Err("the fact has no none".to_owned())
        );
        assert!(render("{{fact.code}}", &context(None, &[])).is_err());
        let no_event = Context {
            event: None,
            ..context(None, &[])
        };
        assert!(render("{{event.stream}}", &no_event).is_err());
    }

    #[test]
    fn a_later_step_reads_an_earlier_ones_reply_cut_to_4_kb() {
        let long = "y".repeat(5_000);
        let replies = vec![r#"{"_tag":"ok","value":"7"}"#.to_owned(), long];
        let here = context(None, &replies);
        assert_eq!(
            render("got {{steps.1.reply}}", &here).unwrap(),
            r#"got {"_tag":"ok","value":"7"}"#
        );
        assert_eq!(render("{{steps.2.reply}}", &here).unwrap().len(), 4_096);
        assert_eq!(
            render("{{steps.3.reply}}", &here),
            Err("step 3 has no reply yet".to_owned())
        );
    }

    #[test]
    fn a_workflow_is_checked_for_placeholders_it_cannot_fill() {
        assert!(check("{{now}} {{fact.a.b}} {{steps.5.reply}}").is_ok());
        assert!(
            check("{{steps.6.reply}}")
                .unwrap_err()
                .contains("isn't a placeholder")
        );
        assert!(check("{{who}}").is_err());
        assert!(check("{{fact.}}").is_err());
        assert_eq!(check("a {{ b"), Err("a {{ has no closing }}".to_owned()));
        assert!(check_args(r#"{"a": ["{{now}}", {"b": "{{nope}}"}]}"#).is_err());
        assert!(
            check_args("not json")
                .unwrap_err()
                .starts_with("args must be JSON")
        );
        assert!(check_args("{}").is_ok());
    }

    #[test]
    fn what_the_request_would_send_is_bounded() {
        let replies = vec!["z".repeat(4_096); 5];
        let args = r#"{"a":"{{steps.1.reply}}{{steps.2.reply}}{{steps.3.reply}}{{steps.4.reply}}{{steps.5.reply}}{{steps.1.reply}}{{steps.2.reply}}{{steps.3.reply}}{{steps.4.reply}}{{steps.5.reply}}{{steps.1.reply}}{{steps.2.reply}}{{steps.3.reply}}{{steps.4.reply}}{{steps.5.reply}}{{steps.1.reply}}"}"#;
        assert!(
            render_args(args, &context(None, &replies))
                .unwrap_err()
                .contains("over 64 KB")
        );
    }
}
