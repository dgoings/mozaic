use mozaic_catalog::Extension;

use crate::limits::{MOST_ID, MOST_NAME, MOST_STEPS, MOST_TEXT};
#[cfg(test)]
use crate::mozaic_workflows::ScheduleTrigger;
use crate::mozaic_workflows::{PACKAGE, RequestStep, SignalStep, Step, Trigger, Workflow};
use crate::template;

pub fn cut(text: &str, most: usize) -> String {
    if text.len() <= most {
        return text.to_owned();
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

pub fn id(given: &str) -> Result<Option<String>, String> {
    let given = given.trim();
    if given.is_empty() {
        return Ok(None);
    }
    if given.len() > MOST_ID
        || !given
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || letter == '-' || letter == '_')
    {
        return Err(format!(
            "an id has at most {MOST_ID} letters, digits, - and _"
        ));
    }
    Ok(Some(given.to_owned()))
}

fn name(given: &str) -> Result<String, String> {
    let name = given.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err("give the workflow a name in a few words".to_owned());
    }
    if name.chars().count() > MOST_NAME {
        return Err(format!("a name has at most {MOST_NAME} characters"));
    }
    Ok(name.to_owned())
}

fn text(given: &str, what: &str) -> Result<(), String> {
    if given.len() > MOST_TEXT {
        return Err(format!("{what} is over {MOST_TEXT} characters"));
    }
    template::check(given).map_err(|reason| format!("{what}: {reason}"))
}

pub fn offers(installed: &[Extension], request: &str) -> bool {
    request.split_once('/').is_some_and(|(package, name)| {
        installed.iter().any(|extension| {
            extension.pkg == package
                && extension
                    .requests
                    .iter()
                    .any(|offered| offered.name == name)
        })
    })
}

const KEPT_REPLIES: [&str; 2] = [PACKAGE, mozaic_attention::PACKAGE];

fn package_of(request: &str) -> &str {
    request
        .split_once('/')
        .map_or(request, |(package, _)| package)
}

pub fn sendable(request: &str) -> Result<(), String> {
    let request = request.trim();
    if package_of(request) == PACKAGE && request != format!("{PACKAGE}/run-now") {
        return Err(format!(
            "a workflow can run another with {PACKAGE}/run-now, but only you can save, switch, remove, restore or import one, so it can't send {request}"
        ));
    }
    Ok(())
}

pub fn kept_reply(request: &str, reply: &str) -> String {
    if KEPT_REPLIES.contains(&package_of(request.trim())) {
        return reply.to_owned();
    }
    format!("answered {} bytes, not kept", reply.len())
}

fn request_step(step: &RequestStep, number: usize, installed: &[Extension]) -> Result<(), String> {
    let at = format!("Step {number}");
    if step.r#stream.trim().is_empty() {
        return Err(format!("{at} needs a stream to send its request to"));
    }
    text(&step.r#stream, &format!("{at}'s stream"))?;
    template::check_static(&step.r#type, &format!("{at}'s request type"))?;
    sendable(&step.r#type).map_err(|reason| format!("{at}: {reason}"))?;
    if !offers(installed, step.r#type.trim()) {
        return Err(format!(
            "{at} sends {}, which no installed extension offers; ask the catalog's installed query for the requests there are, written as mozaic:<extension>/<request>",
            step.r#type
        ));
    }
    if step.args.len() > MOST_TEXT {
        return Err(format!("{at}'s args are over {MOST_TEXT} characters"));
    }
    template::check_args(&step.args).map_err(|reason| format!("{at}: {reason}"))
}

fn signal_step(step: &SignalStep, number: usize) -> Result<(), String> {
    if step.title.trim().is_empty() {
        return Err(format!("Step {number} needs a title for its signal"));
    }
    text(&step.title, &format!("Step {number}'s title"))
}

pub fn has_request(workflow: &Workflow) -> bool {
    workflow
        .steps
        .iter()
        .any(|step| matches!(step, Step::Request(_)))
}

pub fn workflow(given: Workflow, installed: &[Extension]) -> Result<Workflow, String> {
    let name = name(&given.name)?;
    if !matches!(given.when, Trigger::Manual) {
        return Err(
            "A workflow can only be started by hand for now: schedule and fact triggers aren't available yet, so use the manual trigger and Run now"
                .to_owned(),
        );
    }
    if given.steps.is_empty() {
        return Err("A workflow needs at least one step".to_owned());
    }
    if given.steps.len() > MOST_STEPS {
        return Err(format!("A workflow has at most {MOST_STEPS} steps"));
    }
    for (at, step) in given.steps.iter().enumerate() {
        match step {
            Step::Prompt(_) => {
                return Err(format!(
                    "Step {} prompts an agent, which isn't available yet; use a request or signal step",
                    at + 1
                ));
            }
            Step::Request(step) => request_step(step, at + 1, installed)?,
            Step::Signal(step) => signal_step(step, at + 1)?,
        }
    }
    let steps = given
        .steps
        .into_iter()
        .map(|step| match step {
            Step::Request(mut step) => {
                step.r#type = step.r#type.trim().to_owned();
                step.r#stream = step.r#stream.trim().to_owned();
                Step::Request(step)
            }
            other => other,
        })
        .collect();
    Ok(Workflow {
        name,
        steps,
        ..given
    })
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn installed() -> Vec<Extension> {
        let extension = |pkg: &str, requests: Value| {
            serde_json::from_value(json!({
                "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
                "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [],
                "requests": requests, "queries": [], "hears": [], "settings": false,
                "apps": [], "scratches": [], "tools": [], "uses": [], "icon": null, "color": null
            }))
            .unwrap()
        };
        vec![
            extension("mozaic:todo", json!([{"name": "add", "doc": null}])),
            extension("mozaic:git", json!([])),
        ]
    }

    fn workflow_of(when: Value, steps: Value) -> Workflow {
        serde_json::from_value(json!({
            "id": "w", "name": "Morning", "version": 1, "when": when, "steps": steps, "on": false
        }))
        .unwrap()
    }

    fn manual_workflow() -> Workflow {
        manual(json!([signal()]))
    }

    fn manual(steps: Value) -> Workflow {
        workflow_of(json!({"_tag": "manual"}), steps)
    }

    fn signal() -> Value {
        json!({"_tag": "signal", "severity": "info", "title": "Done at {{now}}"})
    }

    fn request(type_: &str, args: &str) -> Value {
        json!({"_tag": "request", "stream": "mozaic:todo", "type": type_, "args": args})
    }

    #[test]
    fn a_manual_workflow_of_a_request_and_a_signal_is_accepted() {
        let saved = workflow(
            manual(json!([
                request("mozaic:todo/add", r#"{"text": "{{now}}"}"#),
                signal()
            ])),
            &installed(),
        )
        .unwrap();
        assert_eq!(saved.steps.len(), 2);
    }

    #[test]
    fn what_cannot_run_yet_is_refused_in_a_plain_sentence() {
        let refused = |when: Value, steps: Value| {
            workflow(workflow_of(when, steps), &installed()).unwrap_err()
        };
        let manual = json!({"_tag": "manual"});
        let mut scheduled = manual_workflow();
        scheduled.when = Trigger::Schedule {
            value: ScheduleTrigger::Every { value: 30 },
        };
        assert!(
            workflow(scheduled, &installed())
                .unwrap_err()
                .contains("by hand")
        );
        assert!(
            refused(
                json!({"_tag": "fact", "type": "x", "conditions": []}),
                json!([signal()])
            )
            .contains("by hand")
        );
        assert!(
            refused(
                manual.clone(),
                json!([{"_tag": "prompt", "text": "x", "folder": "/", "provider": null}])
            )
            .contains("prompts an agent")
        );
        assert!(refused(manual.clone(), json!([])).contains("at least one"));
        assert!(
            refused(
                manual,
                json!([signal(), signal(), signal(), signal(), signal(), signal()])
            )
            .contains("at most 5")
        );
    }

    #[test]
    fn a_request_must_be_one_an_installed_extension_offers() {
        let refused = |type_: &str| {
            workflow(manual(json!([request(type_, "{}")])), &installed()).unwrap_err()
        };
        assert!(refused("mozaic:todo/nothing").contains("no installed extension offers"));
        assert!(refused("mozaic:git/add").contains("no installed extension offers"));
        assert!(refused("mozaic:missing/add").contains("no installed extension offers"));
        assert!(refused("add").contains("no installed extension offers"));
        assert!(refused("mozaic:todo/{{fact.x}}").contains("can't hold a placeholder"));
    }

    #[test]
    fn a_workflow_may_run_a_workflow_but_not_switch_save_or_remove_one() {
        assert!(sendable("mozaic:workflows/run-now").is_ok());
        assert!(sendable("mozaic:todo/add").is_ok());
        for request in [
            "mozaic:workflows/switch",
            "mozaic:workflows/save",
            "mozaic:workflows/remove",
            "mozaic:workflows/restore",
            "mozaic:workflows/import",
        ] {
            assert!(sendable(request).unwrap_err().contains("only you can"));
        }
        let switching = request("mozaic:workflows/switch", r#"{"id":"w","on":true}"#);
        assert!(
            workflow(manual(json!([switching])), &installed())
                .unwrap_err()
                .contains("only you can")
        );
    }

    #[test]
    fn only_replies_from_workflows_and_the_inbox_are_kept_in_a_run() {
        assert_eq!(kept_reply("mozaic:attention/raise", "{}"), "{}");
        assert_eq!(kept_reply("mozaic:workflows/run-now", "\"r1\""), "\"r1\"");
        assert_eq!(
            kept_reply("mozaic:memory/recall", "my private note"),
            "answered 15 bytes, not kept"
        );
    }

    #[test]
    fn args_and_templates_are_checked_when_saved() {
        let refused = |steps: Value| workflow(manual(steps), &installed()).unwrap_err();
        assert!(refused(json!([request("mozaic:todo/add", "not json")])).contains("must be JSON"));
        assert!(
            refused(json!([request("mozaic:todo/add", r#"{"a":"{{nope}}"}"#)]))
                .contains("isn't a placeholder")
        );
        assert!(
            refused(json!([{"_tag": "signal", "severity": "warn", "title": "  "}]))
                .contains("needs a title")
        );
    }

    #[test]
    fn ids_names_and_lengths_are_bounded() {
        assert_eq!(id("  ").unwrap(), None);
        assert_eq!(
            id("morning-brief_2").unwrap().as_deref(),
            Some("morning-brief_2")
        );
        assert!(id("../x").is_err());
        assert!(id("a b").is_err());
        assert!(id(&"a".repeat(65)).is_err());
        let mut long = manual(json!([signal()]));
        long.name = "n".repeat(81);
        assert!(
            workflow(long, &installed())
                .unwrap_err()
                .contains("at most 80")
        );
        assert_eq!(cut("héllo", 2), "h");
    }
}
