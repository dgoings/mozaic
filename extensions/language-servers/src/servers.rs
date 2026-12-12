use std::collections::{HashMap, HashSet};
use std::path::Path;

const KNOWN: [(&str, &[&str]); 5] = [
    ("typescript", &[".ts", ".tsx", ".mts", ".cts"]),
    ("javascript", &[".js", ".jsx", ".mjs", ".cjs"]),
    ("angular", &[".component.html"]),
    ("csharp", &[".cs"]),
    ("rust", &[".rs"]),
];

const LANGUAGE_IDS: [(&str, &str); 11] = [
    (".component.html", "html"),
    (".tsx", "typescriptreact"),
    (".jsx", "javascriptreact"),
    (".ts", "typescript"),
    (".mts", "typescript"),
    (".cts", "typescript"),
    (".js", "javascript"),
    (".mjs", "javascript"),
    (".cjs", "javascript"),
    (".cs", "csharp"),
    (".rs", "rust"),
];

const INSTALLS: [(&str, &str); 4] = [
    (
        "typescript-language-server",
        "npm install -g typescript-language-server typescript",
    ),
    (
        "ngserver",
        "npm install -g @angular/language-server typescript",
    ),
    (
        "csharp-ls",
        "dotnet tool install --global csharp-ls --version 0.28.0",
    ),
    ("rust-analyzer", "rustup component add rust-analyzer"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub language: String,
    pub endings: Vec<String>,
    pub command: String,
    pub args: Vec<String>,
}

impl Entry {
    pub fn program(&self) -> &str {
        Path::new(&self.command)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(&self.command)
    }

    pub fn line(&self) -> String {
        std::iter::once(self.command.as_str())
            .chain(self.args.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub fn key(&self, folder: &str) -> String {
        format!("{folder}: {}", self.line())
    }
}

pub fn parse(lines: &[String]) -> Vec<Entry> {
    lines.iter().filter_map(|line| entry(line)).collect()
}

fn entry(line: &str) -> Option<Entry> {
    let (name, command) = line.split_once('=')?;
    let (language, endings) = endings_of(name.trim())?;
    let mut words = words(command).into_iter();
    Some(Entry {
        language,
        endings,
        command: words.next()?,
        args: words.collect(),
    })
}

fn endings_of(name: &str) -> Option<(String, Vec<String>)> {
    if let Some((_, endings)) = KNOWN.iter().find(|(known, _)| *known == name) {
        let endings = endings.iter().map(|ending| (*ending).to_owned()).collect();
        return Some((name.to_owned(), endings));
    }
    let endings: Vec<String> = name
        .split(',')
        .map(str::trim)
        .filter(|ending| ending.starts_with('.') && ending.len() > 1)
        .map(str::to_owned)
        .collect();
    let first = endings.first()?;
    Some((first.trim_start_matches('.').to_owned(), endings))
}

pub fn words(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut word = String::new();
    let mut started = false;
    let mut quote = None;
    for character in text.chars() {
        match (quote, character) {
            (Some(open), character) if character == open => quote = None,
            (Some(_), character) => word.push(character),
            (None, '\'' | '"') => {
                quote = Some(character);
                started = true;
            }
            (None, character) if character.is_whitespace() => {
                if started {
                    found.push(std::mem::take(&mut word));
                    started = false;
                }
            }
            (None, character) => {
                word.push(character);
                started = true;
            }
        }
    }
    if started {
        found.push(word);
    }
    found
}

fn ending_of<'a>(entries: &'a [Entry], path: &str) -> Option<(&'a Entry, usize)> {
    let name = path.rsplit('/').next().unwrap_or(path);
    entries
        .iter()
        .flat_map(|entry| entry.endings.iter().map(move |ending| (entry, ending)))
        .filter(|(_, ending)| name.len() > ending.len() && name.ends_with(ending.as_str()))
        .max_by_key(|(_, ending)| ending.len())
        .map(|(entry, ending)| (entry, ending.len()))
}

pub fn for_path<'a>(entries: &'a [Entry], path: &str) -> Option<&'a Entry> {
    ending_of(entries, path).map(|(entry, _)| entry)
}

pub fn language_id(entry: &Entry, path: &str) -> String {
    LANGUAGE_IDS
        .iter()
        .find(|(ending, _)| path.ends_with(ending))
        .map_or_else(|| entry.language.clone(), |(_, id)| (*id).to_owned())
}

pub fn install_line(program: &str) -> Option<&'static str> {
    INSTALLS
        .iter()
        .find(|(known, _)| *known == program)
        .map(|(_, line)| *line)
}

pub fn folder_for(
    path: &str,
    workspace_folders: &[String],
    has_marker: impl Fn(&str) -> bool,
) -> String {
    let inside = |folder: &&String| {
        path.strip_prefix(folder.as_str())
            .is_some_and(|rest| rest.starts_with('/'))
    };
    if let Some(folder) = workspace_folders
        .iter()
        .filter(inside)
        .max_by_key(|folder| folder.len())
    {
        return folder.clone();
    }
    let mut here = Path::new(path).parent();
    while let Some(folder) = here {
        let text = folder.to_string_lossy();
        if has_marker(&text) {
            return text.into_owned();
        }
        here = folder.parent();
    }
    Path::new(path)
        .parent()
        .map_or_else(|| "/".to_owned(), |parent| parent.to_string_lossy().into())
}

pub fn stale(
    used: &mut HashMap<String, u64>,
    serving: &HashSet<String>,
    now: u64,
    idle_minutes: u32,
) -> Vec<String> {
    let limit = u64::from(idle_minutes) * 60_000;
    for key in serving {
        if let Some(last) = used.get_mut(key) {
            *last = now;
        }
    }
    let mut idle: Vec<String> = used
        .iter()
        .filter(|(_, last)| now.saturating_sub(**last) >= limit)
        .map(|(key, _)| key.clone())
        .collect();
    idle.sort();
    idle
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[&str]) -> Vec<String> {
        text.iter().map(|line| (*line).to_owned()).collect()
    }

    fn defaults() -> Vec<Entry> {
        parse(&lines(&[
            "typescript = typescript-language-server --stdio",
            "javascript = typescript-language-server --stdio",
            "angular = ngserver --stdio --tsProbeLocations node_modules",
            "csharp = csharp-ls",
            "rust = rust-analyzer",
        ]))
    }

    #[test]
    fn a_line_names_a_language_and_the_command_that_serves_it() {
        let found = defaults();
        assert_eq!(found.len(), 5);
        assert_eq!(found[2].command, "ngserver");
        assert_eq!(
            found[2].args,
            ["--stdio", "--tsProbeLocations", "node_modules"]
        );
        assert_eq!(found[4].line(), "rust-analyzer");
        assert_eq!(found[3].program(), "csharp-ls");
    }

    #[test]
    fn a_command_may_quote_what_has_spaces_in_it() {
        let found = parse(&lines(&[
            r#"rust = "/Users/me/My Tools/rust-analyzer" --log 'a b'"#,
        ]));
        assert_eq!(found[0].command, "/Users/me/My Tools/rust-analyzer");
        assert_eq!(found[0].args, ["--log", "a b"]);
        assert_eq!(found[0].program(), "rust-analyzer");
    }

    #[test]
    fn a_kind_of_file_the_names_dont_know_is_written_by_its_endings() {
        let found = parse(&lines(&[
            ".py, .pyi = pylsp",
            "cobol = nothing",
            "",
            "rust =",
        ]));
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].language, "py");
        assert_eq!(found[0].endings, [".py", ".pyi"]);
        assert_eq!(
            for_path(&found, "/a/b/tool.pyi").map(Entry::line),
            Some("pylsp".to_owned())
        );
    }

    #[test]
    fn a_file_takes_the_longest_ending_that_fits() {
        let found = defaults();
        let language = |path: &str| for_path(&found, path).map(|entry| entry.language.clone());
        assert_eq!(language("/w/a.ts").as_deref(), Some("typescript"));
        assert_eq!(language("/w/a.component.html").as_deref(), Some("angular"));
        assert_eq!(language("/w/index.html"), None);
        assert_eq!(language("/w/lib.rs").as_deref(), Some("rust"));
        assert_eq!(language("/w/.rs"), None);
        assert_eq!(language("/w/notes.md"), None);
    }

    #[test]
    fn the_server_is_told_the_files_language_not_the_settings_name() {
        let found = defaults();
        let id = |path: &str| language_id(for_path(&found, path).unwrap(), path);
        assert_eq!(id("/w/a.tsx"), "typescriptreact");
        assert_eq!(id("/w/a.mjs"), "javascript");
        assert_eq!(id("/w/a.component.html"), "html");
        assert_eq!(id("/w/a.cs"), "csharp");
        let custom = parse(&lines(&[".py = pylsp"]));
        assert_eq!(language_id(&custom[0], "/w/a.py"), "py");
    }

    #[test]
    fn files_that_share_a_command_share_a_server_in_one_folder() {
        let found = defaults();
        let ts = for_path(&found, "/w/a.ts").unwrap();
        let js = for_path(&found, "/w/b.js").unwrap();
        assert_eq!(ts.key("/w"), js.key("/w"));
        assert_ne!(ts.key("/w"), ts.key("/other"));
    }

    #[test]
    fn a_missing_command_comes_with_the_usual_line_that_installs_it() {
        assert_eq!(
            install_line("rust-analyzer"),
            Some("rustup component add rust-analyzer")
        );
        assert!(
            install_line("csharp-ls")
                .unwrap()
                .ends_with("--version 0.28.0")
        );
        assert_eq!(install_line("pylsp"), None);
    }

    #[test]
    fn a_file_works_in_the_workspace_folder_holding_it_the_deepest_first() {
        let folders = vec!["/work".to_owned(), "/work/app".to_owned()];
        let none = |_: &str| false;
        assert_eq!(
            folder_for("/work/app/src/a.ts", &folders, none),
            "/work/app"
        );
        assert_eq!(folder_for("/work/lib/a.ts", &folders, none), "/work");
        assert_eq!(folder_for("/workshop/a.ts", &folders, none), "/workshop");
    }

    #[test]
    fn a_file_outside_every_folder_works_in_the_nearest_repository_or_beside_itself() {
        let in_repo = |folder: &str| folder == "/code/repo";
        assert_eq!(
            folder_for("/code/repo/src/deep/a.rs", &[], in_repo),
            "/code/repo"
        );
        assert_eq!(folder_for("/tmp/x/a.rs", &[], in_repo), "/tmp/x");
    }

    #[test]
    fn a_server_unused_for_the_limit_is_idle_unless_a_file_is_open_for_it() {
        let used = || {
            HashMap::from([
                ("a".to_owned(), 0),
                ("b".to_owned(), 5 * 60_000),
                ("c".to_owned(), 10 * 60_000),
            ])
        };
        let now = 10 * 60_000;
        let nobody = HashSet::new();
        assert_eq!(stale(&mut used(), &nobody, now, 10), ["a"]);
        assert_eq!(stale(&mut used(), &nobody, now, 5), ["a", "b"]);
        assert!(stale(&mut used(), &nobody, now, 11).is_empty());
        let serving = HashSet::from(["a".to_owned()]);
        let mut kept = used();
        assert!(stale(&mut kept, &serving, now, 10).is_empty());
        assert_eq!(kept["a"], now);
        assert_eq!(
            stale(&mut kept, &serving, now + 20 * 60_000, 10),
            ["b", "c"]
        );
    }
}
