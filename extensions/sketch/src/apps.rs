use std::collections::BTreeMap;

use mozaic_ui::{
    Action, Block, Does, Entry, Filter, Grouping, Here, ListEntry, Listing, Row, Sent,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::bar::KEEP;
use crate::mozaic_sketch::{Home, RecentSketch, SketchFile};
use crate::names::last_name;

const SHOW: &str = "mozaic:sketch/show";
const ICON: &str = "sketch";
const RECENT: &str = "Recent";
const YOURS: &str = "Yours";
const EMPTY: &str =
    "No sketches yet. Ask your agent to draw one, or save one in your sketches folder.";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Listed {
    pub home: Home,
    pub project: Option<String>,
    pub files: Vec<SketchFile>,
}

fn shown(path: &str, label: &str) -> Action {
    Action {
        label: label.to_owned(),
        request: SHOW.to_owned(),
        payload: json!({ "path": path }).to_string(),
        strm: None,
        confirm: None,
    }
}

fn shortened(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_owned(),
    }
}

fn folder_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

fn row(file: &SketchFile, detail: String, group: &str) -> ListEntry {
    ListEntry {
        row: Row {
            tone: None,
            label: file.title.clone(),
            detail: Some(detail),
            panel: None,
            at: None,
        },
        actions: Vec::new(),
        key: Some(file.path.clone()),
        glyph: None,
        color: None,
        current: false,
        open: Some(shown(&file.path, &file.title)),
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: Some(ICON.to_owned()),
        controls: Vec::new(),
        badges: Vec::new(),
        edge: None,
        tags: Vec::new(),
        group: Some(group.to_owned()),
        mark: None,
    }
}

fn recent_row(recent: &RecentSketch) -> ListEntry {
    let file = &recent.file;
    let detail = file.project.as_deref().map_or_else(
        || "Claude".to_owned(),
        |project| format!("Claude in {}", last_name(project)),
    );
    let mut entry = row(file, detail, RECENT);
    if let Some(project) = &file.project {
        entry.actions.push(Action {
            label: format!("Keep in {}", last_name(project)),
            request: KEEP.to_owned(),
            payload: json!({ "path": file.path }).to_string(),
            strm: None,
            confirm: None,
        });
    }
    entry.menu.push(Entry {
        label: "Let go".to_owned(),
        description: Some("Deletes it from Recent sketches".to_owned()),
        current: false,
        does: Does::Request(Sent {
            request: "let-go".to_owned(),
            payload: json!({ "path": file.path }).to_string(),
        }),
        fold: None,
    });
    entry
}

fn inside(project: &str, folder: &str) -> bool {
    folder
        .strip_prefix(project)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn nearby(here: &Here) -> Vec<&str> {
    here.folders
        .iter()
        .flatten()
        .map(String::as_str)
        .chain(
            here.panels
                .iter()
                .filter(|panel| panel.front)
                .filter_map(|panel| panel.folder.as_deref()),
        )
        .collect()
}

fn project_rows(listed: &BTreeMap<String, Listed>, here: &Here) -> Vec<ListEntry> {
    let near = nearby(here);
    let mut projects: Vec<&Listed> = listed
        .values()
        .filter(|listed| matches!(listed.home, Home::Project))
        .filter(|listed| {
            listed
                .project
                .as_deref()
                .is_some_and(|project| near.iter().any(|folder| inside(project, folder)))
        })
        .collect();
    projects.sort_by(|a, b| a.project.cmp(&b.project));
    projects
        .into_iter()
        .flat_map(|listed| {
            let project = listed.project.as_deref().unwrap_or_default();
            let group = format!("In {}", last_name(project));
            listed.files.iter().map(move |file| {
                let folder = folder_of(&file.path);
                let detail = folder.strip_prefix(project).map_or_else(
                    || folder.to_owned(),
                    |rest| rest.trim_start_matches('/').to_owned(),
                );
                row(file, detail, &group)
            })
        })
        .collect()
}

fn your_rows(listed: &BTreeMap<String, Listed>, here: &Here) -> Vec<ListEntry> {
    listed
        .values()
        .filter(|listed| matches!(listed.home, Home::Yours))
        .flat_map(|listed| {
            listed
                .files
                .iter()
                .map(|file| row(file, shortened(folder_of(&file.path), &here.home), YOURS))
        })
        .collect()
}

pub fn sketches(
    recent: &[RecentSketch],
    listed: &BTreeMap<String, Listed>,
    here: &Here,
) -> Vec<Block> {
    let entries = recent
        .iter()
        .map(recent_row)
        .chain(project_rows(listed, here))
        .chain(your_rows(listed, here))
        .collect();
    vec![
        Block::Filter(Filter {
            placeholder: "Search sketches".to_owned(),
            chips: Vec::new(),
            current: None,
        }),
        Block::Listing(Listing {
            entries,
            grouping: Grouping::ByGroup,
            fold_in_front: false,
            empty: Some(EMPTY.to_owned()),
            reorder: None,
            stacked: None,
        }),
    ]
}
