use mozaic_ui::{Asked, Does, Entry};
use serde_json::json;

pub fn save_as_template(workspace: &str, label: String) -> Entry {
    Entry {
        label,
        description: None,
        current: false,
        does: Does::Ask(Asked {
            request: "save-workspace-template".to_owned(),
            payload: json!({ "workspace": workspace }).to_string(),
            field: "file".to_owned(),
            placeholder: "Template file name".to_owned(),
        }),
        fold: None,
    }
}
