use std::collections::{HashMap, HashSet};

use serde_json::Value;

use crate::conditions::all_hold;
use crate::mozaic_workflows::{Condition, Trigger, Workflow};

struct Route {
    id: String,
    conditions: Vec<Condition>,
}

#[derive(Default)]
pub struct Routes {
    by_type: HashMap<String, Vec<Route>>,
    scheduled: HashSet<String>,
}

pub fn schedule_id(workflow: &str) -> String {
    format!("workflow-{workflow}")
}

impl Routes {
    pub fn forget(&mut self, id: &str) {
        for routes in self.by_type.values_mut() {
            routes.retain(|route| route.id != id);
        }
        self.by_type.retain(|_, routes| !routes.is_empty());
        self.scheduled.remove(id);
    }

    pub fn set(&mut self, workflow: &Workflow, live: bool) {
        self.forget(&workflow.id);
        if !live || !workflow.on {
            return;
        }
        match &workflow.when {
            Trigger::Fact(trigger) => self
                .by_type
                .entry(trigger.r#type.clone())
                .or_default()
                .push(Route {
                    id: workflow.id.clone(),
                    conditions: trigger.conditions.clone(),
                }),
            Trigger::Schedule { .. } => {
                self.scheduled.insert(workflow.id.clone());
            }
            Trigger::Manual => {}
        }
    }

    pub fn uses(&self, kind: &str) -> bool {
        self.by_type.contains_key(kind)
    }

    pub fn matching(&self, kind: &str, fact: &Value, stream: &str) -> Vec<String> {
        self.by_type
            .get(kind)
            .into_iter()
            .flatten()
            .filter(|route| all_hold(&route.conditions, fact, stream))
            .map(|route| route.id.clone())
            .collect()
    }

    pub fn scheduled(&self, schedule: &str) -> Option<String> {
        let id = schedule.strip_prefix("workflow-")?;
        self.scheduled.contains(id).then(|| id.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn workflow(id: &str, on: bool, when: Value) -> Workflow {
        serde_json::from_value(json!({
            "id": id, "name": id, "version": 1, "when": when, "steps": [], "on": on
        }))
        .unwrap()
    }

    fn on_fact(kind: &str, conditions: Value) -> Value {
        json!({"_tag": "fact", "type": kind, "conditions": conditions})
    }

    fn failing() -> Value {
        json!([{"path": "exitCode", "op": "notEquals", "value": "0"}])
    }

    #[test]
    fn a_fact_reaches_only_the_workflows_that_use_its_type_and_whose_conditions_hold() {
        let mut routes = Routes::default();
        routes.set(
            &workflow(
                "a",
                true,
                on_fact("mozaic:terminal/block-finished", failing()),
            ),
            true,
        );
        routes.set(
            &workflow(
                "b",
                true,
                on_fact("mozaic:terminal/block-finished", json!([])),
            ),
            true,
        );
        routes.set(
            &workflow("c", true, on_fact("mozaic:todo/todo-done", json!([]))),
            true,
        );
        let kind = "mozaic:terminal/block-finished";
        assert_eq!(
            routes.matching(kind, &json!({"exitCode": 1}), "terminal:a"),
            ["a", "b"]
        );
        assert_eq!(
            routes.matching(kind, &json!({"exitCode": 0}), "terminal:a"),
            ["b"]
        );
        assert!(routes.uses("mozaic:todo/todo-done"));
        assert!(!routes.uses("mozaic:git/branch-changed"));
        assert!(
            routes
                .matching("mozaic:git/branch-changed", &json!({}), "s")
                .is_empty()
        );
    }

    #[test]
    fn a_workflow_that_is_off_removed_or_changed_stops_being_heard_where_it_was() {
        let mut routes = Routes::default();
        let mut one = workflow("a", true, on_fact("mozaic:todo/todo-done", json!([])));
        routes.set(&one, true);
        assert!(routes.uses("mozaic:todo/todo-done"));
        one.on = false;
        routes.set(&one, true);
        assert!(!routes.uses("mozaic:todo/todo-done"));
        one.on = true;
        routes.set(&one, false);
        assert!(!routes.uses("mozaic:todo/todo-done"));
        routes.set(&one, true);
        one.when = Trigger::Manual;
        routes.set(&one, true);
        assert!(!routes.uses("mozaic:todo/todo-done"));
    }

    #[test]
    fn a_schedule_fires_only_the_workflow_that_is_on_with_that_schedule() {
        let mut routes = Routes::default();
        let daily = json!({"_tag": "schedule", "value": {"_tag": "every", "value": 30}});
        routes.set(&workflow("morning", true, daily.clone()), true);
        routes.set(&workflow("evening", false, daily), true);
        assert_eq!(
            routes.scheduled(&schedule_id("morning")),
            Some("morning".to_owned())
        );
        assert_eq!(routes.scheduled(&schedule_id("evening")), None);
        assert_eq!(routes.scheduled("other"), None);
        routes.forget("morning");
        assert_eq!(routes.scheduled(&schedule_id("morning")), None);
    }
}
