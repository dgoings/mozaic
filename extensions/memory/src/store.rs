use std::io::Read;
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

pub const GENERAL: &str = "general";
pub const PROJECTS: &str = "projects";
pub const TRASH: &str = ".trash";
pub const MOST_TEXT: usize = 64 * 1024;
pub const MOST_FILE: u64 = 1 << 20;
const MOST_TITLE: usize = 120;
const MOST_TAGS: usize = 10;
const MOST_TAG: usize = 40;
const MOST_SLUG: usize = 60;
const MOST_TRIES: u32 = 10_000;
const FENCE: &str = "---";

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    General,
    Project(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub title: String,
    pub tags: Vec<String>,
    pub updated: String,
    pub by: String,
    pub root: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub title: Option<String>,
    pub tags: Vec<String>,
    pub updated: Option<String>,
    pub body: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Revised {
    Written(String),
    Changed { text: String, hash: String },
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub fn hash_of_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut hasher = Sha256::new();
    let mut chunk = vec![0; MOST_TEXT];
    let mut read = 0_u64;
    loop {
        let count = file.read(&mut chunk).map_err(|error| error.to_string())?;
        if count == 0 {
            break;
        }
        read += count as u64;
        if read > MOST_FILE {
            return Err("it's over 1 MB".to_owned());
        }
        hasher.update(&chunk[..count]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub fn slug(title: &str) -> String {
    let mut slug = String::new();
    for each in title.chars().flat_map(char::to_lowercase) {
        if each.is_ascii_alphanumeric() {
            slug.push(each);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
        if slug.len() >= MOST_SLUG {
            break;
        }
    }
    let slug = slug.trim_matches('-');
    if slug.is_empty() {
        "memory".to_owned()
    } else {
        slug.to_owned()
    }
}

pub fn project_folder(root: &str) -> String {
    let name = Path::new(root)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("repository");
    format!("{}-{}", slug(name), &hash(root.as_bytes())[..8])
}

pub fn project_name(folder: &str) -> &str {
    folder
        .rsplit_once('-')
        .filter(|(_, short)| short.len() == 8)
        .map_or(folder, |(name, _)| name)
}

pub fn folder_of(folder: &Path, place: &Place) -> PathBuf {
    match place {
        Place::General => folder.join(GENERAL),
        Place::Project(project) => folder.join(PROJECTS).join(project),
    }
}

pub fn place_of(relative: &str) -> Option<Place> {
    let parts: Vec<&str> = relative.split('/').collect();
    let named = |name: &str| name.ends_with(".md") && !name.starts_with('.');
    match parts.as_slice() {
        [GENERAL, file] if named(file) => Some(Place::General),
        [PROJECTS, project, file] if named(file) && !project.starts_with('.') => {
            Some(Place::Project((*project).to_owned()))
        }
        _ => None,
    }
}

pub fn title(given: &str) -> Result<String, String> {
    let title = given.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Err("a memory needs a title".to_owned());
    }
    if title.chars().count() > MOST_TITLE {
        return Err(format!("a title is at most {MOST_TITLE} characters"));
    }
    Ok(title)
}

pub fn text(given: &str) -> Result<String, String> {
    if given.trim().is_empty() {
        return Err("a memory needs some text".to_owned());
    }
    if given.len() > MOST_TEXT {
        return Err("a memory's text is at most 64 KB".to_owned());
    }
    Ok(given.trim_end().to_owned())
}

pub fn tags(given: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for tag in given {
        let tag: String = tag
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("-")
            .chars()
            .take(MOST_TAG)
            .collect();
        if !tag.is_empty() && !kept.contains(&tag) && kept.len() < MOST_TAGS {
            kept.push(tag);
        }
    }
    kept
}

fn quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())
}

pub fn front_matter(header: &Header) -> String {
    let tags = serde_json::to_string(&header.tags).unwrap_or_else(|_| "[]".to_owned());
    let mut lines = vec![
        FENCE.to_owned(),
        format!("title: {}", quoted(&header.title)),
        format!("tags: {tags}"),
        format!("updated: {}", header.updated),
        format!("by: {}", quoted(&header.by)),
    ];
    if let Some(root) = &header.root {
        lines.push(format!("root: {}", quoted(root)));
    }
    lines.push(FENCE.to_owned());
    lines.join("\n")
}

pub fn file_text(header: &Header, body: &str) -> String {
    format!("{}\n\n{}\n", front_matter(header), body.trim_end())
}

fn value(raw: &str) -> String {
    let raw = raw.trim();
    if raw.starts_with('"')
        && let Ok(value) = serde_json::from_str::<String>(raw)
    {
        return value;
    }
    raw.trim_matches(|each| each == '"' || each == '\'')
        .to_owned()
}

fn tag_list(raw: &str) -> Vec<String> {
    let raw = raw.trim();
    if let Ok(tags) = serde_json::from_str::<Vec<String>>(raw) {
        return tags;
    }
    raw.trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .map(value)
        .filter(|tag| !tag.is_empty())
        .collect()
}

fn split(text: &str) -> Option<(Vec<&str>, &str)> {
    let rest = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let mut lines = Vec::new();
    let mut at = 0;
    for line in rest.split_inclusive('\n') {
        at += line.len();
        let line = line.trim_end_matches(['\n', '\r']);
        if line == FENCE {
            return Some((lines, &rest[at..]));
        }
        lines.push(line);
    }
    None
}

pub fn parse(text: &str) -> Parsed {
    let Some((lines, body)) = split(text) else {
        return Parsed {
            body: text.trim().to_owned(),
            ..Parsed::default()
        };
    };
    let mut parsed = Parsed {
        body: body.trim().to_owned(),
        ..Parsed::default()
    };
    for line in lines {
        let Some((key, raw)) = line.split_once(':') else {
            continue;
        };
        match key.trim() {
            "title" => parsed.title = Some(value(raw)).filter(|title| !title.is_empty()),
            "tags" => parsed.tags = tag_list(raw),
            "updated" => parsed.updated = Some(value(raw)).filter(|at| !at.is_empty()),
            _ => {}
        }
    }
    parsed
}

fn restamped(text: &str, stem: &str, updated: &str, by: &str, body: &str) -> String {
    let Some((lines, _)) = split(text) else {
        let header = Header {
            title: stem.to_owned(),
            tags: Vec::new(),
            updated: updated.to_owned(),
            by: by.to_owned(),
            root: None,
        };
        return file_text(&header, body);
    };
    let stamped = |key: &str| {
        lines
            .iter()
            .any(|line| line.split_once(':').is_some_and(|(at, _)| at.trim() == key))
    };
    let mut kept: Vec<String> = lines
        .iter()
        .map(
            |line| match line.split_once(':').map(|(key, _)| key.trim()) {
                Some("updated") => format!("updated: {updated}"),
                Some("by") => format!("by: {}", quoted(by)),
                _ => (*line).to_owned(),
            },
        )
        .collect();
    if !stamped("updated") {
        kept.push(format!("updated: {updated}"));
    }
    if !stamped("by") {
        kept.push(format!("by: {}", quoted(by)));
    }
    format!(
        "{FENCE}\n{}\n{FENCE}\n\n{}\n",
        kept.join("\n"),
        body.trim_end()
    )
}

pub fn written_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "a memory needs a file name".to_owned())?;
    let writing = path.with_file_name(format!(".{name}.writing"));
    if let Err(error) = std::fs::write(&writing, bytes) {
        drop(std::fs::remove_file(&writing));
        return Err(format!("couldn't write {name}: {error}"));
    }
    std::fs::rename(&writing, path).map_err(|error| {
        drop(std::fs::remove_file(&writing));
        format!("couldn't put {name} in place: {error}")
    })
}

fn unused(folder: &Path, stem: &str) -> Result<PathBuf, String> {
    (1..=MOST_TRIES)
        .map(|count| match count {
            1 => folder.join(format!("{stem}.md")),
            _ => folder.join(format!("{stem}-{count}.md")),
        })
        .find(|path| std::fs::symlink_metadata(path).is_err())
        .ok_or_else(|| format!("{stem} has too many files of that name"))
}

pub fn relative(folder: &Path, path: &Path) -> String {
    path.strip_prefix(folder)
        .unwrap_or(path)
        .display()
        .to_string()
}

pub fn remember(
    folder: &Path,
    place: &Place,
    header: &Header,
    body: &str,
) -> Result<(String, String), String> {
    let into = folder_of(folder, place);
    std::fs::create_dir_all(&into)
        .map_err(|error| format!("couldn't make the memory folder: {error}"))?;
    let path = unused(&into, &slug(&header.title))?;
    let text = file_text(header, body);
    written_atomically(&path, text.as_bytes())?;
    Ok((relative(folder, &path), hash(text.as_bytes())))
}

fn normalized(path: &Path) -> Option<PathBuf> {
    let mut kept = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                if !kept.pop() {
                    return None;
                }
            }
            Component::CurDir => {}
            other => kept.push(other),
        }
    }
    Some(kept)
}

pub fn inside(folder: &Path, given: &str) -> Result<(PathBuf, String), String> {
    let refused = || format!("{given} isn't a memory in the memory folder");
    let given_path = Path::new(given.trim());
    let joined = if given_path.is_absolute() {
        given_path.to_owned()
    } else {
        folder.join(given_path)
    };
    let path = normalized(&joined).ok_or_else(refused)?;
    let root = normalized(folder).ok_or_else(refused)?;
    let within = path.strip_prefix(&root).map_err(|_| refused())?.to_owned();
    let relative = within.to_str().ok_or_else(refused)?.to_owned();
    place_of(&relative).ok_or_else(refused)?;
    let mut walked = root.clone();
    for part in within.components() {
        walked.push(part);
        let linked = std::fs::symlink_metadata(&walked)
            .map(|metadata| metadata.file_type().is_symlink())
            .map_err(|_| format!("there's no memory at {relative}"))?;
        if linked {
            return Err(refused());
        }
    }
    Ok((path, relative))
}

fn current(path: &Path) -> Result<String, String> {
    let size = std::fs::metadata(path)
        .map_err(|error| error.to_string())?
        .len();
    if size > MOST_FILE {
        return Err("it's over 1 MB; edit it by hand".to_owned());
    }
    std::fs::read_to_string(path).map_err(|error| error.to_string())
}

fn cut(mut text: String) -> String {
    if text.len() > MOST_TEXT {
        let mut end = MOST_TEXT;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    text
}

pub fn stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("memory")
        .to_owned()
}

pub fn revise(
    path: &Path,
    body: &str,
    base: &str,
    updated: &str,
    by: &str,
) -> Result<Revised, String> {
    let now = current(path)?;
    let hash_now = hash(now.as_bytes());
    if hash_now != base.trim() {
        return Ok(Revised::Changed {
            text: cut(parse(&now).body),
            hash: hash_now,
        });
    }
    let text = restamped(&now, &stem(path), updated, by, body);
    written_atomically(path, text.as_bytes())?;
    Ok(Revised::Written(hash(text.as_bytes())))
}

pub fn forget(folder: &Path, path: &Path, named: &str) -> Result<String, String> {
    let within = Path::new(named).parent().unwrap_or(Path::new(""));
    let into = folder.join(TRASH).join(within);
    std::fs::create_dir_all(&into)
        .map_err(|error| format!("couldn't make the trash folder: {error}"))?;
    let trashed = unused(&into, &stem(path))?;
    std::fs::rename(path, &trashed)
        .map_err(|error| format!("couldn't move {named} to the trash: {error}"))?;
    Ok(relative(folder, &trashed))
}

pub fn iso(ms: u64) -> String {
    let seconds = ms / 1000;
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let of_day = seconds % 86_400;
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(title: &str) -> Header {
        Header {
            title: title.to_owned(),
            tags: vec!["tea".to_owned()],
            updated: "2026-12-08T17:00:00Z".to_owned(),
            by: "claude terminal:a".to_owned(),
            root: None,
        }
    }

    #[test]
    fn a_title_taken_already_gets_a_file_of_its_own() {
        let folder = tempfile::tempdir().unwrap();
        let first = remember(
            folder.path(),
            &Place::General,
            &header("Green tea!"),
            "First",
        )
        .unwrap();
        let second = remember(
            folder.path(),
            &Place::General,
            &header("Green  tea"),
            "Second",
        )
        .unwrap();
        assert_eq!(first.0, "general/green-tea.md");
        assert_eq!(second.0, "general/green-tea-2.md");
        let kept = std::fs::read_to_string(folder.path().join(&first.0)).unwrap();
        assert!(kept.ends_with("\nFirst\n"));
        assert_eq!(first.1, hash(kept.as_bytes()));
        let names: Vec<String> = std::fs::read_dir(folder.path().join(GENERAL))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names.len(), 2, "no temp file is left behind: {names:?}");
    }

    #[test]
    fn a_memory_reads_back_its_front_matter_and_text() {
        let text = file_text(
            &Header {
                root: Some("/work/app".to_owned()),
                ..header("Use \"bun\": not npm")
            },
            "Run bun install.\n",
        );
        let parsed = parse(&text);
        assert_eq!(parsed.title.as_deref(), Some("Use \"bun\": not npm"));
        assert_eq!(parsed.tags, ["tea"]);
        assert_eq!(parsed.updated.as_deref(), Some("2026-12-08T17:00:00Z"));
        assert_eq!(parsed.body, "Run bun install.");
        let by_hand = parse("---\ntitle: Kettle\ntags: [hot, 'water']\n---\nBoil it.\n");
        assert_eq!(by_hand.title.as_deref(), Some("Kettle"));
        assert_eq!(by_hand.tags, ["hot", "water"]);
        assert_eq!(parse("Just text").body, "Just text");
    }

    #[test]
    fn revise_with_a_stale_hash_writes_nothing_and_answers_the_text_now() {
        let folder = tempfile::tempdir().unwrap();
        let (relative, first) = remember(
            folder.path(),
            &Place::General,
            &header("Kettle"),
            "Boil it.",
        )
        .unwrap();
        let path = folder.path().join(&relative);
        let by_hand = std::fs::read_to_string(&path)
            .unwrap()
            .replace("Boil it.", "Boil it twice.");
        std::fs::write(&path, &by_hand).unwrap();
        let answered =
            revise(&path, "Never boil it.", &first, "later", "codex terminal:b").unwrap();
        assert_eq!(
            answered,
            Revised::Changed {
                text: "Boil it twice.".to_owned(),
                hash: hash(by_hand.as_bytes()),
            }
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), by_hand);

        let now = hash(by_hand.as_bytes());
        let Revised::Written(written) = revise(
            &path,
            "Never boil it.",
            &now,
            "2026-12-09T08:00:00Z",
            "codex terminal:b",
        )
        .unwrap() else {
            panic!("a current hash revises");
        };
        let revised = std::fs::read_to_string(&path).unwrap();
        assert_eq!(written, hash(revised.as_bytes()));
        let parsed = parse(&revised);
        assert_eq!(parsed.body, "Never boil it.");
        assert_eq!(parsed.title.as_deref(), Some("Kettle"));
        assert_eq!(parsed.tags, ["tea"]);
        assert!(revised.contains("updated: 2026-12-09T08:00:00Z\n"));
        assert!(revised.contains("by: \"codex terminal:b\"\n"));
    }

    #[test]
    fn forget_moves_the_file_to_the_trash_without_replacing_one_there() {
        let folder = tempfile::tempdir().unwrap();
        let mut trashed = Vec::new();
        for body in ["One", "Two"] {
            let (relative, _) =
                remember(folder.path(), &Place::General, &header("Kettle"), body).unwrap();
            let (path, relative) = inside(folder.path(), &relative).unwrap();
            trashed.push(forget(folder.path(), &path, &relative).unwrap());
            assert!(!path.exists());
        }
        assert_eq!(
            trashed,
            [".trash/general/kettle.md", ".trash/general/kettle-2.md"]
        );
        let kept = std::fs::read_to_string(folder.path().join(&trashed[0])).unwrap();
        assert!(kept.ends_with("\nOne\n"));
    }

    #[test]
    fn only_a_memory_inside_the_folder_is_revised_or_forgotten() {
        let folder = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let (relative, _) = remember(
            folder.path(),
            &Place::General,
            &header("Kettle"),
            "Boil it.",
        )
        .unwrap();
        std::fs::write(outside.path().join("secret.md"), "keep out").unwrap();
        std::fs::create_dir_all(outside.path().join("p-1")).unwrap();
        std::fs::write(outside.path().join("p-1/secret.md"), "keep out").unwrap();
        std::fs::create_dir_all(folder.path().join(".git")).unwrap();
        std::fs::write(folder.path().join(".git/HEAD.md"), "ref").unwrap();
        std::os::unix::fs::symlink(
            outside.path().join("secret.md"),
            folder.path().join("general/linked.md"),
        )
        .unwrap();
        std::os::unix::fs::symlink(outside.path(), folder.path().join("projects")).unwrap();
        let absolute_outside = outside.path().join("secret.md").display().to_string();
        let absolute_inside = folder.path().join(&relative).display().to_string();
        for refused in [
            "../secret.md",
            "general/../../secret.md",
            absolute_outside.as_str(),
            ".git/HEAD.md",
            ".trash/general/kettle.md",
            "general/linked.md",
            "projects/secret.md",
            "projects/p-1/secret.md",
            "projects/x/../../../secret.md",
            "general",
        ] {
            assert!(inside(folder.path(), refused).is_err(), "{refused}");
        }
        assert_eq!(
            inside(folder.path(), &relative).unwrap().1,
            "general/kettle.md"
        );
        assert_eq!(
            inside(folder.path(), &absolute_inside).unwrap().1,
            "general/kettle.md"
        );
    }

    #[test]
    fn a_project_is_named_for_its_folder_and_its_root() {
        let one = project_folder("/work/My App");
        assert!(one.starts_with("my-app-"));
        assert_eq!(one.len(), "my-app-".len() + 8);
        assert_ne!(one, project_folder("/elsewhere/My App"));
        assert_eq!(project_name(&one), "my-app");
        assert_eq!(
            place_of(&format!("projects/{one}/a.md")),
            Some(Place::Project(one))
        );
        assert_eq!(place_of("general/a.md"), Some(Place::General));
        assert_eq!(place_of("general/a.txt"), None);
        assert_eq!(place_of(".trash/general/a.md"), None);
    }

    #[test]
    fn times_are_written_in_utc() {
        assert_eq!(iso(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso(1_796_749_200_000), "2026-12-08T17:00:00Z");
    }
}
