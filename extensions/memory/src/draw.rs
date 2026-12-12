use std::path::Path;

use mozaic_ui::{Action, Block, Filter, FilterChip, Grouping, ListEntry, Listing, Row};
use serde_json::json;

use crate::index::{Entry, Index};
use crate::store::{self, Place};

pub const KIND: &str = "memory-list";
const SHOW: &str = "mozaic:file/show";
const GENERAL: &str = "General";

fn opening(path: &Path) -> Action {
    Action {
        label: "Open".to_owned(),
        request: SHOW.to_owned(),
        payload: json!({ "path": path }).to_string(),
        strm: None,
        confirm: None,
    }
}

fn entry(folder: &Path, relative: &str, title: &str, tags: &[String], place: &Place) -> ListEntry {
    let (group, tag) = match place {
        Place::General => (GENERAL.to_owned(), "general"),
        Place::Project(name) => (store::project_name(name).to_owned(), "project"),
    };
    ListEntry {
        row: Row {
            tone: None,
            label: title.to_owned(),
            detail: (!tags.is_empty()).then(|| tags.join(", ")),
            panel: None,
            at: None,
        },
        actions: Vec::new(),
        key: Some(relative.to_owned()),
        glyph: None,
        color: None,
        current: false,
        open: Some(opening(&folder.join(relative))),
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: Some("file".to_owned()),
        controls: Vec::new(),
        badges: Vec::new(),
        edge: None,
        tags: vec![tag.to_owned()],
        group: Some(group),
        mark: None,
    }
}

fn chip(label: &str, tag: &str) -> FilterChip {
    FilterChip {
        label: label.to_owned(),
        tag: tag.to_owned(),
        tone: None,
        sends: None,
    }
}

pub fn blocks(folder: &Path, index: &Index) -> Vec<Block> {
    let mut rows: Vec<(Place, String, &String, &Entry)> = index
        .entries()
        .filter_map(|(relative, entry)| {
            let place = store::place_of(relative)?;
            Some((place, entry.title.to_lowercase(), relative, entry))
        })
        .collect();
    rows.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.cmp(&b.1))
            .then_with(|| a.2.cmp(b.2))
    });
    let entries = rows
        .into_iter()
        .map(|(place, _, relative, each)| entry(folder, relative, &each.title, &each.tags, &place))
        .collect();
    let filter = Block::Filter(Filter {
        placeholder: "Filter memories".to_owned(),
        chips: vec![chip("General", "general"), chip("Projects", "project")],
        current: None,
    });
    vec![
        filter,
        Block::Listing(Listing {
            entries,
            grouping: Grouping::ByGroup,
            fold_in_front: false,
            empty: Some("No memories yet. Agents add them with remember.".to_owned()),
            reorder: None,
            stacked: None,
        }),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Header, remember};

    #[test]
    fn the_list_groups_titles_under_general_and_each_project_without_their_text() {
        let folder = tempfile::tempdir().unwrap();
        let project = store::project_folder("/work/app");
        for (place, title) in [
            (Place::Project(project.clone()), "Use bun"),
            (Place::General, "Tea"),
            (Place::General, "Kettle"),
        ] {
            let header = Header {
                title: title.to_owned(),
                tags: vec!["home".to_owned()],
                updated: "2026-12-08T17:00:00Z".to_owned(),
                by: "claude terminal:a".to_owned(),
                root: None,
            };
            remember(folder.path(), &place, &header, "The private text").unwrap();
        }
        let mut index = Index::default();
        index.rescan(folder.path(), None);
        let drawn = serde_json::to_value(blocks(folder.path(), &index)).unwrap();
        assert!(!drawn.to_string().contains("private text"));
        assert_eq!(drawn[0]["_tag"], "filter");
        let entries = drawn[1]["entries"].as_array().unwrap();
        let shown: Vec<(&str, &str)> = entries
            .iter()
            .map(|each| {
                (
                    each["group"].as_str().unwrap(),
                    each["row"]["label"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            shown,
            [
                ("General", "Kettle"),
                ("General", "Tea"),
                ("app", "Use bun")
            ]
        );
        assert_eq!(entries[0]["open"]["request"], "mozaic:file/show");
        let opened: serde_json::Value =
            serde_json::from_str(entries[0]["open"]["payload"].as_str().unwrap()).unwrap();
        assert_eq!(
            opened["path"],
            folder
                .path()
                .join("general/kettle.md")
                .display()
                .to_string()
        );
    }
}
