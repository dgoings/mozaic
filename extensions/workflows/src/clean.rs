use mozaic_catalog::Extension;

use crate::limits::{
    MOST_CONDITION, MOST_CONDITIONS, MOST_FOLDER, MOST_ID, MOST_NAME, MOST_PATH, MOST_STEPS,
    MOST_TEXT,
};
use crate::mozaic_workflows::{
    PACKAGE, PromptStep, RequestStep, ScheduleTrigger, SignalStep, Step, Trigger, Workflow,
};
use crate::template;
use crate::triggers::{self, Curated};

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

pub fn package_of(request: &str) -> &str {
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
    if template::mentions_reply(&step.title) {
        return Err(format!(
            "Step {number}'s title can't hold {{{{steps.<n>.reply}}}}, since a title is kept in a fact; say what happened in words"
        ));
    }
    text(&step.title, &format!("Step {number}'s title"))
}

fn prompt_step(step: &PromptStep, number: usize) -> Result<(), String> {
    let at = format!("Step {number}");
    if step.text.trim().is_empty() {
        return Err(format!("{at} needs the words to prompt the agent with"));
    }
    text(&step.text, &format!("{at}'s prompt"))?;
    let folder = step.folder.trim();
    if folder.is_empty() || !folder.starts_with('/') || folder.len() > MOST_FOLDER {
        return Err(format!(
            "{at} needs the folder its terminal works in, as a full path such as /Users/you/project"
        ));
    }
    template::check_static(folder, &format!("{at}'s folder"))?;
    if let Some(provider) = &step.provider {
        let provider = provider.trim();
        if provider.is_empty()
            || provider.len() > MOST_ID
            || provider.chars().any(char::is_whitespace)
        {
            return Err(format!(
                "{at}'s provider is the id of one agent provider, such as claude; leave it out to keep the terminal's own"
            ));
        }
        template::check_static(provider, &format!("{at}'s provider"))?;
    }
    Ok(())
}

pub fn has_request(workflow: &Workflow) -> bool {
    workflow
        .steps
        .iter()
        .any(|step| matches!(step, Step::Request(_)))
        || !matches!(workflow.when, Trigger::Manual)
}

const UNATTENDED: [&str; 5] = [
    "mozaic:todo/add",
    "mozaic:attention/raise",
    "mozaic:file/append",
    "mozaic:memory/remember",
    "mozaic:workflows/run-now",
];

pub fn unattended_list() -> String {
    UNATTENDED.join(", ")
}

const APPEND: &str = "mozaic:file/append";
const REMEMBER: &str = "mozaic:memory/remember";

fn appendable(path: &str) -> bool {
    path.starts_with('/')
        && template::only_now(path)
        && !path.split('/').any(|part| part.starts_with('.'))
}

fn unattended_args(step: &RequestStep, number: usize) -> Result<(), String> {
    let kind = step.r#type.trim();
    if kind == APPEND {
        let args: serde_json::Value = serde_json::from_str(&step.args)
            .map_err(|error| format!("Step {number}'s args must be JSON: {error}"))?;
        let path = args
            .get("path")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        if !appendable(path) {
            return Err(format!(
                "Step {number} appends to {path}; a schedule or a fact can only append to a full path you write out, with {{{{now}}}} at most, and not to a hidden file or folder such as ~/.zshrc or .git"
            ));
        }
    }
    if kind == REMEMBER && template::mentions_fact(&step.args) {
        return Err(format!(
            "Step {number} remembers text from {{{{fact.<path>}}}}; a schedule or a fact can only remember your own words, since agents read memories later"
        ));
    }
    Ok(())
}

pub fn allowed_unattended(request: &str) -> bool {
    UNATTENDED.contains(&request.trim())
}

pub fn unattended_refusal(number: usize, request: &str) -> String {
    format!(
        "Step {number} sends {}, which only Run now can start: a schedule or a fact can only start a workflow whose requests are {}",
        request.trim(),
        unattended_list()
    )
}

pub fn unattended(workflow: &Workflow) -> Result<(), String> {
    for (at, step) in workflow.steps.iter().enumerate() {
        let Step::Request(step) = step else {
            continue;
        };
        if !allowed_unattended(&step.r#type) {
            return Err(unattended_refusal(at + 1, &step.r#type));
        }
        unattended_args(step, at + 1)?;
    }
    Ok(())
}

pub fn prompt_steps(workflow: &Workflow) -> usize {
    workflow
        .steps
        .iter()
        .filter(|step| matches!(step, Step::Prompt(_)))
        .count()
}

fn produces(step: &Step) -> Vec<&str> {
    match step {
        Step::Request(step) => vec![package_of(step.r#type.trim())],
        Step::Signal(_) => vec![mozaic_attention::PACKAGE],
        Step::Prompt(_) => vec![mozaic_agent::PACKAGE, mozaic_terminal::PACKAGE],
    }
}

fn trigger_condition(
    curated: &Curated,
    condition: &crate::mozaic_workflows::Condition,
) -> Result<(), String> {
    let path = condition.path.trim();
    if path.is_empty()
        || path.len() > MOST_PATH
        || path.split('.').any(str::is_empty)
        || !triggers::names_field(curated, path)
    {
        let fields = curated.fields.join(", ");
        return Err(format!(
            "{path} isn't a field of {}; a condition can test stream or {fields}",
            curated.kind()
        ));
    }
    if condition.value.len() > MOST_CONDITION {
        return Err(format!(
            "a condition's value is over {MOST_CONDITION} characters"
        ));
    }
    Ok(())
}

fn schedule(rule: &ScheduleTrigger) -> Result<(), String> {
    match rule {
        ScheduleTrigger::Daily(value) => {
            let valid = value.time.len() == 5
                && value.time.split_once(':').is_some_and(|(hour, minute)| {
                    hour.parse::<u32>().is_ok_and(|hour| hour < 24)
                        && minute.parse::<u32>().is_ok_and(|minute| minute < 60)
                });
            if valid {
                Ok(())
            } else {
                Err("a daily schedule's time is HH:MM, such as 07:00".to_owned())
            }
        }
        ScheduleTrigger::Every { value } => {
            if (5..=10_080).contains(value) {
                Ok(())
            } else {
                Err("an every schedule runs every 5 to 10080 minutes".to_owned())
            }
        }
    }
}

fn trigger(given: &Workflow, installed: &[Extension]) -> Result<Trigger, String> {
    match &given.when {
        Trigger::Manual => Ok(Trigger::Manual),
        Trigger::Schedule { value } => {
            schedule(value)?;
            if !offers(installed, "mozaic:schedules/set") {
                return Err(
                    "no installed extension offers Schedules, so a schedule trigger can't be saved"
                        .to_owned(),
                );
            }
            Ok(given.when.clone())
        }
        Trigger::Fact(fact) => {
            let kind = fact.r#type.trim();
            let curated = triggers::find(kind).ok_or_else(|| {
                format!(
                    "{kind} isn't a fact a workflow can start from; read the triggers tool for the list"
                )
            })?;
            if !triggers::offered(installed, curated) {
                return Err(format!(
                    "no installed extension records {kind}, so a workflow can't start from it"
                ));
            }
            if fact.conditions.len() > MOST_CONDITIONS {
                return Err(format!(
                    "a trigger has at most {MOST_CONDITIONS} conditions"
                ));
            }
            for condition in &fact.conditions {
                trigger_condition(curated, condition)?;
            }
            if let Some(at) = given
                .steps
                .iter()
                .position(|step| produces(step).contains(&curated.package))
            {
                return Err(format!(
                    "Step {} records facts of {}, the kind that starts this workflow, so it would start itself; start from another fact or use a schedule",
                    at + 1,
                    curated.package
                ));
            }
            Ok(Trigger::Fact(crate::mozaic_workflows::FactTrigger {
                r#type: kind.to_owned(),
                conditions: fact
                    .conditions
                    .iter()
                    .map(|condition| crate::mozaic_workflows::Condition {
                        path: condition.path.trim().to_owned(),
                        ..condition.clone()
                    })
                    .collect(),
            }))
        }
    }
}

pub fn workflow(given: Workflow, installed: &[Extension]) -> Result<Workflow, String> {
    let name = name(&given.name)?;
    if given.steps.is_empty() {
        return Err("A workflow needs at least one step".to_owned());
    }
    if given.steps.len() > MOST_STEPS {
        return Err(format!("A workflow has at most {MOST_STEPS} steps"));
    }
    for (at, step) in given.steps.iter().enumerate() {
        match step {
            Step::Prompt(step) => prompt_step(step, at + 1)?,
            Step::Request(step) => request_step(step, at + 1, installed)?,
            Step::Signal(step) => signal_step(step, at + 1)?,
        }
    }
    let when = trigger(&given, installed)?;
    let steps = given
        .steps
        .into_iter()
        .map(|step| match step {
            Step::Request(mut step) => {
                step.r#type = step.r#type.trim().to_owned();
                step.r#stream = step.r#stream.trim().to_owned();
                Step::Request(step)
            }
            Step::Prompt(mut step) => {
                step.folder = step.folder.trim().to_owned();
                step.provider = step.provider.map(|provider| provider.trim().to_owned());
                Step::Prompt(step)
            }
            other => other,
        })
        .collect();
    let saved = Workflow {
        name,
        when,
        steps,
        ..given
    };
    if !matches!(saved.when, Trigger::Manual) {
        unattended(&saved)?;
    }
    Ok(saved)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn installed() -> Vec<Extension> {
        let extension = |pkg: &str, requests: Value, facts: Value| {
            serde_json::from_value(json!({
                "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
                "replacesShipped": false, "folder": "/x", "reactor": true, "facts": facts,
                "requests": requests, "queries": [], "hears": [], "settings": false,
                "apps": [], "scratches": [], "tools": [], "uses": [], "icon": null, "color": null
            }))
            .unwrap()
        };
        let named = |names: &[&str]| -> Value {
            names
                .iter()
                .map(|name| json!({"name": name, "doc": null}))
                .collect()
        };
        vec![
            extension(
                "mozaic:todo",
                named(&["add"]),
                named(&["todo-added", "todo-done"]),
            ),
            extension("mozaic:git", named(&[]), named(&["branch-changed"])),
            extension(
                "mozaic:terminal",
                named(&["run"]),
                named(&["block-finished"]),
            ),
            extension("mozaic:schedules", named(&["set", "remove"]), named(&[])),
            extension(
                "mozaic:attention",
                named(&["raise"]),
                named(&["signal-raised"]),
            ),
            extension("mozaic:agent", named(&[]), named(&["turn-finished"])),
        ]
    }

    fn workflow_of(when: Value, steps: Value) -> Workflow {
        serde_json::from_value(json!({
            "id": "w", "name": "Morning", "version": 1, "when": when, "steps": steps, "on": false
        }))
        .unwrap()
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

    fn on_fact(kind: &str, conditions: Value) -> Value {
        json!({"_tag": "fact", "type": kind, "conditions": conditions})
    }

    fn weekdays() -> Value {
        json!({"_tag": "schedule", "value": {"_tag": "daily", "time": "07:00", "days": ["monday"]}})
    }

    fn prompt(text: &str) -> Value {
        json!({"_tag": "prompt", "text": text, "folder": "/work/app", "provider": null})
    }

    #[test]
    fn a_schedule_or_fact_trigger_is_saved_with_requests_that_only_add_or_note_things() {
        let add = request("mozaic:todo/add", r#"{"text":"x"}"#);
        let saved = workflow(
            workflow_of(
                weekdays(),
                json!([add.clone(), prompt("Triage {{now}}"), signal()]),
            ),
            &installed(),
        )
        .unwrap();
        assert!(matches!(saved.when, Trigger::Schedule { .. }));
        let failing = json!([{"path": "exitCode", "op": "notEquals", "value": "0"}]);
        let saved = workflow(
            workflow_of(
                on_fact("mozaic:terminal/block-finished", failing),
                json!([add]),
            ),
            &installed(),
        )
        .unwrap();
        assert!(matches!(saved.when, Trigger::Fact(_)));
    }

    #[test]
    fn a_request_off_the_allow_list_keeps_the_workflow_to_run_now_and_names_the_step() {
        let run = request("mozaic:terminal/run", r#"{"command":"ls"}"#);
        for when in [weekdays(), on_fact("mozaic:todo/todo-done", json!([]))] {
            let refused = workflow(
                workflow_of(when, json!([signal(), run.clone()])),
                &installed(),
            )
            .unwrap_err();
            assert!(
                refused.contains("Step 2 sends mozaic:terminal/run"),
                "{refused}"
            );
            assert!(refused.contains("only Run now"), "{refused}");
        }
        assert!(workflow(manual(json!([run])), &installed()).is_ok());
    }

    #[test]
    fn a_trigger_must_be_well_formed_offered_and_not_one_the_workflows_own_steps_cause() {
        let refused = |when: Value, steps: Value| {
            workflow(workflow_of(when, steps), &installed()).unwrap_err()
        };
        let add = || json!([request("mozaic:todo/add", "{}")]);
        assert!(
            refused(on_fact("mozaic:terminal/block-started", json!([])), add())
                .contains("isn't a fact")
        );
        assert!(
            refused(
                on_fact("mozaic:workbook-board/task-moved", json!([])),
                add()
            )
            .contains("no installed extension records")
        );
        let condition = |path: &str| json!({"path": path, "op": "equals", "value": "x"});
        let four = json!([
            condition("stream"),
            condition("stream"),
            condition("stream"),
            condition("stream")
        ]);
        assert!(refused(on_fact("mozaic:todo/todo-done", four), add()).contains("at most 3"));
        assert!(
            refused(
                on_fact("mozaic:todo/todo-done", json!([condition("nope")])),
                add()
            )
            .contains("isn't a field")
        );
        assert!(
            refused(
                on_fact("mozaic:todo/todo-done", json!([condition("a..b")])),
                add()
            )
            .contains("isn't a field")
        );
        let loops = refused(on_fact("mozaic:todo/todo-added", json!([])), add());
        assert!(loops.contains("start itself"), "{loops}");
        assert!(
            refused(
                on_fact("mozaic:attention/signal-raised", json!([])),
                json!([signal()])
            )
            .contains("start itself")
        );
        assert!(
            refused(
                on_fact("mozaic:agent/turn-finished", json!([])),
                json!([prompt("x")])
            )
            .contains("start itself")
        );
        let late =
            json!({"_tag": "schedule", "value": {"_tag": "daily", "time": "25:00", "days": []}});
        assert!(refused(late, add()).contains("HH:MM"));
        let often = json!({"_tag": "schedule", "value": {"_tag": "every", "value": 2}});
        assert!(refused(often, add()).contains("5 to 10080"));
    }

    #[test]
    fn unattended_appends_and_memories_keep_to_your_own_paths_and_words() {
        let mut offered = installed();
        offered.push(
            serde_json::from_value(json!({
                "pkg": "mozaic:file", "version": "0.1.0", "description": null, "source": "shipped",
                "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [],
                "requests": [{"name": "append", "doc": null}], "queries": [], "hears": [],
                "settings": false, "apps": [], "scratches": [], "tools": [], "uses": [],
                "icon": null, "color": null
            }))
            .unwrap(),
        );
        offered.push(
            serde_json::from_value(json!({
                "pkg": "mozaic:memory", "version": "0.1.0", "description": null, "source": "shipped",
                "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [],
                "requests": [{"name": "remember", "doc": null}], "queries": [], "hears": [],
                "settings": false, "apps": [], "scratches": [], "tools": [], "uses": [],
                "icon": null, "color": null
            }))
            .unwrap(),
        );
        let append = |path: &str| {
            let args = json!({"path": path, "text": "{{fact.todo.text}}"}).to_string();
            request("mozaic:file/append", &args)
        };
        let saved = |step: Value| workflow(workflow_of(weekdays(), json!([step])), &offered);
        assert!(saved(append("/Users/me/Notes/log-{{now}}.md")).is_ok());
        for path in [
            "/Users/me/.zshrc",
            "/Users/me/app/.git/hooks/post-commit",
            "/Users/me/Notes/../.ssh/config",
            "{{fact.todo.text}}",
            "/Users/me/{{fact.todo.text}}",
            "notes.md",
        ] {
            let refused = saved(append(path)).unwrap_err();
            assert!(refused.contains("Step 1 appends"), "{path}: {refused}");
        }
        assert!(workflow(manual(json!([append("/Users/me/.zshrc")])), &offered).is_ok());
        let remember = |text: &str| {
            let args = json!({"title": "Daily", "text": text, "tags": [], "scope": "general"});
            request("mozaic:memory/remember", &args.to_string())
        };
        assert!(saved(remember("Checked in at {{now}}")).is_ok());
        let refused = saved(remember("{{fact.todo.text}}")).unwrap_err();
        assert!(refused.contains("your own words"), "{refused}");
    }

    #[test]
    fn a_schedule_needs_schedules_installed() {
        let without: Vec<Extension> = installed()
            .into_iter()
            .filter(|extension| extension.pkg != "mozaic:schedules")
            .collect();
        let refused = workflow(
            workflow_of(weekdays(), json!([request("mozaic:todo/add", "{}")])),
            &without,
        )
        .unwrap_err();
        assert!(refused.contains("Schedules"));
    }

    #[test]
    fn a_signal_title_cannot_hold_a_steps_reply_but_a_fact_or_the_time_is_fine() {
        let titled =
            |title: &str| manual(json!([{"_tag": "signal", "severity": "info", "title": title}]));
        let refused = workflow(titled("Done: {{steps.1.reply}}"), &installed()).unwrap_err();
        assert!(refused.contains("can't hold"), "{refused}");
        assert!(
            workflow(
                titled("Done at {{now}} for {{workflow.name}}"),
                &installed()
            )
            .is_ok()
        );
    }

    #[test]
    fn a_prompt_step_needs_words_a_full_folder_and_an_id_for_its_provider() {
        let refused = |step: Value| workflow(manual(json!([step])), &installed()).unwrap_err();
        assert!(refused(prompt(" ")).contains("words to prompt"));
        let at = |folder: &str, provider: Value| json!({"_tag": "prompt", "text": "x", "folder": folder, "provider": provider});
        assert!(refused(at("", Value::Null)).contains("folder"));
        assert!(refused(at("work", Value::Null)).contains("folder"));
        assert!(refused(at("/work/{{now}}", Value::Null)).contains("can't hold"));
        assert!(refused(at("/work", json!("two words"))).contains("provider"));
        assert!(workflow(manual(json!([at("/work", json!("claude"))])), &installed()).is_ok());
    }

    #[test]
    fn the_steps_and_names_of_a_workflow_are_still_bounded() {
        let refused = |steps: Value| workflow(manual(steps), &installed()).unwrap_err();
        assert!(refused(json!([])).contains("at least one"));
        assert!(
            refused(json!([
                signal(),
                signal(),
                signal(),
                signal(),
                signal(),
                signal()
            ]))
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
