use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::mozaic_memory::{Memory, Recalled, Scope};
use crate::store::{self, GENERAL, MOST_FILE, MOST_TEXT, PROJECTS, Place};

pub const MOST_FILES: usize = 2_000;
pub const MOST_RECALLED: usize = 10;
pub const MOST_RECALL_TEXT: usize = 8 * 1024;
pub const MOST_LISTED: usize = 200;
const MOST_WORD: usize = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stamp {
    len: u64,
    modified: u128,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub title: String,
    pub tags: Vec<String>,
    pub updated: String,
    pub hash: String,
    pub text: String,
    pub cut: bool,
    words: HashSet<String>,
    stamp: Stamp,
}

#[derive(Default)]
pub struct Index {
    entries: BTreeMap<String, Entry>,
}

pub fn words(text: &str) -> HashSet<String> {
    text.split(|each: char| !each.is_alphanumeric())
        .filter(|word| word.chars().count() >= 2 && word.len() <= MOST_WORD)
        .map(str::to_lowercase)
        .collect()
}

fn cut_at(text: &str, most: usize) -> &str {
    if text.len() <= most {
        return text;
    }
    let mut end = most;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

pub fn stamp(path: &Path) -> Option<Stamp> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let modified = metadata
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |at| at.as_nanos());
    Some(Stamp {
        len: metadata.len(),
        modified,
    })
}

pub fn read(path: &Path) -> Option<Entry> {
    let stamp = stamp(path)?;
    if stamp.len > MOST_FILE {
        return None;
    }
    let mut start = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(MOST_TEXT as u64)
        .read_to_end(&mut start)
        .ok()?;
    let hash = if stamp.len as usize > start.len() {
        store::hash_of_file(path).ok()?
    } else {
        store::hash(&start)
    };
    let cut = stamp.len as usize > start.len();
    let text = String::from_utf8_lossy(&start);
    let parsed = store::parse(&text);
    let title = parsed.title.unwrap_or_else(|| store::stem(path));
    let words = words(&format!(
        "{title} {} {}",
        parsed.tags.join(" "),
        parsed.body
    ));
    Some(Entry {
        title,
        tags: parsed.tags,
        updated: parsed.updated.unwrap_or_default(),
        hash,
        text: parsed.body,
        cut,
        words,
        stamp,
    })
}

fn markdown_in(folder: &Path, found: &mut Vec<PathBuf>) {
    let Ok(listed) = std::fs::read_dir(folder) else {
        return;
    };
    let mut files: Vec<PathBuf> = listed
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "md")
                && !path
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with('.'))
        })
        .collect();
    files.sort();
    let room = MOST_FILES.saturating_sub(found.len());
    found.extend(files.into_iter().take(room));
}

pub fn listed(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    markdown_in(&folder.join(GENERAL), &mut found);
    let Ok(projects) = std::fs::read_dir(folder.join(PROJECTS)) else {
        return found;
    };
    let mut projects: Vec<PathBuf> = projects
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .map(|entry| entry.path())
        .collect();
    projects.sort();
    for project in projects {
        if found.len() >= MOST_FILES {
            break;
        }
        markdown_in(&project, &mut found);
    }
    found
}

pub fn reported(folder: &Path, changed: &[String]) -> Option<BTreeSet<String>> {
    let mut folders = BTreeSet::new();
    for each in changed {
        let relative = Path::new(each)
            .strip_prefix(folder)
            .map(|inside| inside.display().to_string())
            .unwrap_or_default();
        if relative.starts_with(".git") || relative.starts_with(store::TRASH) {
            continue;
        }
        if relative.is_empty() || relative == PROJECTS {
            return None;
        }
        folders.insert(relative);
    }
    Some(folders)
}

fn parent_of(relative: &str) -> &str {
    relative.rsplit_once('/').map_or("", |(parent, _)| parent)
}

fn visible(place: &Place, project: Option<&str>) -> bool {
    match place {
        Place::General => true,
        Place::Project(name) => Some(name.as_str()) == project,
    }
}

fn scope_of(place: &Place) -> (Scope, Option<String>) {
    match place {
        Place::General => (Scope::General, None),
        Place::Project(name) => (Scope::Project, Some(store::project_name(name).to_owned())),
    }
}

impl Index {
    pub fn entries(&self) -> impl Iterator<Item = (&String, &Entry)> {
        self.entries.iter()
    }

    pub fn put(&mut self, relative: String, entry: Entry) -> bool {
        if !self.entries.contains_key(&relative) && self.entries.len() >= MOST_FILES {
            return false;
        }
        self.entries.insert(relative, entry);
        true
    }

    pub fn remove(&mut self, relative: &str) -> bool {
        self.entries.remove(relative).is_some()
    }

    pub fn put_file(&mut self, folder: &Path, path: &Path) -> bool {
        let relative = store::relative(folder, path);
        if store::place_of(&relative).is_none() {
            return false;
        }
        match read(path) {
            Some(entry) => self.put(relative, entry),
            None => self.remove(&relative),
        }
    }

    pub fn rescan(&mut self, folder: &Path, within: Option<&BTreeSet<String>>) -> bool {
        let wanted =
            |relative: &str| within.is_none_or(|folders| folders.contains(parent_of(relative)));
        let found: BTreeMap<String, PathBuf> = listed(folder)
            .into_iter()
            .map(|path| (store::relative(folder, &path), path))
            .filter(|(relative, _)| wanted(relative))
            .collect();
        let gone: Vec<String> = self
            .entries
            .keys()
            .filter(|relative| wanted(relative) && !found.contains_key(*relative))
            .cloned()
            .collect();
        let mut changed = !gone.is_empty();
        for relative in gone {
            self.entries.remove(&relative);
        }
        for (relative, path) in found {
            let known = self.entries.get(&relative).map(|entry| entry.stamp);
            if known.is_some() && known == stamp(&path) {
                continue;
            }
            changed |= match read(&path) {
                Some(entry) => self.put(relative, entry),
                None => self.remove(&relative),
            };
        }
        changed
    }

    pub fn recall(&self, about: &str, limit: Option<u32>, project: Option<&str>) -> Vec<Recalled> {
        let asked = words(about);
        let most = limit
            .map_or(MOST_RECALLED, |limit| limit as usize)
            .clamp(1, MOST_RECALLED);
        let mut scored: Vec<(usize, &String, &Entry, Place)> = self
            .entries
            .iter()
            .filter_map(|(relative, entry)| {
                let place = store::place_of(relative)?;
                visible(&place, project).then_some((relative, entry, place))
            })
            .map(|(relative, entry, place)| {
                let score = asked.intersection(&entry.words).count();
                (score, relative, entry, place)
            })
            .filter(|(score, ..)| asked.is_empty() || *score > 0)
            .collect();
        scored.sort_by(|a, b| {
            b.0.cmp(&a.0)
                .then_with(|| b.2.updated.cmp(&a.2.updated))
                .then_with(|| a.1.cmp(b.1))
        });
        let mut left = MOST_RECALL_TEXT;
        let mut recalled = Vec::new();
        for (_, relative, entry, place) in scored.into_iter().take(most) {
            if left == 0 {
                break;
            }
            let text = cut_at(&entry.text, left);
            left -= text.len();
            let (scope, project) = scope_of(&place);
            recalled.push(Recalled {
                path: relative.clone(),
                title: entry.title.clone(),
                tags: entry.tags.clone(),
                scope,
                project,
                updated: entry.updated.clone(),
                hash: entry.hash.clone(),
                text: text.to_owned(),
                cut: entry.cut || text.len() < entry.text.len(),
            });
        }
        recalled
    }

    pub fn memories(&self, scope: Option<Scope>, project: Option<&str>) -> Vec<Memory> {
        let mut listed: Vec<(&String, &Entry, Place)> = self
            .entries
            .iter()
            .filter_map(|(relative, entry)| {
                let place = store::place_of(relative)?;
                let wanted = match (&scope, &place) {
                    (Some(Scope::General), Place::Project(_))
                    | (Some(Scope::Project), Place::General) => false,
                    _ => visible(&place, project),
                };
                wanted.then_some((relative, entry, place))
            })
            .collect();
        listed.sort_by(|a, b| b.1.updated.cmp(&a.1.updated).then_with(|| a.0.cmp(b.0)));
        listed
            .into_iter()
            .take(MOST_LISTED)
            .map(|(relative, entry, place)| {
                let (scope, project) = scope_of(&place);
                Memory {
                    path: relative.clone(),
                    title: entry.title.clone(),
                    tags: entry.tags.clone(),
                    scope,
                    project,
                    updated: entry.updated.clone(),
                    hash: entry.hash.clone(),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{Header, remember};

    fn remembered(folder: &Path, place: &Place, title: &str, body: &str) -> String {
        let header = Header {
            title: title.to_owned(),
            tags: vec!["kitchen".to_owned()],
            updated: "2026-12-08T17:00:00Z".to_owned(),
            by: "claude terminal:a".to_owned(),
            root: None,
        };
        remember(folder, place, &header, body).unwrap().0
    }

    fn indexed(folder: &Path) -> Index {
        let mut index = Index::default();
        index.rescan(folder, None);
        index
    }

    #[test]
    fn recall_answers_general_memories_and_the_callers_project_only() {
        let folder = tempfile::tempdir().unwrap();
        let a = store::project_folder("/work/a");
        let b = store::project_folder("/work/b");
        remembered(folder.path(), &Place::General, "Tea", "Green tea at four.");
        remembered(
            folder.path(),
            &Place::Project(a.clone()),
            "Build A",
            "Tea break after the build.",
        );
        remembered(
            folder.path(),
            &Place::Project(b.clone()),
            "Build B",
            "Secret tea of project B.",
        );
        let index = indexed(folder.path());
        let paths = |project: Option<&str>| -> Vec<String> {
            index
                .recall("tea", None, project)
                .into_iter()
                .map(|recalled| recalled.path)
                .collect()
        };
        let from_a = paths(Some(&a));
        assert_eq!(from_a.len(), 2);
        assert!(from_a.iter().all(|path| !path.contains(&b)));
        assert_eq!(paths(None), ["general/tea.md"]);
        let listed: Vec<String> = index
            .memories(None, Some(&a))
            .into_iter()
            .map(|memory| memory.path)
            .collect();
        assert!(listed.iter().all(|path| !path.contains(&b)));
        assert_eq!(listed.len(), 2);
        assert!(index.memories(Some(Scope::Project), None).is_empty());
        let recalled = index.recall("tea", None, Some(&a));
        assert_eq!(recalled[0].project, None);
        assert_eq!(recalled[1].project.as_deref(), Some("a"));
    }

    #[test]
    fn recall_answers_at_most_ten_memories_and_eight_kilobytes() {
        let folder = tempfile::tempdir().unwrap();
        let long = "kettle ".repeat(500);
        for count in 0..12 {
            remembered(
                folder.path(),
                &Place::General,
                &format!("Kettle {count}"),
                &long,
            );
        }
        let index = indexed(folder.path());
        let recalled = index.recall("kettle", Some(50), None);
        assert!(recalled.len() <= MOST_RECALLED);
        let text: usize = recalled.iter().map(|each| each.text.len()).sum();
        assert!(text <= MOST_RECALL_TEXT, "{text}");
        assert!(recalled.last().unwrap().cut);
        assert_eq!(index.recall("kettle", Some(2), None).len(), 2);
        assert!(index.recall("nothing-like-it", None, None).is_empty());
    }

    #[test]
    fn the_index_holds_at_most_two_thousand_files_of_sixty_four_kilobytes() {
        let folder = tempfile::tempdir().unwrap();
        let general = folder.path().join(GENERAL);
        std::fs::create_dir_all(&general).unwrap();
        for count in 0..MOST_FILES + 5 {
            std::fs::write(general.join(format!("m{count:05}.md")), "note").unwrap();
        }
        let big = format!("---\ntitle: Big\n---\n{}", "x".repeat(MOST_TEXT * 2));
        std::fs::write(general.join("a-big.md"), &big).unwrap();
        let index = indexed(folder.path());
        assert_eq!(index.entries().count(), MOST_FILES);
        let (_, entry) = index
            .entries()
            .find(|(relative, _)| relative.as_str() == "general/a-big.md")
            .unwrap();
        assert!(entry.cut);
        assert!(entry.text.len() <= MOST_TEXT);
        assert_eq!(entry.hash, store::hash(big.as_bytes()));
    }

    #[test]
    fn a_change_by_hand_shows_in_the_next_recall_and_a_removed_file_goes() {
        let folder = tempfile::tempdir().unwrap();
        let relative = remembered(folder.path(), &Place::General, "Kettle", "Boil it.");
        let mut index = indexed(folder.path());
        let path = folder.path().join(&relative);
        let by_hand = std::fs::read_to_string(&path)
            .unwrap()
            .replace("Boil it.", "Steep the leaves.");
        std::fs::write(&path, &by_hand).unwrap();
        let folders = reported(
            folder.path(),
            &[folder.path().join(GENERAL).display().to_string()],
        );
        assert!(index.rescan(folder.path(), folders.as_ref()));
        let recalled = index.recall("leaves", None, None);
        assert_eq!(recalled[0].hash, store::hash(by_hand.as_bytes()));
        assert!(!index.rescan(folder.path(), folders.as_ref()));
        std::fs::remove_file(&path).unwrap();
        assert!(index.rescan(folder.path(), folders.as_ref()));
        assert_eq!(index.entries().count(), 0);
    }

    #[test]
    fn changes_inside_git_and_the_trash_are_not_read() {
        let folder = Path::new("/m");
        assert_eq!(
            reported(
                folder,
                &[
                    "/m/.git".to_owned(),
                    "/m/.git/objects/ab".to_owned(),
                    "/m/.trash/general".to_owned()
                ]
            ),
            Some(BTreeSet::new())
        );
        assert_eq!(reported(folder, &["/m".to_owned()]), None);
        assert_eq!(
            reported(folder, &["/m/general".to_owned()]),
            Some(BTreeSet::from(["general".to_owned()]))
        );
    }
}
