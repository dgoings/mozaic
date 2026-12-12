use std::path::Path;

use mozaic_ui::{
    Action, Banner, Block, Diff, Does, Entry, Fact, Facts, SectionHeading, Sent, Tone,
};
use serde_json::json;

use crate::mozaic_catalog::{ChangedFile, Extension, Progress, Source};
use crate::page::{Part, part_pkg};

const TEST: &str = "mozaic:devtools/run-tests";
const OFFER: &str = "mozaic:devtools/offer-upstream";
const FIX: &str = "mozaic:devtools/fix";
const MERGE: &str = "mozaic:devtools/merge";
const RESET: &str = "mozaic:devtools/reset";
const CHANGE: &str = "mozaic:devtools/change-copy";
const SHOW: &str = "show";
const SHOW_REQUEST: &str = "mozaic:catalog/show";
const OPEN_AT: &str = "mozaic:file/open-at";
const SPOTS: usize = 5;

pub fn folder_name(folder: &str) -> &str {
    Path::new(folder)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(folder)
}

pub fn of<'a>(extension: &Extension, progress: &'a [Progress]) -> Option<&'a Progress> {
    if extension.source == Source::Shipped {
        return None;
    }
    let name = folder_name(&extension.folder);
    progress
        .iter()
        .find(|each| folder_name(&each.folder) == name)
}

pub fn needs(progress: &Progress) -> Option<(Tone, &'static str)> {
    if progress.built.as_ref().is_some_and(|built| !built.ok) {
        return Some((Tone::Bad, "Its last build failed"));
    }
    if progress.tested.as_ref().is_some_and(|tested| !tested.ok) {
        return Some((Tone::Bad, "Tests failed"));
    }
    if progress
        .newer
        .as_ref()
        .is_some_and(|newer| !newer.is_empty())
    {
        return Some((Tone::Warn, "Mozaic's update to merge"));
    }
    None
}

fn asking(label: &str, request: &str, name: &str, confirm: Option<String>) -> Action {
    Action {
        label: label.to_owned(),
        request: request.to_owned(),
        payload: json!({ "name": name }).to_string(),
        strm: None,
        confirm,
    }
}

pub fn changed(progress: &Progress) -> bool {
    progress
        .changes
        .as_ref()
        .is_some_and(|files| !files.is_empty())
}

pub struct Buttons {
    pub primary: Action,
    pub beside: Vec<Action>,
}

pub fn buttons(extension: &Extension, progress: &Progress) -> Buttons {
    let name = folder_name(&extension.folder);
    let failing = needs(progress).is_some_and(|(tone, _)| tone == Tone::Bad);
    let offerable =
        extension.replaces_shipped && progress.upstream.is_none() && !failing && changed(progress);
    let change = asking("Change it with your agent…", CHANGE, name, None);
    if !offerable {
        return Buttons {
            primary: change,
            beside: Vec::new(),
        };
    }
    let offer = asking("Offer it back…", OFFER, name, None);
    if progress.kept.is_some() {
        Buttons {
            primary: offer,
            beside: vec![change],
        }
    } else {
        Buttons {
            primary: change,
            beside: vec![offer],
        }
    }
}

pub fn menu(extension: &Extension, progress: &Progress) -> Vec<Entry> {
    let pull_request = progress.upstream.iter().map(|upstream| Entry {
        label: "View pull request".to_owned(),
        description: upstream.said.clone(),
        current: false,
        does: Does::Link {
            value: upstream.url.clone(),
        },
        fold: None,
    });
    let undo = extension.replaces_shipped.then(|| Entry {
        label: "Undo your changes…".to_owned(),
        description: None,
        current: false,
        does: Does::Request(Sent {
            request: SHOW.to_owned(),
            payload: json!({ "pkg": part_pkg(Part::Undo, &extension.pkg) }).to_string(),
        }),
        fold: None,
    });
    pull_request.chain(undo).collect()
}

fn summary(files: &[ChangedFile]) -> String {
    let added: u32 = files.iter().map(|file| file.added).sum();
    let removed: u32 = files.iter().map(|file| file.removed).sum();
    let count = match files.len() {
        1 => "1 file".to_owned(),
        many => format!("{many} files"),
    };
    format!("{count}, +{added} −{removed}")
}

fn spots(output: &str, folder: &str) -> Vec<Action> {
    output
        .lines()
        .filter_map(|line| {
            let (place, _) = line.split_once(": ")?;
            let mut parts = place.rsplitn(3, ':');
            parts.next()?.parse::<u32>().ok()?;
            let line: u32 = parts.next()?.parse().ok()?;
            let path = Path::new(folder).join(parts.next()?);
            Some(Action {
                label: format!("Open {place}"),
                request: OPEN_AT.to_owned(),
                payload: json!({ "path": path, "line": line }).to_string(),
                strm: None,
                confirm: None,
            })
        })
        .take(SPOTS)
        .collect()
}

pub fn banners(extension: &Extension, title: &str, progress: &Progress) -> Vec<Block> {
    let name = folder_name(&extension.folder);
    let fix = || Some(asking("Fix it with your agent", FIX, name, None));
    let opening = |output: &Option<String>| {
        output
            .as_deref()
            .map_or_else(Vec::new, |output| spots(output, &extension.folder))
    };
    let failed = match (&progress.built, &progress.tested) {
        (Some(built), _) if !built.ok => Some(Banner {
            tone: Tone::Bad,
            title: built.said.clone(),
            detail: None,
            output: built.output.clone(),
            primary: fix(),
            actions: opening(&built.output),
        }),
        (_, Some(tested)) if !tested.ok => Some(Banner {
            tone: Tone::Bad,
            title: "Tests failed".to_owned(),
            detail: Some(tested.said.clone()),
            output: tested.output.clone(),
            primary: fix(),
            actions: Vec::new(),
        }),
        (Some(built), _) if built.output.is_some() => Some(Banner {
            tone: Tone::Warn,
            title: built.said.clone(),
            detail: None,
            output: built.output.clone(),
            primary: None,
            actions: opening(&built.output),
        }),
        _ => None,
    };
    let newer = progress
        .newer
        .as_ref()
        .filter(|newer| !newer.is_empty())
        .map(|newer| Banner {
            tone: Tone::Warn,
            title: format!("Mozaic's {title} changed since you copied it"),
            detail: Some(format!(
                "{}. Your agent can merge it into your copy, keeping your changes.",
                summary(newer)
            )),
            output: None,
            primary: Some(asking("Merge with your agent", MERGE, name, None)),
            actions: Vec::new(),
        });
    failed.into_iter().chain(newer).map(Block::Banner).collect()
}

fn fact(label: &str, value: String, tone: Tone) -> Fact {
    Fact {
        label: label.to_owned(),
        value,
        tone: Some(tone),
        quoted: None,
        detail: None,
        was: None,
        change: None,
    }
}

pub fn copy(extension: &Extension, title: &str, progress: &Progress) -> Vec<Block> {
    let build = match (&progress.built, progress.building) {
        (_, true) => fact("Build", "Building…".to_owned(), Tone::Info),
        (Some(built), false) => {
            let tone = match (built.ok, &built.output) {
                (false, _) => Tone::Bad,
                (true, Some(_)) => Tone::Warn,
                (true, None) => Tone::Ok,
            };
            fact("Build", built.said.clone(), tone)
        }
        (None, false) => fact("Build", "Not built yet".to_owned(), Tone::Idle),
    };
    let tests = match &progress.tested {
        Some(tested) if tested.ok => fact("Tests", tested.said.clone(), Tone::Ok),
        Some(_) => fact("Tests", "Failed".to_owned(), Tone::Bad),
        None => fact("Tests", "Not run yet".to_owned(), Tone::Idle),
    };
    let mut facts = vec![build, tests];
    if extension.replaces_shipped {
        facts.push(match progress.changes.as_deref() {
            Some(files) if !files.is_empty() => fact("Changes", summary(files), Tone::Info),
            _ => fact("Changes", "None yet".to_owned(), Tone::Idle),
        });
        facts.extend(progress.upstream.iter().map(|upstream| {
            fact(
                "Offered",
                upstream
                    .said
                    .clone()
                    .unwrap_or_else(|| "Sent for review".to_owned()),
                Tone::Info,
            )
        }));
    }
    facts.extend(
        progress
            .kept
            .iter()
            .filter(|_| extension.replaces_shipped && progress.upstream.is_none())
            .map(|kept| {
                fact(
                    "Kept",
                    format!("You've kept this change for {kept}."),
                    Tone::Info,
                )
            }),
    );
    let name = folder_name(&extension.folder);
    let seeing = (extension.replaces_shipped && changed(progress)).then(|| {
        Block::Action(Action {
            label: "See your changes".to_owned(),
            request: SHOW_REQUEST.to_owned(),
            payload: json!({ "pkg": part_pkg(Part::Changes, &extension.pkg) }).to_string(),
            strm: None,
            confirm: None,
        })
    });
    banners(extension, title, progress)
        .into_iter()
        .chain([Block::Facts(Facts {
            title: "Your copy".to_owned(),
            facts,
            rows: Some(true),
        })])
        .chain([Block::Action(asking("Test", TEST, name, None))])
        .chain(seeing)
        .collect()
}

fn diff(file: &ChangedFile, folder: &str) -> Block {
    Block::Diff(Diff {
        path: file.path.clone(),
        patch: file.patch.hash.clone(),
        added: file.added,
        removed: file.removed,
        exact: true,
        folder: Some(folder.to_owned()),
    })
}

fn heading(value: String) -> Block {
    Block::Heading { value }
}

fn section(title: String, files: &[ChangedFile]) -> Block {
    Block::Section(SectionHeading {
        title,
        count: Some(summary(files)),
        folds: u32::try_from(files.len()).ok(),
        closed: None,
        sort: None,
        actions: Vec::new(),
    })
}

pub fn changes(extension: &Extension, title: &str, progress: &Progress) -> Vec<Block> {
    let mut blocks = match progress.changes.as_deref() {
        Some(files) if !files.is_empty() => {
            std::iter::once(section("Your changes".to_owned(), files))
                .chain(files.iter().map(|file| diff(file, &extension.folder)))
                .collect()
        }
        _ => vec![Block::Text {
            value: format!("Your copy is the same as Mozaic's {title} so far."),
        }],
    };
    if let Some(newer) = progress.newer.as_deref().filter(|newer| !newer.is_empty()) {
        blocks.push(section(
            format!("What Mozaic's {title} changed since you copied it"),
            newer,
        ));
        blocks.extend(newer.iter().map(|file| diff(file, &extension.folder)));
    }
    blocks
}

pub fn undo(extension: &Extension, title: &str) -> Vec<Block> {
    let name = folder_name(&extension.folder);
    vec![
        heading(format!("Undo your changes to {title}")),
        Block::Text {
            value: format!(
                "Your copy of {title}, with the changes you made, moves to the Trash, and Mozaic's {title} runs again. You can take it back out of the Trash."
            ),
        },
        Block::Action(asking("Move my copy to the Trash", RESET, name, None)),
    ]
}

#[cfg(test)]
mod tests {
    use mozaic_common::ContentRef;
    use mozaic_wit_json::U64;

    use super::*;
    use crate::mozaic_catalog::{Outcome, Upstream};

    fn copy() -> Extension {
        Extension {
            pkg: "mozaic:git".into(),
            version: "0.1.0".into(),
            description: None,
            source: Source::Yours,
            replaces_shipped: true,
            folder: "/me/extensions/git".into(),
            reactor: true,
            facts: Vec::new(),
            requests: Vec::new(),
            queries: Vec::new(),
            hears: Vec::new(),
            settings: false,
            apps: Vec::new(),
            scratches: Vec::new(),
            tools: Vec::new(),
            uses: Vec::new(),
            icon: None,
            color: None,
        }
    }

    fn outcome(ok: bool, said: &str) -> Option<Outcome> {
        Some(Outcome {
            ok,
            said: said.into(),
            output: None,
        })
    }

    fn file(path: &str, added: u32, removed: u32) -> ChangedFile {
        ChangedFile {
            path: path.into(),
            patch: ContentRef {
                hash: format!("{path}-patch"),
                bytes: U64(1),
            },
            added,
            removed,
        }
    }

    fn progress() -> Progress {
        Progress {
            folder: "/Users/me/.config/mozaic/extensions/git".into(),
            building: false,
            built: outcome(true, "Built in 219 ms"),
            tested: outcome(true, "test result: ok. 5 passed"),
            changes: Some(vec![file("src/prompt.rs", 9, 3)]),
            newer: Some(Vec::new()),
            upstream: None,
            kept: None,
        }
    }

    fn button_labels(extension: &Extension, progress: &Progress) -> (String, Vec<String>) {
        let shown = buttons(extension, progress);
        (
            shown.primary.label,
            shown
                .beside
                .into_iter()
                .map(|button| button.label)
                .collect(),
        )
    }

    fn change_beside(offer: bool) -> (String, Vec<String>) {
        (
            "Change it with your agent…".to_owned(),
            offer
                .then(|| "Offer it back…".to_owned())
                .into_iter()
                .collect(),
        )
    }

    fn offer_beside() -> (String, Vec<String>) {
        (
            "Offer it back…".to_owned(),
            vec!["Change it with your agent…".to_owned()],
        )
    }

    fn banner_titles(blocks: &[Block]) -> Vec<(Tone, String, Option<String>)> {
        blocks
            .iter()
            .filter_map(|block| match block {
                Block::Banner(banner) => Some((
                    banner.tone,
                    banner.title.clone(),
                    banner.primary.as_ref().map(|primary| primary.label.clone()),
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn progress_is_found_by_its_folder_name_and_only_for_yours() {
        let progress = [progress()];
        assert!(of(&copy(), &progress).is_some());
        let shipped = Extension {
            source: Source::Shipped,
            ..copy()
        };
        assert!(of(&shipped, &progress).is_none());
        let other = Extension {
            folder: "/me/extensions/web".into(),
            ..copy()
        };
        assert!(of(&other, &progress).is_none());
    }

    #[test]
    fn a_copy_that_passes_is_tested_and_offered_beside_change_it_and_once_offered_links_its_pull_request()
     {
        assert_eq!(needs(&progress()), None);
        assert_eq!(button_labels(&copy(), &progress()), change_beside(true));
        let untouched = Progress {
            changes: Some(Vec::new()),
            ..progress()
        };
        assert_eq!(button_labels(&copy(), &untouched), change_beside(false));
        assert!(banners(&copy(), "git", &progress()).is_empty());
        let offered = Progress {
            upstream: Some(Upstream {
                url: "https://github.com/autumn-air/mozaic/pull/142".into(),
                said: Some("Waiting for review".into()),
            }),
            ..progress()
        };
        assert_eq!(button_labels(&copy(), &offered), change_beside(false));
        let entries = menu(&copy(), &offered);
        assert_eq!(entries[0].label, "View pull request");
        assert_eq!(
            entries[0].description.as_deref(),
            Some("Waiting for review")
        );
        let own = Extension {
            replaces_shipped: false,
            ..copy()
        };
        assert_eq!(button_labels(&own, &progress()), change_beside(false));
    }

    #[test]
    fn a_failure_needs_you_first_with_your_agent_to_fix_it_and_holds_back_the_offer() {
        let failing = Progress {
            tested: outcome(false, "mozaic test: cargo build for wasm32 failed"),
            newer: Some(vec![file("src/lib.rs", 30, 8)]),
            ..progress()
        };
        assert_eq!(needs(&failing), Some((Tone::Bad, "Tests failed")));
        assert_eq!(button_labels(&copy(), &failing), change_beside(false));
        assert_eq!(
            banner_titles(&banners(&copy(), "git", &failing)),
            [
                (
                    Tone::Bad,
                    "Tests failed".into(),
                    Some("Fix it with your agent".into())
                ),
                (
                    Tone::Warn,
                    "Mozaic's git changed since you copied it".into(),
                    Some("Merge with your agent".into())
                ),
            ]
        );
        let broken = Progress {
            built: Some(Outcome {
                ok: false,
                said: "Its last build failed".into(),
                output: Some("src/page.rs:146:9: expected `Row`".into()),
            }),
            ..failing
        };
        assert_eq!(needs(&broken), Some((Tone::Bad, "Its last build failed")));
        let Block::Banner(first) = &banners(&copy(), "git", &broken)[0] else {
            panic!("a banner")
        };
        assert_eq!(
            first.output.as_deref(),
            Some("src/page.rs:146:9: expected `Row`")
        );
        assert_eq!(
            first
                .actions
                .iter()
                .map(|open| (open.label.as_str(), open.payload.as_str()))
                .collect::<Vec<_>>(),
            [(
                "Open src/page.rs:146:9",
                r#"{"line":146,"path":"/me/extensions/git/src/page.rs"}"#
            )]
        );
        let warned = Progress {
            built: Some(Outcome {
                ok: true,
                said: "Built in 4.2 s, 1 lint warning".into(),
                output: Some("wit/git.wit:9:3: `me:git/seen` has no doc comment (docs)".into()),
            }),
            ..progress()
        };
        assert_eq!(needs(&warned), None);
        assert_eq!(
            banner_titles(&banners(&copy(), "git", &warned)),
            [(Tone::Warn, "Built in 4.2 s, 1 lint warning".into(), None)]
        );
        let merging = Progress {
            newer: Some(vec![file("src/lib.rs", 30, 8)]),
            ..progress()
        };
        assert_eq!(
            needs(&merging),
            Some((Tone::Warn, "Mozaic's update to merge"))
        );
    }

    #[test]
    fn your_copy_says_how_each_part_went_and_changes_show_both_diffs_and_undo_waits_for_its_page() {
        let building = Progress {
            building: true,
            newer: Some(vec![file("src/lib.rs", 30, 8)]),
            ..progress()
        };
        let blocks = copy_blocks(&building);
        let Some(Block::Facts(status)) =
            blocks.iter().find(|block| matches!(block, Block::Facts(_)))
        else {
            panic!("facts")
        };
        assert_eq!(status.title, "Your copy");
        let said: Vec<(&str, &str)> = status
            .facts
            .iter()
            .map(|fact| (fact.label.as_str(), fact.value.as_str()))
            .collect();
        assert_eq!(
            said,
            [
                ("Build", "Building…"),
                ("Tests", "test result: ok. 5 passed"),
                ("Changes", "1 file, +9 −3"),
            ]
        );
        let shown: Vec<String> = changes(&copy(), "git", &building)
            .iter()
            .map(|block| match block {
                Block::Heading { value } => value.clone(),
                Block::Section(section) => format!(
                    "[section {}: {} folding {:?}]",
                    section.title,
                    section.count.clone().unwrap_or_default(),
                    section.folds
                ),
                Block::Diff(diff) => format!("[diff {}]", diff.path),
                _ => "?".into(),
            })
            .collect();
        assert_eq!(
            shown,
            [
                "[section Your changes: 1 file, +9 −3 folding Some(1)]",
                "[diff src/prompt.rs]",
                "[section What Mozaic's git changed since you copied it: 1 file, +30 −8 folding Some(1)]",
                "[diff src/lib.rs]",
            ]
        );
        let menu: Vec<(String, Option<String>)> = menu(&copy(), &progress())
            .into_iter()
            .map(|entry| match entry.does {
                Does::Request(sent) => (entry.label, Some(sent.payload)),
                _ => (entry.label, None),
            })
            .collect();
        assert_eq!(
            menu,
            [(
                "Undo your changes…".to_owned(),
                Some(r#"{"pkg":":undo:mozaic:git"}"#.to_owned())
            )]
        );
    }

    fn kept_said(progress: &Progress) -> Option<String> {
        let blocks = copy_blocks(progress);
        let Some(Block::Facts(status)) =
            blocks.iter().find(|block| matches!(block, Block::Facts(_)))
        else {
            panic!("facts")
        };
        status
            .facts
            .iter()
            .find(|fact| fact.label == "Kept")
            .map(|fact| fact.value.clone())
    }

    #[test]
    fn a_change_kept_a_week_makes_offer_it_back_the_main_button_until_it_is_offered() {
        assert_eq!(kept_said(&progress()), None);
        let kept = Progress {
            kept: Some("8 days".into()),
            ..progress()
        };
        assert_eq!(button_labels(&copy(), &kept), offer_beside());
        assert_eq!(
            kept_said(&kept).as_deref(),
            Some("You've kept this change for 8 days.")
        );
        let offered = Progress {
            upstream: Some(Upstream {
                url: "https://github.com/autumn-air/mozaic/pull/142".into(),
                said: None,
            }),
            ..kept
        };
        assert_eq!(kept_said(&offered), None);
    }

    #[test]
    fn once_offered_the_card_says_offered_with_what_github_said_or_that_it_was_sent() {
        let offered = |said: Option<&str>| Progress {
            upstream: Some(Upstream {
                url: "https://github.com/autumn-air/mozaic/pull/142".into(),
                said: said.map(Into::into),
            }),
            ..progress()
        };
        let card = |progress: &Progress| -> Vec<(String, String)> {
            let blocks = copy_blocks(progress);
            let Some(Block::Facts(status)) =
                blocks.iter().find(|block| matches!(block, Block::Facts(_)))
            else {
                panic!("facts")
            };
            status
                .facts
                .iter()
                .skip(3)
                .map(|fact| (fact.label.clone(), fact.value.clone()))
                .collect()
        };
        assert_eq!(
            card(&offered(Some("Waiting for review"))),
            [("Offered".to_owned(), "Waiting for review".to_owned())]
        );
        assert_eq!(
            card(&offered(None)),
            [("Offered".to_owned(), "Sent for review".to_owned())]
        );
    }

    fn copy_blocks(progress: &Progress) -> Vec<Block> {
        super::copy(&copy(), "git", progress)
    }
}
