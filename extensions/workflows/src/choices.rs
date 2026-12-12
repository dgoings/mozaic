use mozaic_catalog::Extension;
use mozaic_ui::{Does, Entry, Sent, SubEntry};
use serde_json::json;

use crate::words::first_sentence;

const MOST_EXTENSIONS: usize = 80;
const MOST_REQUESTS: usize = 120;
const DOC: usize = 100;

pub fn request_entries(extensions: &[Extension], only: &dyn Fn(&str) -> bool) -> Vec<Entry> {
    let mut sorted: Vec<&Extension> = extensions.iter().collect();
    sorted.sort_by(|left, right| left.pkg.cmp(&right.pkg));
    sorted
        .into_iter()
        .filter_map(|extension| {
            let subs: Vec<SubEntry> = extension
                .requests
                .iter()
                .map(|offered| (format!("{}/{}", extension.pkg, offered.name), offered))
                .filter(|(kind, _)| only(kind))
                .take(MOST_REQUESTS)
                .map(|(kind, offered)| SubEntry {
                    label: offered.name.clone(),
                    description: offered.doc.as_deref().map(|doc| first_sentence(doc, DOC)),
                    current: false,
                    sent: Sent {
                        request: "add-step".to_owned(),
                        payload: json!({"kind": "request", "request": kind}).to_string(),
                    },
                })
                .collect();
            (!subs.is_empty()).then(|| Entry {
                label: extension
                    .pkg
                    .strip_prefix("mozaic:")
                    .unwrap_or(&extension.pkg)
                    .to_owned(),
                description: None,
                current: false,
                does: Does::Submenu { value: subs },
                fold: None,
            })
        })
        .take(MOST_EXTENSIONS)
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn extension(pkg: &str, requests: &[(&str, Option<&str>)]) -> Extension {
        let offered: Vec<Value> = requests
            .iter()
            .map(|(name, doc)| json!({"name": name, "doc": doc}))
            .collect();
        serde_json::from_value(json!({
            "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
            "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [],
            "requests": offered, "queries": [], "hears": [], "settings": false,
            "apps": [], "scratches": [], "tools": [], "uses": [], "icon": null, "color": null
        }))
        .unwrap()
    }

    #[test]
    fn each_extension_is_a_menu_of_its_requests_each_adding_a_step_that_sends_it() {
        let installed = vec![
            extension(
                "mozaic:todo",
                &[("add", Some("Adds a todo. Then more.")), ("done", None)],
            ),
            extension("mozaic:agent", &[("prompt", None)]),
            extension("mozaic:empty", &[]),
        ];
        let entries = request_entries(&installed, &|_| true);
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["agent", "todo"]);
        let Does::Submenu { value } = &entries[1].does else {
            panic!("a submenu")
        };
        assert_eq!(value[0].label, "add");
        assert_eq!(value[0].description.as_deref(), Some("Adds a todo"));
        assert_eq!(
            serde_json::from_str::<Value>(&value[0].sent.payload).unwrap(),
            json!({"kind": "request", "request": "mozaic:todo/add"})
        );
    }

    #[test]
    fn only_what_the_filter_offers_is_listed() {
        let installed = vec![extension(
            "mozaic:todo",
            &[("add", None), ("remove-all", None)],
        )];
        let entries = request_entries(&installed, &|kind| kind == "mozaic:todo/add");
        let Does::Submenu { value } = &entries[0].does else {
            panic!("a submenu")
        };
        assert_eq!(value.len(), 1);
        assert!(request_entries(&installed, &|_| false).is_empty());
    }
}
