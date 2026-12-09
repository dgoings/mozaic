use serde_json::Value;

use crate::clean::package_of;
use crate::limits::MOST_CONDITIONS;
use crate::mozaic_workflows::{
    Condition, DailyRule, Draft, Edit, FactTrigger, Op, PromptStep, RequestStep, ScheduleTrigger,
    Severity, SignalStep, Step, StepKind, Trigger, Weekday, WhenKind, Workflow,
};

struct Fields<'a> {
    prompt: &'a Option<String>,
    folder: &'a Option<String>,
    provider: &'a Option<String>,
    args: &'a Option<String>,
    stream: &'a Option<String>,
    severity: &'a Option<String>,
    title: &'a Option<String>,
}

fn fields(edit: &Edit, number: usize) -> Option<Fields<'_>> {
    Some(match number {
        1 => Fields {
            prompt: &edit.prompt1,
            folder: &edit.folder1,
            provider: &edit.provider1,
            args: &edit.args1,
            stream: &edit.stream1,
            severity: &edit.severity1,
            title: &edit.title1,
        },
        2 => Fields {
            prompt: &edit.prompt2,
            folder: &edit.folder2,
            provider: &edit.provider2,
            args: &edit.args2,
            stream: &edit.stream2,
            severity: &edit.severity2,
            title: &edit.title2,
        },
        3 => Fields {
            prompt: &edit.prompt3,
            folder: &edit.folder3,
            provider: &edit.provider3,
            args: &edit.args3,
            stream: &edit.stream3,
            severity: &edit.severity3,
            title: &edit.title3,
        },
        4 => Fields {
            prompt: &edit.prompt4,
            folder: &edit.folder4,
            provider: &edit.provider4,
            args: &edit.args4,
            stream: &edit.stream4,
            severity: &edit.severity4,
            title: &edit.title4,
        },
        5 => Fields {
            prompt: &edit.prompt5,
            folder: &edit.folder5,
            provider: &edit.provider5,
            args: &edit.args5,
            stream: &edit.stream5,
            severity: &edit.severity5,
            title: &edit.title5,
        },
        _ => return None,
    })
}

fn text(field: &Option<String>) -> &str {
    field.as_deref().map_or("", str::trim)
}

fn op(word: &str) -> Option<Op> {
    Some(match word {
        "equals" => Op::Equals,
        "not-equals" => Op::NotEquals,
        "contains" => Op::Contains,
        "starts-with" => Op::StartsWith,
        _ => return None,
    })
}

fn condition(line: &str, number: usize) -> Result<Condition, String> {
    let wrong = || {
        format!(
            "Condition {number} is written field test value, with the test one of equals, not-equals, contains or starts-with, such as exitCode not-equals 0"
        )
    };
    let mut words = line.splitn(3, char::is_whitespace);
    let path = words
        .next()
        .filter(|path| !path.is_empty())
        .ok_or_else(wrong)?;
    let test = words.next().and_then(op).ok_or_else(wrong)?;
    let value = words
        .next()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(wrong)?;
    Ok(Condition {
        path: path.to_owned(),
        op: test,
        value: value.to_owned(),
    })
}

fn days(given: &Option<Vec<String>>) -> Result<Vec<Weekday>, String> {
    given
        .iter()
        .flatten()
        .map(|day| {
            serde_json::from_value(Value::String(day.clone()))
                .map_err(|_| format!("{day} isn't a day of the week"))
        })
        .collect()
}

fn trigger(edit: &Edit, draft: &Draft) -> Result<Trigger, String> {
    match draft.when {
        WhenKind::Manual => Ok(Trigger::Manual),
        WhenKind::Schedule => {
            let (time, every) = (text(&edit.time), text(&edit.every));
            match (time.is_empty(), every.is_empty()) {
                (false, false) => Err(
                    "Give a time of day or a number of minutes, not both: leave one of them empty"
                        .to_owned(),
                ),
                (true, true) => Err(
                    "Say when it runs: a time such as 07:00, or every so many minutes".to_owned(),
                ),
                (false, true) => Ok(Trigger::Schedule {
                    value: ScheduleTrigger::Daily(DailyRule {
                        time: time.to_owned(),
                        days: days(&edit.days)?,
                    }),
                }),
                (true, false) => every
                    .parse::<u32>()
                    .map(|minutes| Trigger::Schedule {
                        value: ScheduleTrigger::Every { value: minutes },
                    })
                    .map_err(|_| "Every takes a whole number of minutes, such as 30".to_owned()),
            }
        }
        WhenKind::Event => {
            let kind = text(&edit.fact);
            if kind.is_empty() {
                return Err("Pick the fact that starts it".to_owned());
            }
            let lines = [&edit.condition1, &edit.condition2, &edit.condition3];
            let conditions = lines
                .iter()
                .take(MOST_CONDITIONS)
                .enumerate()
                .filter(|(_, line)| !text(line).is_empty())
                .map(|(at, line)| condition(text(line), at + 1))
                .collect::<Result<Vec<_>, _>>()?;
            Ok(Trigger::Fact(FactTrigger {
                r#type: kind.to_owned(),
                conditions,
            }))
        }
    }
}

fn severity(word: &str) -> Result<Severity, String> {
    serde_json::from_value(Value::String(word.to_owned()))
        .map_err(|_| format!("{word} isn't a severity: use bad, warn, info or ok"))
}

fn step(
    edit: &Edit,
    number: usize,
    kind: StepKind,
    request: Option<&String>,
) -> Result<Step, String> {
    let given = fields(edit, number).ok_or_else(|| "A workflow has at most 5 steps".to_owned())?;
    Ok(match kind {
        StepKind::Prompt => Step::Prompt(PromptStep {
            text: given.prompt.clone().unwrap_or_default(),
            folder: text(given.folder).to_owned(),
            provider: Some(text(given.provider))
                .filter(|provider| !provider.is_empty())
                .map(str::to_owned),
        }),
        StepKind::Request => {
            let kind = request
                .ok_or_else(|| format!("Step {number} needs the request it sends"))?
                .trim();
            let r#stream = Some(text(given.stream))
                .filter(|stream| !stream.is_empty())
                .map_or_else(|| package_of(kind).to_owned(), str::to_owned);
            let args = Some(text(given.args))
                .filter(|args| !args.is_empty())
                .unwrap_or("{}");
            Step::Request(RequestStep {
                r#stream,
                r#type: kind.to_owned(),
                args: args.to_owned(),
            })
        }
        StepKind::Signal => Step::Signal(SignalStep {
            severity: severity(
                Some(text(given.severity))
                    .filter(|word| !word.is_empty())
                    .unwrap_or("info"),
            )?,
            title: given.title.clone().unwrap_or_default(),
        }),
    })
}

pub fn build(edit: &Edit, draft: &Draft, saved: Option<&Workflow>) -> Result<Workflow, String> {
    let steps = draft
        .steps
        .iter()
        .enumerate()
        .map(|(at, drafted)| step(edit, at + 1, drafted.kind, drafted.request.as_ref()))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Workflow {
        id: edit.id.clone(),
        name: edit.name.clone().unwrap_or_default(),
        version: saved.map_or(0, |saved| saved.version),
        when: trigger(edit, draft)?,
        steps,
        on: saved.is_some_and(|saved| saved.on),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::draft;

    fn edit(fields: Value) -> Edit {
        let mut all = json!({"id": ""});
        all.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        serde_json::from_value(all).unwrap()
    }

    fn draft_of(when: WhenKind, steps: &[StepKind]) -> Draft {
        Draft {
            when,
            steps: steps.iter().map(|kind| draft::bare(*kind)).collect(),
        }
    }

    #[test]
    fn the_morning_triage_form_builds_a_weekday_schedule_with_a_prompt() {
        let form = edit(json!({
            "name": "Morning triage", "time": "07:00",
            "days": ["monday", "tuesday", "wednesday", "thursday", "friday"],
            "prompt1": "Triage my day", "folder1": " /Users/me/work ", "provider1": ""
        }));
        let built = build(
            &form,
            &draft_of(WhenKind::Schedule, &[StepKind::Prompt]),
            None,
        )
        .unwrap();
        let value = serde_json::to_value(&built).unwrap();
        assert_eq!(value["name"], "Morning triage");
        assert_eq!(value["when"]["value"]["time"], "07:00");
        assert_eq!(value["when"]["value"]["days"][4], "friday");
        assert_eq!(value["steps"][0]["folder"], "/Users/me/work");
        assert_eq!(value["steps"][0]["provider"], Value::Null);
        assert!(!built.on);
    }

    #[test]
    fn a_request_step_goes_to_its_extension_with_its_args_and_a_signal_has_a_default_severity() {
        let form = edit(json!({
            "name": "Note it", "args1": "{\"text\": \"x\"}", "title2": "Done"
        }));
        let drafted = Draft {
            when: WhenKind::Manual,
            steps: vec![
                DraftStepOf::request("mozaic:todo/add"),
                draft::bare(StepKind::Signal),
            ],
        };
        let built = build(&form, &drafted, None).unwrap();
        let value = serde_json::to_value(&built).unwrap();
        assert_eq!(value["steps"][0]["stream"], "mozaic:todo");
        assert_eq!(value["steps"][0]["type"], "mozaic:todo/add");
        assert_eq!(value["steps"][1]["severity"], "info");
    }

    struct DraftStepOf;
    impl DraftStepOf {
        fn request(kind: &str) -> crate::mozaic_workflows::DraftStep {
            crate::mozaic_workflows::DraftStep {
                kind: StepKind::Request,
                request: Some(kind.to_owned()),
                args: None,
            }
        }
    }

    #[test]
    fn an_event_form_reads_its_fact_and_up_to_three_condition_lines() {
        let form = edit(json!({
            "name": "On failure", "fact": "mozaic:terminal/block-finished",
            "condition1": "exitCode not-equals 0", "condition2": "", "condition3": "stream contains terminal:a b",
            "title1": "A command failed"
        }));
        let built = build(&form, &draft_of(WhenKind::Event, &[StepKind::Signal]), None).unwrap();
        let value = serde_json::to_value(&built).unwrap();
        assert_eq!(value["when"]["type"], "mozaic:terminal/block-finished");
        assert_eq!(value["when"]["conditions"].as_array().unwrap().len(), 2);
        assert_eq!(value["when"]["conditions"][0]["op"], "notEquals");
        assert_eq!(value["when"]["conditions"][1]["value"], "terminal:a b");
    }

    #[test]
    fn what_the_form_cannot_make_of_a_field_is_said_plainly() {
        let both = edit(json!({"name": "x", "time": "07:00", "every": "30", "title1": "t"}));
        let drafted = draft_of(WhenKind::Schedule, &[StepKind::Signal]);
        assert!(
            build(&both, &drafted, None)
                .unwrap_err()
                .contains("not both")
        );
        let neither = edit(json!({"name": "x", "title1": "t"}));
        assert!(
            build(&neither, &drafted, None)
                .unwrap_err()
                .contains("Say when")
        );
        let minutes = edit(json!({"name": "x", "every": "soon", "title1": "t"}));
        assert!(
            build(&minutes, &drafted, None)
                .unwrap_err()
                .contains("whole number")
        );
        let bad = edit(
            json!({"name": "x", "fact": "mozaic:terminal/block-finished", "condition1": "exitCode is 0", "title1": "t"}),
        );
        let event = draft_of(WhenKind::Event, &[StepKind::Signal]);
        assert!(
            build(&bad, &event, None)
                .unwrap_err()
                .contains("Condition 1")
        );
        let none = edit(json!({"name": "x", "title1": "t"}));
        assert!(
            build(&none, &event, None)
                .unwrap_err()
                .contains("Pick the fact")
        );
    }

    #[test]
    fn saving_keeps_the_workflows_version_and_whether_it_is_on() {
        let saved: Workflow = serde_json::from_value(json!({
            "id": "w", "name": "Old", "version": 4, "when": {"_tag": "manual"},
            "steps": [{"_tag": "signal", "severity": "info", "title": "Hi"}], "on": true
        }))
        .unwrap();
        let form = edit(json!({"id": "w", "name": "New", "title1": "Hi"}));
        let built = build(
            &form,
            &draft_of(WhenKind::Manual, &[StepKind::Signal]),
            Some(&saved),
        )
        .unwrap();
        assert_eq!(
            (built.version, built.on, built.name.as_str()),
            (4, true, "New")
        );
    }
}
