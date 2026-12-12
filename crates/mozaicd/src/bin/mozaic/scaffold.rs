use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use mozaicd::{BUILDING, Paths};

use crate::git;

pub const GUIDE: &str = "AGENTS.md";
const LEFT_BEHIND: [&str; 5] = ["target", ".git", BUILDING, "folds.wasm", "reactor.wasm"];
const TEMPLATE: &str = "sidebar-app";
const EXAMPLE: &str = "me:";

pub fn new(args: &[String]) -> Result<ExitCode, String> {
    let (name, template) = match args {
        [name] => (name.as_str(), TEMPLATE),
        [name, flag, template] if flag == "--template" => (name.as_str(), template.as_str()),
        _ => return Err(crate::USAGE.to_owned()),
    };
    if !named(name) {
        return Err(format!(
            "`{name}` can't name an extension: use lowercase letters, digits, and dashes, starting with a letter, like branch-notes"
        ));
    }
    let paths = Paths::from_env().map_err(|error| format!("{error:#}"))?;
    let source = paths.sdk.join("templates").join(template);
    let example = example_of(&source).ok_or_else(|| {
        format!(
            "Mozaic has no template named {template} (looked in {})",
            source.display()
        )
    })?;
    let folder = fresh_folder(&paths, name, "pick another name")?;
    copy_tree(&source, &folder, &|text: &str| {
        renamed(text, &example, name)
    })?;
    let guide =
        read(&folder.join(GUIDE)).unwrap_or_default() + &installed(&paths, name) + &more(&paths);
    seed(
        &folder,
        &guide,
        &format!("Started from the {template} template"),
    )?;
    if let Err(problem) = crate::build::build(&folder, &folder) {
        eprintln!("mozaic ext new: {problem}");
        return Ok(ExitCode::from(1));
    }
    println!(
        "made {name} from the {template} template in {}; Mozaic loads it within a few seconds",
        folder.display()
    );
    Ok(ExitCode::SUCCESS)
}

pub fn named(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn example_of(template: &Path) -> Option<String> {
    let wit = std::fs::read_dir(template.join("wit"))
        .ok()?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .find(|path| path.extension().is_some_and(|extension| extension == "wit"))?;
    let text = read(&wit)?;
    let line = text
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("package "))?;
    let named = line.strip_prefix("package ")?.split('@').next()?;
    named.strip_prefix(EXAMPLE).map(str::to_owned)
}

fn renamed(text: &str, example: &str, name: &str) -> String {
    text.replace(example, name)
        .replace(&example.replace('-', "_"), &name.replace('-', "_"))
        .replace(&human(example), &human(name))
}

fn human(name: &str) -> String {
    let spaced = name.replace('-', " ");
    let mut letters = spaced.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

struct Installed {
    folder: PathBuf,
    yours: bool,
}

fn installed_extensions(paths: &Paths) -> BTreeMap<String, Installed> {
    let mut found = BTreeMap::new();
    for (dir, yours) in [
        (paths.builtins.clone(), false),
        (paths.your_extensions(), true),
    ] {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let folder = entry.path();
            let Some(name) = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
            else {
                continue;
            };
            if folder.join("mozaic.toml").is_file() {
                found.insert(name, Installed { folder, yours });
            }
        }
    }
    found
}

pub fn list() -> Result<ExitCode, String> {
    let paths = Paths::from_env().map_err(|error| format!("{error:#}"))?;
    for (name, Installed { folder, yours }) in installed_extensions(&paths) {
        let mine = if yours { " (yours)" } else { "" };
        println!("{name}{mine}: {}", package_doc(&folder));
        if let Some(wit) = wit_file(&folder) {
            println!("  {}", wit.display());
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn installed(paths: &Paths, leaving_out: &str) -> String {
    let listed: String = installed_extensions(paths)
        .iter()
        .filter(|(name, _)| *name != leaving_out)
        .map(|(name, Installed { folder, .. })| {
            let wit = wit_file(folder).map_or_else(String::new, |wit| {
                format!(" Its facts, requests, and queries: `{}`.", wit.display())
            });
            format!("- **{name}**: {}{wit}\n", package_doc(folder))
        })
        .collect();
    format!(
        "\n## Already installed\n\nIf one of these already does what you want, change it with Change it with your agent… instead of starting over.\n\n{listed}"
    )
}

pub fn more(paths: &Paths) -> String {
    let guide = paths.sdk.join("docs/extensions");
    format!(
        "\n## More\n\nMozaic's guide to extensions is {}, with a walkthrough beside it ({}). Read it before a change bigger than a few lines.\n",
        guide.join("README.md").display(),
        guide.join("walkthrough.md").display()
    )
}

fn wit_file(folder: &Path) -> Option<PathBuf> {
    std::fs::read_dir(folder.join("wit"))
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|path| path.extension().is_some_and(|extension| extension == "wit"))
}

fn package_doc(folder: &Path) -> String {
    let doc: Vec<String> = wit_file(folder)
        .and_then(|path| read(&path))
        .unwrap_or_default()
        .lines()
        .map_while(|line| line.strip_prefix("///").map(|doc| doc.trim().to_owned()))
        .collect();
    if doc.is_empty() {
        "it doesn't say what it does yet".to_owned()
    } else {
        doc.join(" ")
    }
}

pub fn fresh_folder(paths: &Paths, name: &str, instead: &str) -> Result<PathBuf, String> {
    let folder = paths.your_extensions().join(name);
    if std::fs::symlink_metadata(&folder).is_ok() {
        return Err(format!("{} already exists, so {instead}", folder.display()));
    }
    std::fs::create_dir_all(&folder).map_err(|error| format!("{}: {error}", folder.display()))?;
    crate::build::mark_building(&folder)?;
    Ok(folder)
}

pub fn copy_tree(from: &Path, to: &Path, renamed: &dyn Fn(&str) -> String) -> Result<(), String> {
    let entries =
        std::fs::read_dir(from).map_err(|error| format!("{}: {error}", from.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| format!("{}: {error}", from.display()))?;
        let file_name = entry.file_name().to_string_lossy().into_owned();
        if LEFT_BEHIND.contains(&file_name.as_str()) {
            continue;
        }
        let (source, copy) = (entry.path(), to.join(renamed(&file_name)));
        if source.is_dir() {
            std::fs::create_dir_all(&copy)
                .map_err(|error| format!("{}: {error}", copy.display()))?;
            copy_tree(&source, &copy, renamed)?;
            continue;
        }
        let bytes =
            std::fs::read(&source).map_err(|error| format!("{}: {error}", source.display()))?;
        let contents = match String::from_utf8(bytes) {
            Ok(text) => renamed(&text).into_bytes(),
            Err(binary) => binary.into_bytes(),
        };
        std::fs::write(&copy, contents).map_err(|error| format!("{}: {error}", copy.display()))?;
    }
    Ok(())
}

pub fn ignore(folder: &Path) -> Result<(), String> {
    write(
        &folder.join(".gitignore"),
        &format!("/{BUILDING}\n/folds.wasm\n/reactor.wasm\n"),
    )
}

pub fn seed(folder: &Path, guide: &str, message: &str) -> Result<(), String> {
    ignore(folder)?;
    write(&folder.join(GUIDE), guide)?;
    write(&folder.join("CLAUDE.md"), &format!("@{GUIDE}\n"))?;
    git::run(folder, &["init", "--quiet"])?;
    write(
        &folder.join(".git/info/exclude"),
        &format!("/{GUIDE}\n/CLAUDE.md\n"),
    )?;
    git::run(folder, &["add", "--all"])?;
    git::run(
        folder,
        &[
            "-c",
            "user.name=Mozaic",
            "-c",
            "user.email=mozaic@localhost",
            "commit",
            "--quiet",
            "--message",
            message,
        ],
    )?;
    Ok(())
}

fn read(path: &Path) -> Option<String> {
    std::fs::read_to_string(path).ok()
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_template_is_renamed_in_every_spelling_its_example_uses() {
        let text = "package me:branch-notes; mod me_branch_notes; title = \"Branch notes\"";
        assert_eq!(
            renamed(text, "branch-notes", "pr-watch"),
            "package me:pr-watch; mod me_pr_watch; title = \"Pr watch\""
        );
        assert!(named("pr-watch2"));
        assert!(!named("PR"));
        assert!(!named("2watch"));
        assert!(!named("../git"));
    }
}
