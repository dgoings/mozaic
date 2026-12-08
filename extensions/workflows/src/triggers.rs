use mozaic_catalog::Extension;

use crate::mozaic_workflows::TriggerDoc;

pub struct Curated {
    pub package: &'static str,
    pub fact: &'static str,
    pub fields: &'static [&'static str],
    pub text: &'static [&'static str],
}

pub const TURN_FINISHED: &str = "mozaic:agent/turn-finished";
pub const BLOCK_FINISHED: &str = "mozaic:terminal/block-finished";
pub const BRANCH_CHANGED: &str = "mozaic:git/branch-changed";
pub const SIGNAL_RAISED: &str = "mozaic:attention/signal-raised";
pub const TODO_ADDED: &str = "mozaic:todo/todo-added";
pub const TODO_DONE: &str = "mozaic:todo/todo-done";
pub const TASK_MOVED: &str = "mozaic:workbook-board/task-moved";

pub const CURATED: [Curated; 8] = [
    Curated {
        package: mozaic_schedules::PACKAGE,
        fact: "schedule-fired",
        fields: &["id", "fire.due", "fire.at", "fire.late"],
        text: &[],
    },
    Curated {
        package: mozaic_agent::PACKAGE,
        fact: "turn-finished",
        fields: &["turn", "stopReason", "durationMs"],
        text: &[],
    },
    Curated {
        package: mozaic_terminal::PACKAGE,
        fact: "block-finished",
        fields: &["block", "exitCode", "durationMs", "lines", "dropped"],
        text: &[],
    },
    Curated {
        package: mozaic_git::PACKAGE,
        fact: "branch-changed",
        fields: &["root", "previous", "current"],
        text: &["previous", "current"],
    },
    Curated {
        package: mozaic_attention::PACKAGE,
        fact: "signal-raised",
        fields: &["source", "key", "severity", "title", "panel", "workspace"],
        text: &["title"],
    },
    Curated {
        package: mozaic_todo::PACKAGE,
        fact: "todo-added",
        fields: &["todo.id", "todo.text", "todo.due"],
        text: &["todo.text"],
    },
    Curated {
        package: mozaic_todo::PACKAGE,
        fact: "todo-done",
        fields: &["id"],
        text: &[],
    },
    Curated {
        package: mozaic_workbook_board::PACKAGE,
        fact: "task-moved",
        fields: &["root", "id", "from", "to"],
        text: &[],
    },
];

impl Curated {
    pub fn kind(&self) -> String {
        format!("{}/{}", self.package, self.fact)
    }
}

pub fn find(kind: &str) -> Option<&'static Curated> {
    CURATED.iter().find(|curated| curated.kind() == kind)
}

pub fn offered(installed: &[Extension], curated: &Curated) -> bool {
    installed.iter().any(|extension| {
        extension.pkg == curated.package
            && extension
                .facts
                .iter()
                .any(|offered| offered.name == curated.fact)
    })
}

pub fn docs(installed: &[Extension]) -> Vec<TriggerDoc> {
    CURATED
        .iter()
        .map(|curated| TriggerDoc {
            r#type: curated.kind(),
            doc: installed
                .iter()
                .filter(|extension| extension.pkg == curated.package)
                .flat_map(|extension| &extension.facts)
                .find(|offered| offered.name == curated.fact)
                .and_then(|offered| offered.doc.clone()),
            fields: curated
                .fields
                .iter()
                .map(|field| (*field).to_owned())
                .collect(),
            text: curated
                .text
                .iter()
                .map(|field| (*field).to_owned())
                .collect(),
            offered: offered(installed, curated),
        })
        .collect()
}

fn segments(path: &str) -> Vec<String> {
    path.split('.')
        .map(|segment| segment.replace('-', "").to_lowercase())
        .collect()
}

pub fn names_field(curated: &Curated, path: &str) -> bool {
    let wanted = segments(path);
    path == "stream"
        || curated.fields.iter().any(|field| {
            let field = segments(field);
            field == wanted || (field.len() > 1 && field[..1] == wanted[..])
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_curated_fact_is_found_by_its_type_and_a_made_up_one_is_not() {
        assert_eq!(CURATED.len(), 8);
        for curated in &CURATED {
            assert!(find(&curated.kind()).is_some());
        }
        assert!(find("mozaic:terminal/block-started").is_none());
        assert!(find(BLOCK_FINISHED).is_some());
    }

    #[test]
    fn a_condition_may_name_the_stream_a_field_by_either_spelling_or_a_record_holding_fields() {
        let finished = find(BLOCK_FINISHED).unwrap();
        assert!(names_field(finished, "exitCode"));
        assert!(names_field(finished, "exit-code"));
        assert!(names_field(finished, "stream"));
        assert!(!names_field(finished, "command"));
        let added = find(TODO_ADDED).unwrap();
        assert!(names_field(added, "todo.text"));
        assert!(names_field(added, "todo"));
        assert!(!names_field(added, "todo.nope"));
    }
}
