use mozaic_catalog::{
    Checkout, DropProgress, DropProgressReply, NoteCheckout, NoteCheckoutReply, NoteCoreChanges,
    NoteCoreChangesReply, NoteProgress, NoteProgressReply, Outcome, Progress, Upstream,
};

use crate::mozaic_devtools::{
    BuildFinished, Building, ChangedFile, FinishedBuild, LastBuild, PullRequest, PullRequestState,
    Review, Settings, TestRun, YourExtension, Yours,
};
use crate::names::{in_days, seconds};

const CATALOG: &str = mozaic_catalog::PACKAGE;
const STREAM: &str = crate::mozaic_devtools::PACKAGE;
const SHOWN: usize = 10;
const CORE_CHANGES_EVERY_MS: u32 = 3000;

fn inside(file: &str, folder: &str) -> String {
    file.find(&format!("{folder}/")).map_or_else(
        || file.to_owned(),
        |start| file[start + folder.len() + 1..].to_owned(),
    )
}

pub fn found(build: &FinishedBuild, folder: &str) -> Vec<String> {
    build
        .problems
        .iter()
        .take(SHOWN)
        .map(|problem| match &problem.at {
            Some(at) => format!(
                "{}:{}:{}: {}",
                inside(&at.file, folder),
                at.line,
                at.column,
                problem.message
            ),
            None => problem.message.clone(),
        })
        .collect()
}

fn warnings(count: usize) -> String {
    match count {
        1 => "1 lint warning".to_owned(),
        many => format!("{many} lint warnings"),
    }
}

fn built(build: &FinishedBuild, folder: &str) -> Outcome {
    let problems = found(build, folder);
    let took = format!("Built in {}", seconds(build.ms.0));
    Outcome {
        ok: build.succeeded,
        said: match (build.succeeded, build.problems.len()) {
            (true, 0) => took,
            (true, count) => format!("{took}, {}", warnings(count)),
            (false, _) => "Its last build failed".to_owned(),
        },
        output: (!problems.is_empty()).then(|| problems.join("\n")),
    }
}

fn tested(run: &TestRun) -> Outcome {
    Outcome {
        ok: run.passed,
        said: run.summary.clone(),
        output: None,
    }
}

fn files(changed: &[ChangedFile]) -> Vec<mozaic_catalog::ChangedFile> {
    changed
        .iter()
        .map(|file| mozaic_catalog::ChangedFile {
            path: file.path.clone(),
            patch: file.patch.clone(),
            added: file.added,
            removed: file.removed,
        })
        .collect()
}

fn said(pull_request: &PullRequest) -> &'static str {
    match (&pull_request.state, &pull_request.review) {
        (PullRequestState::Merged, _) => "Merged",
        (PullRequestState::Closed, _) => "Closed without merging",
        (PullRequestState::Draft, _) => "In draft",
        (PullRequestState::Open, Review::Approved) => "Approved",
        (PullRequestState::Open, Review::ChangesRequested) => "Changes requested",
        (PullRequestState::Open, Review::Waiting) => "Waiting for review",
        (PullRequestState::Open, Review::None) => "Open, not reviewed yet",
    }
}

pub fn of(yours: &YourExtension) -> Progress {
    Progress {
        folder: yours.folder.clone(),
        building: yours.building,
        built: yours.last.as_ref().map(|build| built(build, &yours.folder)),
        tested: yours.tested.as_ref().map(tested),
        changes: yours.changes.as_deref().map(files),
        newer: yours.newer.as_deref().map(files),
        upstream: yours.offered.as_ref().map(|url| Upstream {
            url: url.clone(),
            said: yours
                .pull_request
                .as_ref()
                .map(|seen| said(seen).to_owned()),
        }),
        kept: yours.suggested.map(in_days),
    }
}

async fn noted(progress: Progress) -> Result<(), String> {
    match mozaic_reactor::request(CATALOG, &NoteProgress { progress }).await? {
        NoteProgressReply::Ok { .. } => Ok(()),
        NoteProgressReply::Err { value } => Err(value),
    }
}

async fn dropped(folder: &str) -> Result<(), String> {
    let folder = folder.to_owned();
    match mozaic_reactor::request(CATALOG, &DropProgress { folder }).await? {
        DropProgressReply::Ok { .. } => Ok(()),
        DropProgressReply::Err { value } => Err(value),
    }
}

pub async fn reported(folder: &str) {
    let told = match mozaic_reactor::query(STREAM, &Yours {}) {
        Ok(yours) => match yours.iter().find(|each| each.folder == folder) {
            Some(yours) => noted(of(yours)).await,
            None => dropped(folder).await,
        },
        Err(reason) => Err(reason),
    };
    if let Err(reason) = told {
        eprintln!("couldn't tell the catalog how {folder} is doing: {reason}");
    }
}

fn checked(build: &BuildFinished) -> Outcome {
    Outcome {
        ok: build.succeeded,
        said: if build.succeeded {
            format!("Built in {}", seconds(build.ms.0))
        } else {
            build.summary.clone()
        },
        output: None,
    }
}

async fn noted_checkout() -> Result<(), String> {
    let settings: Settings = mozaic_reactor::settings()?;
    let folder = settings.checkout.trim();
    let checkout = if folder.is_empty() {
        None
    } else {
        Some(Checkout {
            folder: folder.to_owned(),
            building: mozaic_reactor::query(STREAM, &Building {})?,
            built: mozaic_reactor::query(STREAM, &LastBuild {})?
                .as_ref()
                .map(checked),
        })
    };
    match mozaic_reactor::request(CATALOG, &NoteCheckout { checkout }).await? {
        NoteCheckoutReply::Ok { .. } => Ok(()),
        NoteCheckoutReply::Err { value } => Err(value),
    }
}

pub async fn checkout() {
    if let Err(reason) = noted_checkout().await {
        eprintln!("couldn't tell the catalog about the checkout: {reason}");
    }
}

async fn noted_core_changes(checkout: Option<String>) -> Result<(), String> {
    match mozaic_reactor::request(CATALOG, &NoteCoreChanges { checkout }).await? {
        NoteCoreChangesReply::Ok { .. } => Ok(()),
        NoteCoreChangesReply::Err { value } => Err(value),
    }
}

pub async fn follow_core_changes(sdk: String) {
    let home = std::env::var("HOME").unwrap_or_default();
    let mut told: Option<Option<String>> = None;
    loop {
        match mozaic_reactor::settings::<Settings>() {
            Ok(settings) => {
                let now = crate::checkout::core_root(&settings, &sdk, &home);
                if told.as_ref() != Some(&now) {
                    match noted_core_changes(now.clone()).await {
                        Ok(()) => told = Some(now),
                        Err(reason) => {
                            eprintln!("couldn't tell the catalog where core changes go: {reason}");
                        }
                    }
                }
            }
            Err(reason) => eprintln!("reading Core changes: {reason}"),
        }
        mozaic_reactor::sleep(CORE_CHANGES_EVERY_MS).await;
    }
}

pub async fn all() {
    let yours = match mozaic_reactor::query(STREAM, &Yours {}) {
        Ok(yours) => yours,
        Err(reason) => return eprintln!("couldn't list your extensions for the catalog: {reason}"),
    };
    for each in &yours {
        if let Err(reason) = noted(of(each)).await {
            eprintln!(
                "couldn't tell the catalog how {} is doing: {reason}",
                each.folder
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use mozaic_common::ContentRef;
    use mozaic_wit_json::U64;

    use super::*;
    use crate::mozaic_devtools::{Location, Problem};

    fn yours() -> YourExtension {
        YourExtension {
            name: "git".into(),
            folder: "/me/extensions/git".into(),
            building: false,
            last: None,
            tested: None,
            offered: None,
            pull_request: None,
            changes: None,
            newer: None,
            kept_since: None,
            suggested: None,
        }
    }

    #[test]
    fn how_long_a_change_was_kept_is_told_once_mozaic_suggested_offering_it() {
        assert_eq!(of(&yours()).kept, None);
        let suggested = YourExtension {
            suggested: Some(8),
            ..yours()
        };
        assert_eq!(of(&suggested).kept.as_deref(), Some("8 days"));
    }

    #[test]
    fn a_failed_build_says_where_and_a_pull_request_says_what_github_said() {
        let failing = YourExtension {
            last: Some(FinishedBuild {
                succeeded: false,
                problems: vec![Problem {
                    message: "expected `Row`, found `Action`".into(),
                    at: Some(Location {
                        file: "/me/extensions/git/src/page.rs".into(),
                        line: 146,
                        column: 9,
                    }),
                }],
                ms: U64(1200),
            }),
            tested: Some(TestRun {
                passed: true,
                summary: "test result: ok. 5 passed".into(),
            }),
            offered: Some("https://github.com/autumn-air/mozaic/pull/142".into()),
            pull_request: Some(PullRequest {
                url: "https://github.com/autumn-air/mozaic/pull/142".into(),
                title: "git: say the remote".into(),
                state: PullRequestState::Open,
                review: Review::Waiting,
            }),
            changes: Some(vec![ChangedFile {
                path: "src/prompt.rs".into(),
                patch: ContentRef {
                    hash: "abc".into(),
                    bytes: U64(10),
                },
                added: 9,
                removed: 3,
            }]),
            ..yours()
        };
        let progress = of(&failing);
        let built = progress.built.unwrap();
        assert!(!built.ok);
        assert_eq!(built.said, "Its last build failed");
        assert_eq!(
            built.output.as_deref(),
            Some("src/page.rs:146:9: expected `Row`, found `Action`")
        );
        let symlinked = FinishedBuild {
            succeeded: true,
            problems: vec![Problem {
                message: "`me:git/seen` has no doc comment (docs)".into(),
                at: Some(Location {
                    file: "/private/me/extensions/git/wit/git.wit".into(),
                    line: 9,
                    column: 3,
                }),
            }],
            ms: U64(4200),
        };
        let warned = of(&YourExtension {
            last: Some(symlinked),
            ..yours()
        })
        .built
        .unwrap();
        assert_eq!(warned.said, "Built in 4.2 s, 1 lint warning");
        assert_eq!(
            warned.output.as_deref(),
            Some("wit/git.wit:9:3: `me:git/seen` has no doc comment (docs)")
        );
        assert_eq!(progress.tested.unwrap().said, "test result: ok. 5 passed");
        assert_eq!(progress.changes.unwrap()[0].added, 9);
        assert_eq!(progress.newer, None);
        assert_eq!(
            progress.upstream.unwrap().said.as_deref(),
            Some("Waiting for review")
        );
    }

    #[test]
    fn a_build_that_worked_says_how_long_it_took() {
        let built = of(&YourExtension {
            last: Some(FinishedBuild {
                succeeded: true,
                problems: Vec::new(),
                ms: U64(219),
            }),
            ..yours()
        })
        .built
        .unwrap();
        assert_eq!(
            (built.ok, built.said.as_str(), built.output),
            (true, "Built in 219 ms", None)
        );
    }
}
