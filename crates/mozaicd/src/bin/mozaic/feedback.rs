use std::path::Path;
use std::process::{Command, ExitCode};

use mozaicd::Paths;

use crate::git;
use crate::upstream;

pub const FEEDBACK: &str = "mozaic.feedback";
const LABEL: &str = "feedback";
const MAX_LINK: usize = 7000;
const TRIMMED: &str = "\n\n(Trimmed to fit a link: add the rest of what you wrote here.)";
const WINDOW: &str = "window";
const TITLE_CHARS: usize = 72;

#[derive(Debug, PartialEq, Eq)]
pub enum How {
    Customized,
    Linked,
    Yours,
}

#[derive(Debug, PartialEq, Eq)]
pub struct YourExtension {
    pub name: String,
    pub how: How,
}

pub struct About {
    pub version: String,
    pub system: String,
    pub arch: String,
    pub extensions: Vec<YourExtension>,
}

struct Asked<'a> {
    text: &'a str,
    about: Option<&'a str>,
    changing: bool,
    dry_run: bool,
    preview: bool,
}

fn asked(args: &[String]) -> Option<Asked<'_>> {
    let (text, mut rest) = args.split_first()?;
    let mut asked = Asked {
        text,
        about: None,
        changing: false,
        dry_run: false,
        preview: false,
    };
    while let Some((flag, after)) = rest.split_first() {
        rest = match (flag.as_str(), after) {
            ("--about", [about, after @ ..]) => {
                asked.about = Some(about);
                after
            }
            ("--changing", after) => {
                asked.changing = true;
                after
            }
            ("--dry-run", after) => {
                asked.dry_run = true;
                after
            }
            ("--preview", after) => {
                asked.preview = true;
                after
            }
            _ => return None,
        };
    }
    Some(asked)
}

fn changing(paths: &Paths, about: Option<&str>) -> Result<std::path::PathBuf, String> {
    let name = about.ok_or("--changing needs --about, the extension you're changing")?;
    let copy = paths.your_extensions().join(name);
    if copy.join(".git").is_dir() {
        Ok(copy)
    } else {
        Err(format!(
            "you have no copy of {name} to change; mozaic ext customize {name} makes one"
        ))
    }
}

fn about_mozaic(paths: &Paths) -> About {
    About {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        system: system(),
        arch: arch(std::env::consts::ARCH).to_owned(),
        extensions: your_extensions(&paths.your_extensions(), &paths.sdk.join("extensions")),
    }
}

fn dry_run_added(about: Option<&str>) -> Result<ExitCode, String> {
    let paths = Paths::from_env().map_err(|error| format!("{error:#}"))?;
    println!("{}", added(about, &about_mozaic(&paths)).join("\n"));
    Ok(ExitCode::SUCCESS)
}

fn previewed(text: &str, about: Option<&str>) -> Result<ExitCode, String> {
    let paths = Paths::from_env().map_err(|error| format!("{error:#}"))?;
    println!("{}", body(text, about, &about_mozaic(&paths)));
    Ok(ExitCode::SUCCESS)
}

pub fn feedback(args: &[String]) -> Result<ExitCode, String> {
    let Asked {
        text,
        about,
        changing: is_changing,
        dry_run,
        preview,
    } = asked(args).ok_or_else(|| crate::USAGE.to_owned())?;
    if dry_run {
        return dry_run_added(about);
    }
    if preview {
        return previewed(text, about);
    }
    let Some(title) = title(text) else {
        return Err("say what happened, or what you'd like".to_owned());
    };
    let paths = Paths::from_env().map_err(|error| format!("{error:#}"))?;
    let copy = is_changing.then(|| changing(&paths, about)).transpose()?;
    let about_mozaic = about_mozaic(&paths);
    let body = body(text, about, &about_mozaic);
    let repo = upstream::repo(upstream::configured().as_deref());
    let url = match filed("gh", &repo, &title, &body) {
        Ok(url) => {
            if let Some(copy) = copy {
                git::run(&copy, &["config", "--add", FEEDBACK, &url])?;
            }
            url
        }
        Err(reason) => {
            eprintln!(
                "gh couldn't send it ({reason}), so your browser has the issue filled in: press Submit new issue there"
            );
            opened("open", &new_issue_url(&repo, &title, &body))?
        }
    };
    println!("{url}");
    Ok(ExitCode::SUCCESS)
}

fn labelled(gh: &str, repo: &str) -> bool {
    let Ok(output) = Command::new(gh)
        .args(["label", "list", "--repo", repo, "--search", LABEL])
        .args(["--json", "name"])
        .output()
    else {
        return false;
    };
    serde_json::from_slice::<Vec<serde_json::Value>>(&output.stdout)
        .is_ok_and(|labels| labels.iter().any(|label| label["name"] == LABEL))
}

fn filed(gh: &str, repo: &str, title: &str, body: &str) -> Result<String, String> {
    let mut command = Command::new(gh);
    command
        .args(["issue", "create", "--repo", repo])
        .args(["--title", title, "--body", body]);
    if labelled(gh, repo) {
        command.args(["--label", LABEL]);
    }
    let output = command
        .output()
        .map_err(|error| crate::doctor::unran("gh issue create", &error))?;
    let said = String::from_utf8_lossy(&output.stdout);
    match said.lines().last() {
        Some(url) if output.status.success() => Ok(url.trim().to_owned()),
        _ => Err(String::from_utf8_lossy(&output.stderr).trim().to_owned()),
    }
}

fn encoded(text: &str) -> String {
    text.bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn fitted(body: &str, room: usize) -> String {
    if encoded(body).len() <= room {
        return body.to_owned();
    }
    let room = room.saturating_sub(encoded(TRIMMED).len());
    let mut used = 0;
    let mut kept = String::new();
    for character in body.chars() {
        used += encoded(&character.to_string()).len();
        if used > room {
            break;
        }
        kept.push(character);
    }
    format!("{}{TRIMMED}", kept.trim_end())
}

pub fn new_issue_url(repo: &str, title: &str, body: &str) -> String {
    let start = format!(
        "https://github.com/{repo}/issues/new?labels={LABEL}&title={}&body=",
        encoded(title)
    );
    let room = MAX_LINK.saturating_sub(start.len());
    format!("{start}{}", encoded(&fitted(body, room)))
}

fn opened(open: &str, url: &str) -> Result<String, String> {
    let status = Command::new(open)
        .arg(url)
        .status()
        .map_err(|error| crate::doctor::unran("open", &error))?;
    if status.success() {
        Ok(url.to_owned())
    } else {
        Err(format!(
            "couldn't open your browser: {open} exited with {status}"
        ))
    }
}

pub fn title(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    if line.chars().count() <= TITLE_CHARS {
        return Some(line.to_owned());
    }
    let cut: String = line.chars().take(TITLE_CHARS - 1).collect();
    let words = cut
        .rsplit_once(' ')
        .map_or(cut.as_str(), |(words, _)| words);
    Some(format!("{}…", words.trim_end()))
}

fn named(extension: &YourExtension) -> String {
    match extension.how {
        How::Customized => format!("{} (your copy)", extension.name),
        How::Linked => format!("{} (linked)", extension.name),
        How::Yours => extension.name.clone(),
    }
}

fn about_line(about: &str, extensions: &[YourExtension]) -> String {
    if about == WINDOW {
        return "Mozaic's window".to_owned();
    }
    extensions
        .iter()
        .find(|extension| extension.name == about)
        .map_or_else(|| about.to_owned(), named)
}

pub fn added(about: Option<&str>, mozaic: &About) -> Vec<String> {
    let yours = if mozaic.extensions.is_empty() {
        "none".to_owned()
    } else {
        let names: Vec<String> = mozaic.extensions.iter().map(named).collect();
        names.join(", ")
    };
    let mut lines = Vec::new();
    if let Some(about) = about {
        lines.push(format!("About: {}", about_line(about, &mozaic.extensions)));
    }
    lines.push(format!(
        "Mozaic {} · macOS {} ({})",
        mozaic.version, mozaic.system, mozaic.arch
    ));
    lines.push(format!("Your extensions: {yours}"));
    lines
}

pub fn body(text: &str, about: Option<&str>, mozaic: &About) -> String {
    let mut lines = vec![text.trim().to_owned(), String::new(), "---".to_owned()];
    lines.extend(added(about, mozaic));
    lines.join("\n")
}

fn system() -> String {
    Command::new("sw_vers")
        .arg("-productVersion")
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_else(|| "unknown".to_owned())
}

fn arch(arch: &str) -> &str {
    if arch == "aarch64" { "arm64" } else { arch }
}

fn is_extension(folder: &Path) -> bool {
    folder.join("mozaic.toml").is_file()
}

pub fn your_extensions(yours: &Path, shipped: &Path) -> Vec<YourExtension> {
    let Ok(entries) = std::fs::read_dir(yours) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| !name.starts_with('.') && is_extension(&yours.join(name)))
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let here = yours.join(&name);
            let how = if here.is_symlink() {
                How::Linked
            } else if is_extension(&shipped.join(&name)) {
                How::Customized
            } else {
                How::Yours
            };
            YourExtension { name, how }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(extensions: Vec<YourExtension>) -> About {
        About {
            version: "0.1.0".to_owned(),
            system: "26.5.2".to_owned(),
            arch: "arm64".to_owned(),
            extensions,
        }
    }

    #[test]
    fn an_issue_holds_what_you_wrote_what_its_about_and_your_mozaic() {
        let yours = vec![
            YourExtension {
                name: "git".to_owned(),
                how: How::Customized,
            },
            YourExtension {
                name: "pr-watch".to_owned(),
                how: How::Yours,
            },
        ];
        assert_eq!(
            body(
                " Branches should show ahead and behind \n",
                Some("git"),
                &about(yours)
            ),
            "Branches should show ahead and behind\n\n---\nAbout: git (your copy)\nMozaic 0.1.0 · macOS 26.5.2 (arm64)\nYour extensions: git (your copy), pr-watch"
        );
        assert_eq!(
            body("The rail is too wide", Some("window"), &about(Vec::new())),
            "The rail is too wide\n\n---\nAbout: Mozaic's window\nMozaic 0.1.0 · macOS 26.5.2 (arm64)\nYour extensions: none"
        );
        assert_eq!(
            body("Hi", None, &about(Vec::new())),
            "Hi\n\n---\nMozaic 0.1.0 · macOS 26.5.2 (arm64)\nYour extensions: none"
        );
    }

    #[test]
    fn a_dry_run_names_only_what_would_be_added() {
        let flags = |args: &[&str]| {
            asked(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
                .map(|asked| asked.dry_run)
        };
        assert_eq!(flags(&["", "--dry-run"]), Some(true));
        assert_eq!(flags(&["Hi"]), Some(false));
        assert_eq!(
            added(Some("window"), &about(Vec::new())),
            [
                "About: Mozaic's window",
                "Mozaic 0.1.0 · macOS 26.5.2 (arm64)",
                "Your extensions: none"
            ]
        );
        assert_eq!(
            added(None, &about(Vec::new())),
            [
                "Mozaic 0.1.0 · macOS 26.5.2 (arm64)",
                "Your extensions: none"
            ]
        );
    }

    #[test]
    fn a_preview_prints_the_body_an_issue_would_have() {
        let flags = |args: &[&str]| {
            asked(&args.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>())
                .map(|asked| asked.preview)
        };
        assert_eq!(flags(&["Hi", "--about", "git", "--preview"]), Some(true));
        assert_eq!(flags(&["Hi"]), Some(false));
    }

    #[test]
    fn an_issues_title_is_its_first_line_cut_short() {
        assert_eq!(
            title("\n  Make tabs wider\nThey're cramped"),
            Some("Make tabs wider".to_owned())
        );
        assert_eq!(title("  \n "), None);
        let long = "word ".repeat(30);
        let cut = title(&long).unwrap();
        assert_eq!(cut, format!("{}…", ["word"; 14].join(" ")));
        assert_eq!(title(&"x".repeat(80)).unwrap().chars().count(), TITLE_CHARS);
    }

    fn fake(dir: &Path, name: &str, script: &str) -> String {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        path.display().to_string()
    }

    #[test]
    fn an_issue_is_filed_with_the_feedback_label_only_when_the_repo_has_one() {
        let dir = tempfile::tempdir().unwrap();
        let asked = dir.path().join("asked");
        let script = format!(
            "if [ \"$1\" = label ]; then cat {}; exit; fi\nprintf '%s\\n' \"$@\" > {}\necho https://github.com/autumn-air/mozaic/issues/9",
            dir.path().join("labels").display(),
            asked.display()
        );
        let gh = fake(dir.path(), "gh", &script);
        let filed_with = |labels: &str| {
            std::fs::write(dir.path().join("labels"), labels).unwrap();
            let url = filed(&gh, "autumn-air/mozaic", "Wide rail", "It is wide").unwrap();
            (url, std::fs::read_to_string(&asked).unwrap())
        };
        let (url, said) = filed_with(r#"[{"name":"feedback"}]"#);
        assert_eq!(url, "https://github.com/autumn-air/mozaic/issues/9");
        assert!(said.contains("--repo\nautumn-air/mozaic\n"), "{said}");
        assert!(said.contains("--label\nfeedback\n"), "{said}");
        let (_, said) = filed_with("[]");
        assert!(!said.contains("--label"), "{said}");
    }

    #[test]
    fn an_issue_that_gh_cant_file_says_why_so_the_browser_can_take_over() {
        let dir = tempfile::tempdir().unwrap();
        let gh = fake(
            dir.path(),
            "gh",
            "echo 'To get started with GitHub CLI, please run: gh auth login' >&2\nexit 4",
        );
        let reason = filed(&gh, "autumn-air/mozaic", "Hi", "Hi").unwrap_err();
        assert!(reason.contains("gh auth login"), "{reason}");
        let missing = filed(
            &dir.path().join("none").display().to_string(),
            "autumn-air/mozaic",
            "Hi",
            "Hi",
        )
        .unwrap_err();
        assert!(missing.contains("isn't installed"), "{missing}");
    }

    #[test]
    fn the_browser_gets_the_issue_filled_in_and_cut_to_fit_a_link() {
        let url = new_issue_url("autumn-air/mozaic", "The rail & more", "Line one\nLine two");
        assert_eq!(
            url,
            "https://github.com/autumn-air/mozaic/issues/new?labels=feedback&title=The%20rail%20%26%20more&body=Line%20one%0ALine%20two"
        );
        let long = new_issue_url("autumn-air/mozaic", "Hi", &"é".repeat(5000));
        assert!(long.len() <= MAX_LINK, "{}", long.len());
        assert!(long.ends_with(&encoded(TRIMMED)));
    }

    #[test]
    fn the_filled_in_issue_is_opened_with_the_systems_open_command() {
        let dir = tempfile::tempdir().unwrap();
        let asked = dir.path().join("asked");
        let open = fake(
            dir.path(),
            "open",
            &format!("printf '%s' \"$1\" > {}", asked.display()),
        );
        assert_eq!(opened(&open, "https://x/y?a=b").unwrap(), "https://x/y?a=b");
        assert_eq!(std::fs::read_to_string(&asked).unwrap(), "https://x/y?a=b");
        let failing = fake(dir.path(), "fails", "exit 1");
        assert!(
            opened(&failing, "https://x")
                .unwrap_err()
                .contains("couldn't open")
        );
    }

    #[test]
    fn your_extensions_say_which_are_copies_links_or_your_own() {
        let root = tempfile::tempdir().unwrap();
        let (yours, shipped, elsewhere) = (
            root.path().join("yours"),
            root.path().join("shipped"),
            root.path().join("elsewhere"),
        );
        for folder in [
            yours.join("git"),
            yours.join("pr-watch"),
            yours.join(".hidden"),
            shipped.join("git"),
            elsewhere.join("linked"),
        ] {
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(folder.join("mozaic.toml"), "").unwrap();
        }
        std::fs::create_dir_all(yours.join("target")).unwrap();
        std::os::unix::fs::symlink(elsewhere.join("linked"), yours.join("linked")).unwrap();
        let named = |name: &str, how| YourExtension {
            name: name.to_owned(),
            how,
        };
        assert_eq!(
            your_extensions(&yours, &shipped),
            vec![
                named("git", How::Customized),
                named("linked", How::Linked),
                named("pr-watch", How::Yours),
            ]
        );
        assert_eq!(
            your_extensions(&root.path().join("none"), &shipped),
            Vec::new()
        );
    }
}
