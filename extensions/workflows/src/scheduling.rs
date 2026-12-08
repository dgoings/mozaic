use mozaic_schedules::{Remove, Rule, Set, SetReply};

use crate::mozaic_workflows::{ScheduleTrigger, Trigger, Workflow};
use crate::routes::schedule_id;

#[derive(Debug, PartialEq)]
pub enum Change {
    Set(Set),
    Remove(Remove),
    Nothing,
}

fn wanted(workflow: Option<&Workflow>) -> Option<(&Workflow, &ScheduleTrigger)> {
    let workflow = workflow.filter(|workflow| workflow.on)?;
    match &workflow.when {
        Trigger::Schedule { value } => Some((workflow, value)),
        _ => None,
    }
}

fn rule(trigger: &ScheduleTrigger) -> Option<Rule> {
    serde_json::from_value(serde_json::to_value(trigger).ok()?).ok()
}

pub fn change(before: Option<&Workflow>, after: Option<&Workflow>) -> Change {
    if let Some((workflow, trigger)) = wanted(after) {
        return match rule(trigger) {
            Some(rule) => Change::Set(Set {
                id: Some(schedule_id(&workflow.id)),
                name: workflow.name.clone(),
                rule,
                catch_up: None,
            }),
            None => Change::Nothing,
        };
    }
    match wanted(before) {
        Some((workflow, _)) => Change::Remove(Remove {
            id: schedule_id(&workflow.id),
        }),
        None => Change::Nothing,
    }
}

pub fn apply(change: Change) {
    match change {
        Change::Nothing => {}
        Change::Set(set) => mozaic_reactor::spawn(async move {
            match mozaic_reactor::request(mozaic_schedules::PACKAGE, &set).await {
                Ok(SetReply::Err { value }) | Err(value) => {
                    eprintln!("couldn't set a workflow's schedule: {value}");
                }
                Ok(SetReply::Ok { .. }) => {}
            }
        }),
        Change::Remove(remove) => mozaic_reactor::spawn(async move {
            drop(mozaic_reactor::request(mozaic_schedules::PACKAGE, &remove).await);
        }),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn workflow(id: &str, on: bool, when: serde_json::Value) -> Workflow {
        serde_json::from_value(json!({
            "id": id, "name": "Triage", "version": 1, "when": when, "steps": [], "on": on
        }))
        .unwrap()
    }

    fn weekdays() -> serde_json::Value {
        json!({"_tag": "schedule", "value": {"_tag": "daily",
            "time": "07:00", "days": ["monday", "tuesday", "wednesday", "thursday", "friday"]
        }})
    }

    #[test]
    fn a_workflow_that_is_on_sets_the_schedule_named_for_it_with_its_rule() {
        let on = workflow("triage", true, weekdays());
        let Change::Set(set) = change(None, Some(&on)) else {
            panic!("it should set");
        };
        assert_eq!(set.id.as_deref(), Some("workflow-triage"));
        assert_eq!(set.name, "Triage");
        let rule = serde_json::to_value(&set.rule).unwrap();
        assert_eq!(rule["_tag"], "daily");
        assert_eq!(rule["time"], "07:00");
        assert_eq!(rule["days"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn switching_off_removing_or_changing_the_trigger_removes_it_and_nothing_else_does() {
        let on = workflow("triage", true, weekdays());
        let off = workflow("triage", false, weekdays());
        let manual = workflow("triage", true, json!({"_tag": "manual"}));
        let removing = Change::Remove(Remove {
            id: "workflow-triage".to_owned(),
        });
        assert_eq!(change(Some(&on), Some(&off)), removing);
        assert_eq!(change(Some(&on), None), removing);
        assert_eq!(change(Some(&on), Some(&manual)), removing);
        assert_eq!(change(Some(&off), Some(&off)), Change::Nothing);
        assert_eq!(change(Some(&manual), Some(&manual)), Change::Nothing);
        assert_eq!(change(None, None), Change::Nothing);
    }
}
