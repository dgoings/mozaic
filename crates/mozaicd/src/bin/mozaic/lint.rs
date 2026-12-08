use std::fmt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mozaic_witgen::WitPackage;
use mozaic_witgen::lints::{self, Repeated, StalePin};
use mozaicd::Paths;

use crate::build::{Location, Problem};
use crate::bump::{committed, package_of, package_wit, read, wit_dirs};

pub const DOCS: &str = "docs";
pub const HELD_RECORDS: &str = "held-records";
pub const BUMP: &str = "bump";
pub const PINS: &str = "pins";
pub const FOLD_TESTS: &str = "fold-tests";
pub const APPROVALS: &str = "approvals";
pub const PACKAGE_NAMES: &str = "package-names";
pub const TOOLS: &str = "tools";

const HISTORY: &str = "history";
const MANIFEST: &str = "mozaic.toml";
const TESTS_START: &str = "#[cfg(test)]";
const NEAR_MISS: usize = 2;

#[derive(Debug, PartialEq)]
pub struct Finding {
    pub lint: &'static str,
    pub message: String,
    pub at: Option<Location>,
}

impl fmt::Display for Finding {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(at) = &self.at {
            write!(out, "{}:{}:{}: ", at.file, at.line, at.column)?;
        }
        write!(out, "{} ({})", self.message, self.lint)
    }
}

impl From<Finding> for Problem {
    fn from(finding: Finding) -> Self {
        Problem {
            message: format!("{} ({})", finding.message, finding.lint),
            at: finding.at,
        }
    }
}

pub fn run(args: &[String]) -> Result<ExitCode, String> {
    let folder = match args {
        [] => std::env::current_dir().map_err(|error| format!("finding this folder: {error}"))?,
        [folder] => PathBuf::from(folder),
        _ => return Err(crate::USAGE.to_owned()),
    };
    let paths = Paths::from_env().map_err(|error| format!("{error:#}"))?;
    let found = lint(&folder, &paths)?;
    for finding in &found {
        println!("{finding}");
    }
    if found.is_empty() {
        println!("{} has nothing to fix", folder.display());
        return Ok(ExitCode::SUCCESS);
    }
    Ok(ExitCode::from(1))
}

pub fn lint(folder: &Path, paths: &Paths) -> Result<Vec<Finding>, String> {
    let wit = package_wit(folder)?;
    let text = read(&wit)?;
    let dirs = wit_dirs(paths)?;
    let own = wit.parent().map(Path::to_path_buf);
    let beside: Vec<&Path> = dirs.iter().chain(&own).map(PathBuf::as_path).collect();
    let current = WitPackage::load_beside(&wit, &beside).map_err(|error| format!("{error:#}"))?;
    let source = Source {
        path: &wit,
        text: &text,
    };
    let mut found = Vec::new();
    found.extend(undocumented(&source, &current)?);
    found.extend(repeated(&source, &current)?);
    found.extend(unbumped(folder, &source, &current, &beside)?);
    found.extend(unoffered(folder, &source, &current, paths)?);
    let installed: Vec<&Path> = beside
        .iter()
        .copied()
        .filter(|dir| !dir.ends_with(HISTORY))
        .collect();
    found.extend(stale(&source, &installed)?);
    let code = Code::read(folder)?;
    found.extend(code.hand_built_envelopes());
    found.extend(code.approving_tests());
    let own = package_of(&text)
        .map(|package| package.name)
        .unwrap_or_default();
    let packages = lints::installed_packages(&installed).map_err(wit_error)?;
    found.extend(code.typed_package_names(&own, &packages, &crates(folder)?));
    Ok(found)
}

struct Source<'a> {
    path: &'a Path,
    text: &'a str,
}

impl Source<'_> {
    fn finding(&self, lint: &'static str, message: String, needles: &[String]) -> Finding {
        Finding {
            lint,
            message,
            at: self.located(needles),
        }
    }

    fn located(&self, needles: &[String]) -> Option<Location> {
        self.text.lines().enumerate().find_map(|(index, line)| {
            let column = needles.iter().find_map(|needle| word_at(line, needle))?;
            Some(Location {
                file: self.path.display().to_string(),
                line: u32::try_from(index + 1).ok()?,
                column: u32::try_from(column + 1).ok()?,
            })
        })
    }

    fn declared(&self, type_name: &str) -> Vec<String> {
        match type_name.split_once('/') {
            Some((_, name)) => ["record", "variant", "enum"]
                .iter()
                .map(|kind| format!("{kind} {name} {{"))
                .chain([format!("{name}: func(")])
                .collect(),
            None => vec![format!("package {type_name}@")],
        }
    }
}

fn word_at(line: &str, needle: &str) -> Option<usize> {
    line.match_indices(needle).map(|(at, _)| at).find(|at| {
        !line[..*at].ends_with(|before: char| before.is_ascii_alphanumeric() || before == '-')
    })
}

fn wit_error(error: anyhow::Error) -> String {
    format!("{error:#}")
}

fn undocumented(source: &Source, current: &WitPackage) -> Result<Vec<Finding>, String> {
    Ok(lints::undocumented(current)
        .map_err(wit_error)?
        .into_iter()
        .map(|item| {
            let message =
                format!("`{item}` has no doc comment, so the Extensions page can't say what it is");
            source.finding(DOCS, message, &source.declared(&item))
        })
        .collect())
}

fn repeated(source: &Source, current: &WitPackage) -> Result<Vec<Finding>, String> {
    Ok(lints::repeated_records(current)
        .map_err(wit_error)?
        .into_iter()
        .map(|Repeated { fact, record }| {
            let message = format!(
                "`{fact}` repeats every field of `{record}`; hold it as `{record}: {record}` instead"
            );
            source.finding(HELD_RECORDS, message, &source.declared(&fact))
        })
        .collect())
}

fn unbumped(
    folder: &Path,
    source: &Source,
    current: &WitPackage,
    beside: &[&Path],
) -> Result<Option<Finding>, String> {
    let (Some(head), Some(package)) = (committed(folder, source.path), package_of(source.text))
    else {
        return Ok(None);
    };
    let published = package_of(&head).is_some_and(|head| head.version == package.version);
    if !published || head == source.text {
        return Ok(None);
    }
    let old = WitPackage::load_text_beside(source.path, &head, beside).map_err(wit_error)?;
    let Some(type_name) = lints::changed(&old, current).map_err(wit_error)? else {
        return Ok(None);
    };
    let message = format!(
        "`{type_name}` changed since the last commit, but {} is still {}, so its events already in the log won't read; run mozaic ext bump",
        package.name, package.version
    );
    let mut needles = source.declared(&type_name);
    needles.push(format!("package {}@", package.name));
    Ok(Some(source.finding(BUMP, message, &needles)))
}

fn unoffered(
    folder: &Path,
    source: &Source,
    current: &WitPackage,
    paths: &Paths,
) -> Result<Vec<Finding>, String> {
    if !folder.join(MANIFEST).is_file() {
        return Ok(Vec::new());
    }
    let package = package_of(source.text)
        .map(|package| package.name)
        .unwrap_or_default();
    Ok(mozaicd::unoffered(folder, current, &paths.wit)
        .map_err(wit_error)?
        .into_iter()
        .map(|function| {
            let message = format!(
                "`{function}` isn't a [[tool]], named by another table, or in not-tools: offer it to Claude as a [[tool]] in {MANIFEST}, or list it in not-tools when Claude has no use for it"
            );
            source.finding(TOOLS, message, &source.declared(&format!("{package}/{function}")))
        })
        .collect())
}

fn stale(source: &Source, installed: &[&Path]) -> Result<Vec<Finding>, String> {
    Ok(lints::stale_pins(source.path, installed)
        .map_err(wit_error)?
        .into_iter()
        .map(|StalePin { wanted, installed }| {
            let (package, version) = wanted.split_once('@').unwrap_or((&wanted, ""));
            let message = format!(
                "this pins `{wanted}`, but {package} {installed} is installed, so it won't load beside it; pin @{installed}"
            );
            let pins = |line: &&str| {
                line.contains(&format!("{package}/"))
                    && [".", ";"]
                        .iter()
                        .any(|end| line.contains(&format!("@{version}{end}")))
            };
            let pinned: Vec<String> = source
                .text
                .lines()
                .find(pins)
                .map(|line| line.trim().to_owned())
                .into_iter()
                .collect();
            source.finding(PINS, message, &pinned)
        })
        .collect())
}

struct RustFile {
    path: PathBuf,
    text: String,
}

impl RustFile {
    fn at(&self, index: usize, column: usize) -> Option<Location> {
        Some(Location {
            file: self.path.display().to_string(),
            line: u32::try_from(index + 1).ok()?,
            column: u32::try_from(column + 1).ok()?,
        })
    }

    fn outside_tests(&self) -> impl Iterator<Item = (usize, &str)> {
        self.text
            .lines()
            .enumerate()
            .take_while(|(_, line)| line.trim() != TESTS_START)
    }
}

struct Code {
    source: Vec<RustFile>,
    tests: Vec<RustFile>,
}

impl Code {
    fn read(folder: &Path) -> Result<Code, String> {
        Ok(Code {
            source: rust_files(&folder.join("src"))?,
            tests: rust_files(&folder.join("tests"))?,
        })
    }

    fn hand_built_envelopes(&self) -> Vec<Finding> {
        self.source
            .iter()
            .filter_map(|file| {
                let (index, column) = file
                    .text
                    .lines()
                    .enumerate()
                    .find_map(|(index, line)| Some((index, line.find("\"causedBy\"")?)))?;
                Some(Finding {
                    lint: FOLD_TESTS,
                    message: "this builds a fold test's events by hand; use mozaic_fold::folded!, which folds at the current version and upcasts older ones".to_owned(),
                    at: file.at(index, column),
                })
            })
            .collect()
    }

    fn approving_tests(&self) -> Vec<Finding> {
        self.tests
            .iter()
            .flat_map(|file| {
                file.text.lines().enumerate().filter_map(|(index, line)| {
                    let column = line.find("chosen")?;
                    line[column..].contains("\"allow").then(|| Finding {
                        lint: APPROVALS,
                        message: "this test allows an agent's permission request; reject or cancel it, so a real agent never runs a tool".to_owned(),
                        at: file.at(index, column),
                    })
                })
            })
            .collect()
    }

    fn typed_package_names(
        &self,
        own: &str,
        installed: &[String],
        crates: &[String],
    ) -> Vec<Finding> {
        self.source
            .iter()
            .flat_map(|file| {
                file.outside_tests().flat_map(move |(index, line)| {
                    literals(line).filter_map(move |(column, literal)| {
                        Some(Finding {
                            lint: PACKAGE_NAMES,
                            message: typed_out(literal, own, installed, crates)?,
                            at: file.at(index, column),
                        })
                    })
                })
            })
            .collect()
    }
}

fn typed_out(literal: &str, own: &str, installed: &[String], crates: &[String]) -> Option<String> {
    let (namespace, name) = literal.split_once(':')?;
    let module = format!("{namespace}_{name}").replace('-', "_");
    if literal == own {
        return Some(format!(
            "`\"{literal}\"` is this extension's own package; use crate::{module}::PACKAGE"
        ));
    }
    if crates.contains(&format!("{namespace}-{name}")) {
        return Some(format!(
            "`\"{literal}\"` is typed out; use {module}::PACKAGE"
        ));
    }
    let meant = near_miss(literal, installed)?;
    Some(format!(
        "no installed package is named `{literal}`; use {meant}'s generated PACKAGE"
    ))
}

fn literals(line: &str) -> impl Iterator<Item = (usize, &str)> {
    let quotes: Vec<usize> = line.match_indices('"').map(|(at, _)| at).collect();
    let (pairs, _) = quotes.as_chunks::<2>();
    pairs
        .iter()
        .map(|[open, close]| (*open, &line[open + 1..*close]))
        .filter(|(_, literal)| is_package_name(literal))
        .collect::<Vec<_>>()
        .into_iter()
}

fn is_package_name(literal: &str) -> bool {
    let word = |part: &str| {
        part.starts_with(|first: char| first.is_ascii_lowercase())
            && part
                .chars()
                .all(|each| each.is_ascii_lowercase() || each.is_ascii_digit() || each == '-')
    };
    literal
        .split_once(':')
        .is_some_and(|(namespace, name)| word(namespace) && word(name))
}

fn near_miss<'a>(literal: &str, installed: &'a [String]) -> Option<&'a str> {
    if installed.iter().any(|package| package == literal) {
        return None;
    }
    installed
        .iter()
        .find(|package| (1..=NEAR_MISS).contains(&distance(literal, package)))
        .map(String::as_str)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, left) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, right) in b.iter().enumerate() {
            let above = row[j + 1];
            row[j + 1] = (above + 1)
                .min(row[j] + 1)
                .min(diagonal + usize::from(left != *right));
            diagonal = above;
        }
    }
    row[b.len()]
}

fn rust_files(dir: &Path) -> Result<Vec<RustFile>, String> {
    let mut found = Vec::new();
    if !dir.is_dir() {
        return Ok(found);
    }
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|error| format!("{}: {error}", dir.display()))?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            found.extend(rust_files(&path)?);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            let text = read(&path)?;
            found.push(RustFile { path, text });
        }
    }
    Ok(found)
}

fn crates(folder: &Path) -> Result<Vec<String>, String> {
    let path = folder.join("Cargo.toml");
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let manifest: toml::Table =
        toml::from_str(&read(&path)?).map_err(|error| format!("{}: {error}", path.display()))?;
    Ok(manifest
        .get("dependencies")
        .and_then(toml::Value::as_table)
        .map(|dependencies| dependencies.keys().cloned().collect())
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .canonicalize()
            .unwrap()
    }

    fn extensions(parent: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> = std::fs::read_dir(parent)
            .unwrap()
            .filter_map(|entry| entry.ok().map(|entry| entry.path()))
            .filter(|folder| folder.join("mozaic.toml").is_file())
            .collect();
        found.sort();
        found
    }

    fn file(path: &str, text: &str) -> RustFile {
        RustFile {
            path: path.into(),
            text: text.to_owned(),
        }
    }

    fn lines(found: &[Finding]) -> Vec<(&'static str, u32)> {
        found
            .iter()
            .map(|finding| (finding.lint, finding.at.as_ref().map_or(0, |at| at.line)))
            .collect()
    }

    #[test]
    fn a_typed_package_name_points_at_its_constant_and_a_near_miss_is_caught() {
        let code = Code {
            source: vec![file(
                "src/reactor.rs",
                "const OWN: &str = \"me:watch\";\nconst GIT: &str = \"mozaic:git\";\nconst WORK: &str = \"mozaic:workspaces\";\nconst PANEL: &str = \"terminal:1\";\nconst APP: &str = \"mozaic:app\";\nconst SHELL: &str = \"mozaic:terminal/shell\";\n#[cfg(test)]\nmod tests {\n    const OWN: &str = \"me:watch\";\n}\n",
            )],
            tests: Vec::new(),
        };
        let installed = ["me:watch", "mozaic:git", "mozaic:workspace"].map(String::from);
        let found = code.typed_package_names("me:watch", &installed, &["mozaic-git".to_owned()]);
        assert_eq!(
            lines(&found),
            [(PACKAGE_NAMES, 1), (PACKAGE_NAMES, 2), (PACKAGE_NAMES, 3)]
        );
        assert!(found[0].message.contains("crate::me_watch::PACKAGE"));
        assert!(found[1].message.contains("mozaic_git::PACKAGE"));
        assert!(found[2].message.contains("mozaic:workspace's"));
    }

    #[test]
    fn a_fold_test_built_by_hand_and_a_test_allowing_an_ask_are_found() {
        let code = Code {
            source: vec![
                file(
                    "src/folds.rs",
                    "fn a() {}\nlet event = json!({\"causedBy\": null});\n",
                ),
                file("src/lib.rs", "fn b() {}\n"),
            ],
            tests: vec![file(
                "tests/replay.rs",
                "answer(AnswerAsk { ask, chosen: Some(\"reject\".into()) });\nanswer(AnswerAsk { ask, chosen: Some(\"allow_once\".into()) });\n",
            )],
        };
        assert_eq!(lines(&code.hand_built_envelopes()), [(FOLD_TESTS, 2)]);
        assert_eq!(lines(&code.approving_tests()), [(APPROVALS, 2)]);
    }

    #[test]
    fn a_query_or_request_claude_cant_reach_is_found_where_its_declared() {
        let repo = repo();
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("jar");
        std::fs::create_dir_all(folder.join("wit")).unwrap();
        std::fs::write(
            folder.join("wit/jar.wit"),
            "/// Keeps snippets.\npackage me:jar@0.1.0;\n\ninterface requests {\n  /// Saves `text` as a snippet.\n  save: func(text: string) -> result<_, string>;\n  /// Keeps snippet `text` for good.\n  keep: func(text: string) -> result<_, string>;\n}\n",
        )
        .unwrap();
        std::fs::write(folder.join(MANIFEST), "not-tools = [\"keep\"]\n").unwrap();
        let paths = Paths::under(&repo.join("target/lint"), &repo);
        let found = lint(&folder, &paths).unwrap();
        assert_eq!(lines(&found), [(TOOLS, 6)]);
        assert!(
            found[0].message.starts_with("`save` isn't a [[tool]]"),
            "{}",
            found[0].message
        );
    }

    #[test]
    fn shipped_extensions_reach_shared_crates_through_the_workspace_so_copies_build() {
        let by_path: Vec<String> = extensions(&repo().join("extensions"))
            .into_iter()
            .filter(|folder| folder.join("Cargo.toml").exists())
            .flat_map(|folder| {
                let text = std::fs::read_to_string(folder.join("Cargo.toml")).unwrap();
                let manifest: toml::Table = toml::from_str(&text).unwrap();
                ["dependencies", "dev-dependencies", "build-dependencies"]
                    .into_iter()
                    .filter_map(|section| manifest.get(section)?.as_table().cloned())
                    .flatten()
                    .filter(|(_, dependency)| dependency.get("path").is_some())
                    .map(|(name, _)| format!("{}: {name}", folder.display()))
                    .collect::<Vec<_>>()
            })
            .collect();
        assert!(by_path.is_empty(), "{}", by_path.join("\n"));
    }

    #[test]
    fn every_shipped_extension_fixture_and_template_lints_clean() {
        let repo = repo();
        let paths = Paths::under(&repo.join("target/lint"), &repo);
        let found: Vec<String> = ["extensions", "fixtures/extensions", "templates"]
            .iter()
            .flat_map(|parent| extensions(&repo.join(parent)))
            .flat_map(|folder| lint(&folder, &paths).unwrap())
            .map(|finding| finding.to_string())
            .collect();
        assert!(found.is_empty(), "{}", found.join("\n"));
    }
}
