#![cfg_attr(not(feature = "reactor"), allow(dead_code))]

use mozaic_ui::Here;

use crate::boxes::{named, side_word};
use crate::mozaic_ds9::{Network, Side};

pub const WORKSPACE: &str = "/home/agent/workspace";
pub const UPLOAD: &str = "upload";
pub const ADAPTER_HOSTS: [&str; 2] = ["nodejs.org", "registry.npmjs.org"];
pub const BASELINE: &str = "git init -q && git add -A && git -c user.name=Mozaic -c user.email=mozaic@localhost -c commit.gpgsign=false commit -q --no-verify --allow-empty -m \"ds9: as uploaded\" && git tag -f ds9-baseline";
pub const BASELINE_TIMEOUT: &str = "10m";
pub const CREATE: &str = "create";
pub const BASELINE_STEP: &str = "baseline";
pub const RUNTIME: &str = "runtime";
const MOST_SLUG: usize = 28;
const SUFFIX: usize = 5;
const ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";
const MOST_ENV_FILES: usize = 20;
const GITHUB: [&str; 3] = [
    "https://github.com/",
    "ssh://git@github.com/",
    "git@github.com:",
];

const TERMINAL: &str = mozaic_terminal::PACKAGE;

pub fn front_terminal(here: &Here) -> Option<&mozaic_ui::NearbyPanel> {
    let mut fronts = here
        .panels
        .iter()
        .filter(|panel| panel.kind == TERMINAL && panel.front);
    let only = fronts.next()?;
    fronts.next().is_none().then_some(only)
}

pub fn front_folder(here: &Here) -> Option<String> {
    front_terminal(here)?.folder.clone()
}

pub fn form_key(folder: &str, asked: Option<&str>) -> String {
    asked.map_or_else(|| folder.to_owned(), |asked| format!("{folder}#{asked}"))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitSaid {
    pub origin: Option<String>,
    pub upstream: Option<String>,
    pub porcelain: Option<String>,
    pub unpushed: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    pub repo: String,
    pub branch: String,
}

impl Repo {
    pub fn source(&self) -> String {
        format!("{}@{}", self.repo, self.branch)
    }
}

pub fn source_of(repo: Option<&Repo>) -> String {
    repo.map_or_else(|| UPLOAD.to_owned(), Repo::source)
}

pub fn repo_from_source(source: &str) -> Option<Repo> {
    let (repo, branch) = source.split_once('@')?;
    Some(Repo {
        repo: repo.to_owned(),
        branch: branch.to_owned(),
    })
}

fn plain_part(part: &str) -> bool {
    !part.is_empty()
        && !part.starts_with(['-', '.'])
        && part
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub fn github_repo(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = GITHUB.iter().find_map(|prefix| url.strip_prefix(prefix))?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let (owner, name) = rest.split_once('/')?;
    (plain_part(owner) && plain_part(name)).then(|| format!("{owner}/{name}"))
}

fn plain_branch(branch: &str) -> bool {
    !branch.is_empty()
        && !branch.starts_with('-')
        && !branch.contains("..")
        && branch
            .chars()
            .all(|letter| !letter.is_control() && !letter.is_whitespace() && letter != '@')
}

pub fn repo_of(said: &GitSaid) -> Option<Repo> {
    let repo = github_repo(said.origin.as_deref()?)?;
    let branch = said.upstream.as_deref()?.trim().strip_prefix("origin/")?;
    let clean = said.porcelain.as_deref()?.trim().is_empty();
    let pushed = said.unpushed.as_deref()?.trim().is_empty();
    (clean && pushed && plain_branch(branch)).then(|| Repo {
        repo,
        branch: branch.to_owned(),
    })
}

pub fn slug(text: &str) -> String {
    let mut slug = String::new();
    for letter in text.to_lowercase().chars() {
        if letter.is_ascii_lowercase() || letter.is_ascii_digit() {
            slug.push(letter);
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let cut: String = slug.chars().take(MOST_SLUG).collect();
    let cut = cut.trim_end_matches('-');
    if cut.is_empty() {
        "box".to_owned()
    } else {
        cut.to_owned()
    }
}

pub fn suffix(mut seed: u64) -> String {
    let base = ALPHABET.len() as u64;
    (0..SUFFIX)
        .map(|_| {
            let letter = ALPHABET[usize::try_from(seed % base).unwrap_or(0)];
            seed /= base;
            char::from(letter)
        })
        .collect()
}

pub fn folder_name(folder: &str) -> &str {
    folder
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or(folder)
}

pub fn suggested_name(folder: &str, seed: u64) -> String {
    format!("ds9-{}-{}", slug(folder_name(folder)), suffix(seed))
}

pub fn network_in(project_file: &str) -> Option<Network> {
    let value: serde_json::Value = serde_json::from_str(project_file).ok()?;
    match value.get("network")?.as_str()? {
        "restricted" => Some(Network::Restricted),
        "open" => Some(Network::Open),
        _ => None,
    }
}

pub fn env_files(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut found: Vec<String> = names
        .into_iter()
        .filter(|name| name.starts_with(".env"))
        .collect();
    found.sort();
    found.truncate(MOST_ENV_FILES);
    found
}

pub fn ttl_fits(ttl: &str) -> bool {
    let mut digits = false;
    for letter in ttl.chars() {
        match letter {
            '0'..='9' => digits = true,
            'h' | 'm' | 's' if digits => digits = false,
            _ => return false,
        }
    }
    !ttl.is_empty() && !digits
}

fn plain_path(path: &str) -> String {
    let mut kept: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                kept.pop();
            }
            part => kept.push(part),
        }
    }
    format!("/{}", kept.join("/"))
}

fn resolved(path: &str) -> String {
    let plain = plain_path(path);
    std::fs::canonicalize(&plain).map_or(plain, |found| found.display().to_string())
}

pub fn folder_fits(folder: &str, homes: &[&str]) -> Result<(), String> {
    if !folder.starts_with('/') {
        return Err(format!("“{folder}” isn't a full path to a folder"));
    }
    let there = resolved(folder);
    let is_home = homes
        .iter()
        .filter(|home| !home.is_empty())
        .any(|home| resolved(home) == there);
    if there == "/" || is_home {
        return Err(format!(
            "Mozaic won't make a sandbox from {folder}: open a terminal in a project's folder first"
        ));
    }
    if folder.chars().any(char::is_control) {
        return Err("That folder's name has control characters".to_owned());
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub name: String,
    pub side: Side,
    pub network: Network,
    pub folder: String,
    pub repo: Option<Repo>,
}

pub fn plan_fits(plan: &Plan, ttl: &str) -> Result<(), String> {
    if !named(&plan.name) {
        return Err(format!(
            "“{}” isn't a name DS9 takes: ds9- then lowercase letters, digits and -, at most 39 characters",
            plan.name
        ));
    }
    if plan.side == Side::Cloud && !ttl_fits(ttl) {
        return Err(format!(
            "Settings → DS9's cloud time limit “{ttl}” isn't a time such as 8h"
        ));
    }
    Ok(())
}

pub fn create_args(plan: &Plan, ttl: &str) -> Vec<String> {
    let mut args: Vec<String> = ["create", "--agent", "claude"].map(str::to_owned).to_vec();
    if plan.side == Side::Cloud {
        args.extend(["--cloud".to_owned(), "--ttl".to_owned(), ttl.to_owned()]);
    }
    args.extend(["--name".to_owned(), plan.name.clone()]);
    if plan.network == Network::Restricted {
        args.push("--restricted".to_owned());
        for host in ADAPTER_HOSTS {
            args.extend(["--allow".to_owned(), host.to_owned()]);
        }
    }
    match &plan.repo {
        Some(repo) => args.extend([
            "--repo".to_owned(),
            repo.repo.clone(),
            "--ref".to_owned(),
            repo.branch.clone(),
        ]),
        None => args.extend(["--upload".to_owned(), plan.folder.clone()]),
    }
    args.push("--json".to_owned());
    args
}

pub fn baseline_args(name: &str, side: Side) -> Vec<String> {
    [
        "exec",
        name,
        &format!("--{}", side_word(side)),
        "--cwd",
        WORKSPACE,
        "--timeout",
        BASELINE_TIMEOUT,
        "--json",
        "--",
        "sh",
        "-c",
        BASELINE,
    ]
    .map(str::to_owned)
    .to_vec()
}

pub struct Tools<'a> {
    pub carrier: &'a str,
    pub sbx: &'a str,
    pub ds9: &'a str,
}

pub fn runtime_args(tools: &Tools, name: &str, side: Side) -> Vec<String> {
    [
        tools.carrier,
        "runtime",
        "--box",
        name,
        "--side",
        side_word(side),
        "--sbx",
        tools.sbx,
        "--ds9",
        tools.ds9,
    ]
    .map(str::to_owned)
    .to_vec()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    Run(&'static str),
    Made,
    Failed(String),
}

pub struct Last<'a> {
    pub step: &'a str,
    pub ok: bool,
    pub said: &'a str,
}

pub fn next(upload: bool, last: Option<&Last>) -> Next {
    let Some(last) = last else {
        return Next::Run(CREATE);
    };
    match (last.step, last.ok) {
        (RUNTIME, _) => Next::Made,
        (CREATE, true) if upload => Next::Run(BASELINE_STEP),
        (CREATE | BASELINE_STEP, true) => Next::Run(RUNTIME),
        (BASELINE_STEP, false) => Next::Failed(format!(
            "it was made, but its baseline commit failed: {}",
            last.said
        )),
        (_, _) => Next::Failed(last.said.to_owned()),
    }
}

pub const MOST_MAKING: usize = 3;
pub const MOST_ASKING: usize = 3;

pub fn room_to_make(making: usize) -> Result<(), String> {
    if making >= MOST_MAKING {
        return Err(format!(
            "Mozaic is already making {MOST_MAKING} sandboxes: wait for one to finish"
        ));
    }
    Ok(())
}

pub fn room_to_ask(asking: usize) -> Result<(), String> {
    if asking >= MOST_ASKING {
        return Err(format!(
            "{MOST_ASKING} New sandbox forms are already waiting for you: answer one first"
        ));
    }
    Ok(())
}

pub fn within_minutes(step: &str) -> u32 {
    match step {
        CREATE => 45,
        crate::back::BRING_BACK => 30,
        _ => 15,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(origin: &str, upstream: &str, porcelain: &str, unpushed: &str) -> GitSaid {
        let some = |text: &str| (text != "!").then(|| text.to_owned());
        GitSaid {
            origin: some(origin),
            upstream: some(upstream),
            porcelain: some(porcelain),
            unpushed: some(unpushed),
        }
    }

    #[test]
    fn a_clean_pushed_github_checkout_is_cloned_from_github() {
        for origin in [
            "git@github.com:octocat/Hello-World.git",
            "https://github.com/octocat/Hello-World",
            "https://github.com/octocat/Hello-World.git\n",
            "ssh://git@github.com/octocat/Hello-World.git",
        ] {
            assert_eq!(
                repo_of(&said(origin, "origin/feature/x\n", "", "")),
                Some(Repo {
                    repo: "octocat/Hello-World".into(),
                    branch: "feature/x".into()
                }),
                "{origin}"
            );
        }
    }

    #[test]
    fn changes_unpushed_commits_no_upstream_or_another_remote_upload_the_folder() {
        let github = "git@github.com:octocat/Hello-World.git";
        for case in [
            said(github, "origin/main", " M src/lib.rs\n", ""),
            said(github, "origin/main", "?? notes.txt\n", ""),
            said(github, "origin/main", "", "4f1c2a9e\n"),
            said(github, "!", "", ""),
            said(github, "fork/main", "", ""),
            said("!", "origin/main", "", ""),
            said(
                "git@gitlab.com:octocat/Hello-World.git",
                "origin/main",
                "",
                "",
            ),
            said(
                "https://github.com.evil.example/octocat/x",
                "origin/main",
                "",
                "",
            ),
            said("https://github.com/octocat", "origin/main", "", ""),
            said("https://github.com/-x/y", "origin/main", "", ""),
            said(github, "origin/--force", "", ""),
            said(github, "origin/main", "!", ""),
            said(github, "origin/main", "", "!"),
        ] {
            assert_eq!(repo_of(&case), None, "{case:?}");
        }
    }

    #[test]
    fn a_name_is_ds9_the_folders_slug_and_five_letters_as_ds9_makes_it() {
        assert_eq!(slug("My Project_2"), "my-project-2");
        assert_eq!(slug("---"), "box");
        assert_eq!(slug(&"a".repeat(40)), "a".repeat(28));
        let name = suggested_name("/Users/someone/code/Mozaic Fork/", 12_345_678);
        assert!(name.starts_with("ds9-mozaic-fork-"), "{name}");
        assert_eq!(name.len(), "ds9-mozaic-fork-".len() + 5);
        assert!(named(&name));
        assert!(named(&suggested_name(&format!("/x/{}", "y".repeat(60)), 0)));
    }

    fn plan(repo: Option<Repo>, side: Side, network: Network) -> Plan {
        Plan {
            name: "ds9-api-k3x9q".into(),
            side,
            network,
            folder: "/Users/someone/api".into(),
            repo,
        }
    }

    #[test]
    fn create_clones_a_repo_or_uploads_the_folder_with_the_side_and_network_picked() {
        let repo = Repo {
            repo: "octocat/api".into(),
            branch: "main".into(),
        };
        assert_eq!(
            create_args(&plan(Some(repo), Side::Laptop, Network::Open), "8h"),
            [
                "create",
                "--agent",
                "claude",
                "--name",
                "ds9-api-k3x9q",
                "--repo",
                "octocat/api",
                "--ref",
                "main",
                "--json"
            ]
        );
        assert_eq!(
            create_args(&plan(None, Side::Cloud, Network::Restricted), "8h"),
            [
                "create",
                "--agent",
                "claude",
                "--cloud",
                "--ttl",
                "8h",
                "--name",
                "ds9-api-k3x9q",
                "--restricted",
                "--allow",
                "nodejs.org",
                "--allow",
                "registry.npmjs.org",
                "--upload",
                "/Users/someone/api",
                "--json"
            ]
        );
    }

    #[test]
    fn the_baseline_runs_only_inside_the_sandbox_after_ds9s_double_dash() {
        let args = baseline_args("ds9-api-k3x9q", Side::Laptop);
        assert_eq!(args[..2], ["exec", "ds9-api-k3x9q"]);
        let split = args.iter().position(|arg| arg == "--").unwrap();
        assert!(args[..split].iter().all(|arg| !arg.contains("git")));
        assert_eq!(args[split + 1..], ["sh", "-c", BASELINE]);
        assert_eq!(args[2..5], ["--local", "--cwd", WORKSPACE]);
        assert_eq!(baseline_args("ds9-a", Side::Cloud)[2], "--cloud");
    }

    #[test]
    fn a_make_creates_then_baselines_an_upload_then_installs_claudes_adapter() {
        let last = |step, ok| Last {
            step,
            ok,
            said: "no",
        };
        assert_eq!(next(true, None), Next::Run(CREATE));
        assert_eq!(
            next(true, Some(&last(CREATE, true))),
            Next::Run(BASELINE_STEP)
        );
        assert_eq!(next(false, Some(&last(CREATE, true))), Next::Run(RUNTIME));
        assert_eq!(
            next(true, Some(&last(BASELINE_STEP, true))),
            Next::Run(RUNTIME)
        );
        assert_eq!(next(true, Some(&last(RUNTIME, false))), Next::Made);
        assert_eq!(
            next(true, Some(&last(CREATE, false))),
            Next::Failed("no".into())
        );
        assert!(
            matches!(next(true, Some(&last(BASELINE_STEP, false))), Next::Failed(why) if why.contains("baseline"))
        );
    }

    #[test]
    fn only_a_time_a_project_folder_and_a_ds9_name_get_through() {
        for good in ["8h", "90m", "1h30m", "45s"] {
            assert!(ttl_fits(good), "{good}");
        }
        for bad in ["", "8", "h", "--force", "8h ", "1d"] {
            assert!(!ttl_fits(bad), "{bad}");
        }
        assert!(folder_fits("/Users/someone/api", &["/Users/someone"]).is_ok());
        for bad in ["/", "/Users/someone", "/Users/someone/", "api", "-rf"] {
            assert!(folder_fits(bad, &["/Users/someone"]).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_home_folder_is_refused_by_where_it_resolves_to_whichever_way_it_is_named() {
        let base = std::env::temp_dir().join(format!("mozaic-ds9-home-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&base));
        let home = base.join("home");
        std::fs::create_dir_all(home.join("api")).unwrap();
        let alias = base.join("alias");
        std::os::unix::fs::symlink(&home, &alias).unwrap();
        let home_said = home.display().to_string();
        let alias_said = alias.display().to_string();
        let project = home.join("api").display().to_string();
        assert!(folder_fits(&project, &[&home_said]).is_ok());
        assert!(folder_fits(&alias_said, &[&home_said]).is_err());
        assert!(folder_fits(&home_said, &[&alias_said]).is_err());
        assert!(folder_fits(&format!("{home_said}/../home"), &[&home_said]).is_err());
        assert!(folder_fits(&home_said, &["", &home_said]).is_err());
        assert!(folder_fits(&project, &["", "/nowhere"]).is_ok());
        drop(std::fs::remove_dir_all(&base));
    }

    fn terminal(panel: &str, folder: Option<&str>, front: bool) -> mozaic_ui::NearbyPanel {
        mozaic_ui::NearbyPanel {
            panel: panel.to_owned(),
            kind: TERMINAL.to_owned(),
            title: panel.to_owned(),
            folder: folder.map(str::to_owned),
            front,
        }
    }

    fn around(panels: Vec<mozaic_ui::NearbyPanel>) -> Here {
        Here {
            workspace: Some("w".to_owned()),
            panels,
            chosen: None,
            home: "/home/me".to_owned(),
            folders: None,
        }
    }

    #[test]
    fn the_form_takes_the_folder_of_the_one_terminal_in_front_and_never_another() {
        let first = terminal("panel:a", Some("/work/first"), false);
        let second = terminal("panel:b", Some("/work/second"), true);
        assert_eq!(
            front_folder(&around(vec![first.clone(), second.clone()])).as_deref(),
            Some("/work/second")
        );
        assert_eq!(
            front_folder(&around(vec![second.clone(), first.clone()])).as_deref(),
            Some("/work/second")
        );
        let nobody = vec![
            first.clone(),
            terminal("panel:b", Some("/work/second"), false),
        ];
        assert_eq!(front_folder(&around(nobody)), None);
        let both = vec![
            first.clone(),
            terminal("panel:b", Some("/work/second"), false),
        ]
        .into_iter()
        .map(|panel| mozaic_ui::NearbyPanel {
            front: true,
            ..panel
        })
        .collect();
        assert_eq!(front_folder(&around(both)), None);
        let unknown = terminal("panel:c", None, true);
        assert_eq!(front_folder(&around(vec![first, unknown])), None);
        let file = mozaic_ui::NearbyPanel {
            kind: "mozaic:file".to_owned(),
            ..second
        };
        assert_eq!(front_folder(&around(vec![file])), None);
    }

    #[test]
    fn a_plan_needs_a_ds9_name_and_a_cloud_time_that_ds9_takes() {
        let mut cloud = plan(None, Side::Cloud, Network::Open);
        assert!(plan_fits(&cloud, "8h").is_ok());
        assert!(plan_fits(&cloud, "--force").is_err());
        cloud.name = "--force".into();
        assert!(plan_fits(&cloud, "8h").is_err());
    }

    #[test]
    fn the_network_and_env_files_come_from_the_folders_top() {
        assert_eq!(
            network_in(r#"{"network": "restricted", "allow": ["x"]}"#),
            Some(Network::Restricted)
        );
        assert_eq!(network_in(r#"{"kits": []}"#), None);
        assert_eq!(network_in("not json"), None);
        assert_eq!(
            env_files([".env.local", "src", ".env", ".envrc", "README.md"].map(str::to_owned)),
            [".env", ".env.local", ".envrc"]
        );
    }

    #[test]
    fn only_a_few_sandboxes_are_made_or_asked_about_at_once() {
        assert!(room_to_make(MOST_MAKING - 1).is_ok());
        assert!(room_to_make(MOST_MAKING).is_err());
        assert!(room_to_ask(MOST_ASKING - 1).is_ok());
        assert!(room_to_ask(MOST_ASKING).is_err());
    }

    #[test]
    fn a_source_reads_back_as_the_repo_it_names() {
        let repo = Repo {
            repo: "octocat/api".into(),
            branch: "feature/x".into(),
        };
        assert_eq!(source_of(Some(&repo)), "octocat/api@feature/x");
        assert_eq!(repo_from_source(&source_of(Some(&repo))), Some(repo));
        assert_eq!(source_of(None), "upload");
        assert_eq!(repo_from_source("upload"), None);
    }
}
