use mozaic_ui::{Asked, Does, Entry, Sent};
use serde_json::json;

use crate::mozaic_git::Branch;

const SWITCH: &str = "switch-branch";

pub fn branch_entries(branches: &[Branch]) -> Vec<Entry> {
    let current = branches
        .iter()
        .find(|branch| branch.current)
        .map(|branch| branch.name.as_str());
    branches
        .iter()
        .map(|branch| Entry {
            label: branch.name.clone(),
            description: branch.current.then(|| "Current branch".to_owned()),
            current: branch.current,
            does: Does::Request(Sent {
                request: SWITCH.to_owned(),
                payload: json!({"name": branch.name, "create": false}).to_string(),
            }),
            fold: None,
        })
        .chain([Entry {
            label: "New branch…".to_owned(),
            description: current.map(|current| format!("from {current}")),
            current: false,
            does: Does::Ask(Asked {
                request: SWITCH.to_owned(),
                payload: json!({"create": true}).to_string(),
                field: "name".to_owned(),
                placeholder: "New branch name".to_owned(),
            }),
            fold: None,
        }])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_branch_switches_and_the_last_entry_asks_for_a_new_one() {
        let branches = [
            Branch {
                name: "main".into(),
                current: true,
            },
            Branch {
                name: "feature".into(),
                current: false,
            },
        ];
        let entries = branch_entries(&branches);
        assert_eq!(entries.len(), 3);
        assert!(entries[0].current);
        assert_eq!(
            entries[1].does,
            Does::Request(Sent {
                request: "switch-branch".into(),
                payload: r#"{"create":false,"name":"feature"}"#.into(),
            })
        );
        assert_eq!(entries[2].description.as_deref(), Some("from main"));
        assert!(matches!(&entries[2].does, Does::Ask(asked) if asked.field == "name"));
    }
}
