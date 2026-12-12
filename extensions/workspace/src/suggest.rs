use std::collections::{HashMap, HashSet};

use mozaic_ui::{Action, Block, Here};
use serde_json::json;

use crate::mozaic_workspace::{Link, PACKAGE, Workspace};

const TERMINAL: &str = mozaic_terminal::PACKAGE;

pub struct Suggestion {
    pub key: String,
    pub panels: Vec<String>,
    pub folder: Option<String>,
    pub same_folder: bool,
    pub opened_there: bool,
}

pub fn key(panels: &[String]) -> String {
    let mut sorted = panels.to_vec();
    sorted.sort();
    sorted.join(" ")
}

struct Sets(Vec<usize>);

impl Sets {
    fn root(&self, mut at: usize) -> usize {
        while self.0[at] != at {
            at = self.0[at];
        }
        at
    }

    fn join(&mut self, one: usize, other: usize) {
        let (one, other) = (self.root(one), self.root(other));
        self.0[one] = other;
    }
}

fn folder_of<'a>(here: &'a Here, panel: &str) -> Option<&'a str> {
    here.panels
        .iter()
        .find(|nearby| nearby.panel == panel)
        .and_then(|nearby| nearby.folder.as_deref())
}

pub fn suggestion(
    workspace: &Workspace,
    links: &[Link],
    here: &Here,
    dismissed: &[String],
) -> Option<Suggestion> {
    let grouped: HashSet<&str> = workspace
        .groups
        .iter()
        .flat_map(|group| group.panels.iter().map(String::as_str))
        .collect();
    let loose: Vec<(&str, &str)> = workspace
        .panels
        .iter()
        .filter(|panel| {
            !grouped.contains(panel.panel.as_str()) && !dismissed.contains(&panel.panel)
        })
        .map(|panel| (panel.panel.as_str(), panel.kind.as_str()))
        .collect();
    let index: HashMap<&str, usize> = loose
        .iter()
        .enumerate()
        .map(|(at, (panel, _))| (*panel, at))
        .collect();
    let mut sets = Sets((0..loose.len()).collect());
    let mut first_in: HashMap<&str, usize> = HashMap::new();
    let mut shared: HashSet<usize> = HashSet::new();
    for (at, (panel, kind)) in loose.iter().enumerate() {
        let Some(folder) = folder_of(here, panel) else {
            continue;
        };
        if *kind != TERMINAL || folder == here.home {
            continue;
        }
        if let Some(&first) = first_in.get(folder) {
            sets.join(at, first);
            shared.extend([at, first]);
        } else {
            first_in.insert(folder, at);
        }
    }
    let mut opened: HashSet<usize> = HashSet::new();
    for link in links {
        if let (Some(&panel), Some(&terminal)) = (
            index.get(link.panel.as_str()),
            index.get(link.terminal.as_str()),
        ) {
            sets.join(panel, terminal);
            opened.insert(panel);
        }
    }
    let mut clusters: Vec<(usize, Vec<usize>)> = Vec::new();
    for at in 0..loose.len() {
        let root = sets.root(at);
        match clusters.iter_mut().find(|(each, _)| *each == root) {
            Some((_, members)) => members.push(at),
            None => clusters.push((root, vec![at])),
        }
    }
    let found = clusters.into_iter().find_map(|(_, members)| {
        let panels: Vec<String> = members.iter().map(|&at| loose[at].0.to_owned()).collect();
        (members.len() > 1 && !dismissed.contains(&key(&panels))).then_some((members, panels))
    })?;
    let (members, panels) = found;
    Some(Suggestion {
        key: key(&panels),
        folder: panels
            .iter()
            .find_map(|panel| folder_of(here, panel))
            .map(str::to_owned),
        same_folder: members.iter().any(|at| shared.contains(at)),
        opened_there: members.iter().any(|at| opened.contains(at)),
        panels,
    })
}

const GROUPING: &str = "A group frames them, and folds as one.";

pub fn why(suggestion: &Suggestion) -> &'static str {
    match (suggestion.same_folder, suggestion.opened_there) {
        (true, true) => "Same folder, and opened from there.",
        (true, false) => "Same folder.",
        _ => "Opened from that terminal.",
    }
}

pub fn ask(titles: &[&str]) -> String {
    let mut distinct: Vec<&str> = Vec::new();
    for title in titles {
        if !distinct.contains(title) {
            distinct.push(title);
        }
    }
    match distinct.as_slice() {
        [only] => format!("Group the {} {only} panels?", titles.len()),
        [first, second] => format!("Group {first} and {second}?"),
        [first, second, rest @ ..] => format!("Group {first}, {second}, and {} more?", rest.len()),
        [] => String::new(),
    }
}

pub fn blocks(workspace: &str, suggestion: &Suggestion, here: &Here) -> Vec<Block> {
    let title_of = |panel: &str| {
        here.panels
            .iter()
            .find(|nearby| nearby.panel == panel)
            .map_or(panel.to_owned(), |nearby| nearby.title.clone())
    };
    let titles: Vec<String> = suggestion
        .panels
        .iter()
        .map(|panel| title_of(panel))
        .collect();
    let name = suggestion
        .folder
        .as_deref()
        .and_then(|folder| folder.rsplit('/').next())
        .map(str::to_owned)
        .or_else(|| titles.first().cloned())
        .unwrap_or_default();
    let named: Vec<&str> = titles.iter().map(String::as_str).collect();
    vec![
        Block::Text {
            value: format!("{} {} {GROUPING}", ask(&named), why(suggestion)),
        },
        Block::Action(Action {
            label: "Group".to_owned(),
            request: format!("{PACKAGE}/make-group"),
            payload: json!({ "workspace": workspace, "panels": suggestion.panels, "name": name })
                .to_string(),
            strm: None,
            confirm: None,
        }),
        Block::Action(Action {
            label: "Not now".to_owned(),
            request: format!("{PACKAGE}/dismiss-suggestion"),
            payload: json!({ "workspace": workspace, "key": suggestion.key }).to_string(),
            strm: None,
            confirm: None,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const HOME: &str = "/Users/me";

    fn workspace(groups: Value) -> Workspace {
        let panels: Vec<Value> = [
            ("terminal:api", TERMINAL),
            ("terminal:ui", TERMINAL),
            ("terminal:home", TERMINAL),
            ("terminal:home2", TERMINAL),
            ("file:plan", "mozaic:file"),
            ("file:other", "mozaic:file"),
        ]
        .iter()
        .map(|(panel, kind)| json!({"panel": panel, "kind": kind}))
        .collect();
        serde_json::from_value(json!({
            "workspace": "workspace:a",
            "name": "Finance UI",
            "glyph": "◆",
            "color": "peach",
            "panels": panels,
            "groups": groups,
            "folders": [],
        }))
        .unwrap()
    }

    fn here(folders: bool) -> Here {
        let finance = folders.then_some("/Users/me/source/finance");
        let home = folders.then_some(HOME);
        let panels: Vec<Value> = [
            ("terminal:api", finance, "finance"),
            ("terminal:ui", finance, "finance"),
            ("terminal:home", home, "~"),
            ("terminal:home2", home, "~"),
            ("file:plan", None, "plan.md"),
            ("file:other", None, "other.md"),
        ]
        .iter()
        .map(|(panel, folder, title)| {
            json!({"panel": panel, "kind": "", "title": title, "folder": folder, "front": false})
        })
        .collect();
        serde_json::from_value(json!({
            "workspace": "workspace:a",
            "panels": panels,
            "chosen": null,
            "home": HOME,
        }))
        .unwrap()
    }

    fn links() -> Vec<Link> {
        serde_json::from_value(json!([{"panel": "file:plan", "terminal": "terminal:api"}])).unwrap()
    }

    #[test]
    fn terminals_in_one_folder_gather_with_the_files_opened_from_them() {
        let found = suggestion(&workspace(json!([])), &links(), &here(true), &[]).unwrap();
        assert_eq!(found.panels, ["terminal:api", "terminal:ui", "file:plan"]);
        assert_eq!(found.key, "file:plan terminal:api terminal:ui");
        assert_eq!(found.folder.as_deref(), Some("/Users/me/source/finance"));
        assert_eq!(why(&found), "Same folder, and opened from there.");
        let shown = blocks("workspace:a", &found, &here(true));
        assert_eq!(
            serde_json::to_value(&shown[0]).unwrap()["value"],
            "Group finance and plan.md? Same folder, and opened from there. A group frames them, and folds as one."
        );
        let group = serde_json::to_value(&shown[1]).unwrap();
        assert_eq!(group["request"], "mozaic:workspace/make-group");
        assert_eq!(
            serde_json::from_str::<Value>(group["payload"].as_str().unwrap()).unwrap()["name"],
            "finance"
        );
    }

    #[test]
    fn home_folder_terminals_grouped_panels_and_what_you_dismissed_are_left_out() {
        let apart = workspace(
            json!([{"group": "group:1", "name": "UI", "color": "teal", "panels": ["terminal:ui"]}]),
        );
        let linked = suggestion(&apart, &links(), &here(true), &[]).unwrap();
        assert_eq!(linked.panels, ["terminal:api", "file:plan"]);
        assert_eq!(why(&linked), "Opened from that terminal.");
        assert!(suggestion(&apart, &links(), &here(true), &[linked.key]).is_none());
        assert!(suggestion(&workspace(json!([])), &[], &here(false), &[]).is_none());
    }

    #[test]
    fn a_panel_dismissed_on_its_own_stands_alone() {
        let plain = workspace(json!([]));
        let alone = suggestion(&plain, &[], &here(true), &["terminal:ui".to_owned()]);
        assert!(alone.is_none());
        let found = suggestion(&plain, &links(), &here(true), &["terminal:ui".to_owned()]).unwrap();
        assert_eq!(found.panels, ["terminal:api", "file:plan"]);
    }

    #[test]
    fn the_ask_names_the_panels() {
        assert_eq!(ask(&["finance", "finance"]), "Group the 2 finance panels?");
        assert_eq!(ask(&["finance", "plan.md"]), "Group finance and plan.md?");
        assert_eq!(
            ask(&["finance", "finance", "plan.md", "notes.md"]),
            "Group finance, plan.md, and 1 more?"
        );
    }
}
