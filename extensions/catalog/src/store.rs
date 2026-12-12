use crate::mozaic_catalog::{Store, StoreEntry};

const SECTION: &str = "## Extensions";
const GITHUB: &str = "https://github.com/";
const RAW: &str = "https://raw.githubusercontent.com";
const RAW_HOST: &str = "raw.githubusercontent.com";
pub const ABOUT_FILE: &str = "ABOUT.md";
pub const LISTING_STEPS: &str =
    "https://github.com/autumn-air/mozaic/blob/main/docs/extensions/store.md#get-yours-listed";

#[derive(Debug, PartialEq, Eq)]
pub enum View<'a> {
    Installed,
    Store,
    Entry(&'a str),
}

const STORE: &str = ":store";
const ENTRY: &str = ":store:";

pub fn view_of(pkg: Option<&str>) -> View<'_> {
    match pkg {
        Some(STORE) => View::Store,
        Some(entry) => entry
            .strip_prefix(ENTRY)
            .map_or(View::Installed, View::Entry),
        None => View::Installed,
    }
}

pub fn store_pkg() -> String {
    STORE.to_owned()
}

pub fn entry_pkg(link: &str) -> String {
    format!("{ENTRY}{link}")
}

fn entry(line: &str) -> Option<StoreEntry> {
    let rest = line
        .trim_start()
        .strip_prefix("- ")
        .or_else(|| line.trim_start().strip_prefix("* "))?;
    let (name, rest) = rest.strip_prefix('[')?.split_once("](")?;
    let (link, rest) = rest.split_once(')')?;
    let linked = link.starts_with("https://") || link.starts_with("http://");
    (linked && !name.trim().is_empty()).then(|| StoreEntry {
        name: name.trim().to_owned(),
        link: link.trim().to_owned(),
        summary: rest.trim_start().trim_start_matches(':').trim().to_owned(),
    })
}

pub fn entries(markdown: &str) -> Vec<StoreEntry> {
    let listed = markdown
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case(SECTION));
    let mut inside = !listed;
    let mut found = Vec::new();
    for line in markdown.lines() {
        if line.starts_with('#') {
            inside = !listed || line.trim().eq_ignore_ascii_case(SECTION);
        } else if inside {
            found.extend(entry(line));
        }
    }
    found
}

fn repo_of(link: &str) -> Option<(&str, &str)> {
    let path = link.strip_prefix(GITHUB)?;
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    Some((owner, repo.strip_suffix(".git").unwrap_or(repo)))
}

pub fn owner_of(link: &str) -> Option<&str> {
    repo_of(link).map(|(owner, _)| owner)
}

pub fn about_url(link: &str) -> Option<String> {
    let (owner, repo) = repo_of(link)?;
    Some(format!("{RAW}/{owner}/{repo}/HEAD/{ABOUT_FILE}"))
}

pub fn without_pictures(markdown: &str) -> String {
    markdown
        .lines()
        .filter(|line| !line.trim_start().starts_with("!["))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

pub fn settled(before: &[Store], read: Vec<Store>) -> Vec<Store> {
    read.into_iter()
        .map(|store| {
            match (
                &store.failed,
                before.iter().find(|old| old.url == store.url),
            ) {
                (Some(_), Some(old)) => Store {
                    entries: old.entries.clone(),
                    ..store
                },
                _ => store,
            }
        })
        .collect()
}

pub fn label_of(url: &str) -> String {
    let bare = url.split_once("://").map_or(url, |(_, rest)| rest);
    let mut parts = bare.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(RAW_HOST), Some(owner), Some(repo)) => format!("{owner}/{repo}"),
        _ => bare.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "# Extension store\n\n- [not-listed](https://example.com/x): above the list.\n\n## Extensions\n\n- [pr-board](https://github.com/jlee/pr-board): your open pull requests as a board in a sidebar.\n* [port-names](https://github.com/mira-k/port-names.git) : names each port.\n- [no-link]: nothing to open\n- [local](file:///tmp/x): not a web link\n\n## Get yours listed\n\n- [pr-board](https://github.com/you/pr-board): an example.\n";

    #[test]
    fn a_store_page_lists_the_lines_under_its_extensions_heading_only() {
        let names: Vec<String> = entries(PAGE).into_iter().map(|each| each.name).collect();
        assert_eq!(names, ["pr-board", "port-names"]);
        let first = &entries(PAGE)[0];
        assert_eq!(first.link, "https://github.com/jlee/pr-board");
        assert_eq!(
            first.summary,
            "your open pull requests as a board in a sidebar."
        );
        assert_eq!(entries(PAGE)[1].summary, "names each port.");
    }

    #[test]
    fn a_page_without_an_extensions_heading_lists_every_line_and_an_empty_one_lists_none() {
        let bare = "- [a](https://github.com/x/a): one.\n- [b](https://github.com/x/b): two.";
        assert_eq!(entries(bare).len(), 2);
        let empty = "## Extensions\n\nNo extensions are listed yet. Yours could be the first.\n";
        assert!(entries(empty).is_empty());
        assert!(entries("").is_empty());
    }

    #[test]
    fn the_owner_and_about_file_come_from_a_github_link() {
        assert_eq!(owner_of("https://github.com/jlee/pr-board"), Some("jlee"));
        assert_eq!(
            owner_of("https://github.com/mira-k/port-names.git/"),
            Some("mira-k")
        );
        assert_eq!(owner_of("https://github.com/jlee"), None);
        assert_eq!(owner_of("https://gitlab.com/jlee/pr-board"), None);
        assert_eq!(
            about_url("https://github.com/mira-k/port-names.git").as_deref(),
            Some("https://raw.githubusercontent.com/mira-k/port-names/HEAD/ABOUT.md")
        );
        assert_eq!(about_url("https://example.com/a/b"), None);
    }

    #[test]
    fn a_store_is_named_by_its_repository_or_its_address() {
        assert_eq!(
            label_of(
                "https://raw.githubusercontent.com/autumn-air/mozaic/main/docs/extensions/store.md"
            ),
            "autumn-air/mozaic"
        );
        assert_eq!(label_of("file:///tmp/mine.md"), "/tmp/mine.md");
    }

    #[test]
    fn a_page_that_cannot_be_read_keeps_the_entries_it_listed_before() {
        let listed = |url: &str, name: &str, failed: Option<&str>| Store {
            url: url.to_owned(),
            entries: vec![StoreEntry {
                name: name.to_owned(),
                link: format!("https://github.com/x/{name}"),
                summary: String::new(),
            }],
            failed: failed.map(str::to_owned),
        };
        let before = [listed("a", "old", None), listed("b", "kept", None)];
        let read = vec![
            Store {
                entries: Vec::new(),
                ..listed("a", "", Some("offline"))
            },
            listed("b", "new", None),
            Store {
                entries: Vec::new(),
                ..listed("c", "", Some("offline"))
            },
        ];
        let settled = settled(&before, read);
        let names: Vec<Vec<&str>> = settled
            .iter()
            .map(|store| {
                store
                    .entries
                    .iter()
                    .map(|entry| entry.name.as_str())
                    .collect()
            })
            .collect();
        assert_eq!(names, [vec!["old"], vec!["new"], vec![]]);
        assert_eq!(settled[0].failed.as_deref(), Some("offline"));
    }

    #[test]
    fn an_about_loses_its_picture_lines_until_remote_pictures_are_shown() {
        let about = "Shows pull requests.\n\n![board](screenshots/board.png \"The board\")\n\nAdd it and open it.";
        assert_eq!(
            without_pictures(about),
            "Shows pull requests.\n\n\nAdd it and open it."
        );
    }

    #[test]
    fn the_view_comes_from_what_the_app_shows() {
        assert_eq!(view_of(None), View::Installed);
        assert_eq!(view_of(Some("mozaic:git")), View::Installed);
        assert_eq!(view_of(Some(":store")), View::Store);
        let link = "https://github.com/jlee/pr-board";
        assert_eq!(view_of(Some(&entry_pkg(link))), View::Entry(link));
    }
}
