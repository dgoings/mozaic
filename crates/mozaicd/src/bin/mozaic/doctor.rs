use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use mozaicd::Paths;

const YES: &str = "--yes";
const TARGETS: [&str; 2] = ["wasm32-unknown-unknown", "wasm32-wasip2"];
const RUST: &str = "1.99";
const BUN: &str = "1.4.0";
const BUILDING: &str = "Building extensions";
const SHARING: &str = "Send feedback and Offer it back…";

#[derive(Debug, Default)]
pub struct Found {
    pub rustc: Option<String>,
    pub rustup: bool,
    pub targets: Vec<String>,
    pub wasm_tools: Option<String>,
    pub git: Option<String>,
    pub node: Option<String>,
    pub npm: Option<String>,
    pub claude: Option<String>,
    pub gh: Option<String>,
    pub gh_signed_in: bool,
    pub docker: Option<String>,
    pub bun: Option<String>,
    pub brew: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Fix {
    Run(String),
    Visit(String),
}

#[derive(Debug, PartialEq, Eq)]
pub struct Check {
    pub group: &'static str,
    pub name: String,
    pub problem: Option<String>,
    pub fix: Option<Fix>,
}

impl Check {
    fn found(group: &'static str, name: &str, version: Option<&String>, fix: Fix) -> Check {
        match version {
            Some(version) => Check {
                group,
                name: format!("{name} {version}"),
                problem: None,
                fix: None,
            },
            None => Check {
                group,
                name: name.to_owned(),
                problem: Some("isn't installed".to_owned()),
                fix: Some(fix),
            },
        }
    }

    fn required(&self) -> bool {
        self.group == BUILDING
    }
}

pub fn unran(what: &str, error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        format!("couldn't run {what}: it isn't installed, and mozaic doctor can set it up")
    } else {
        format!("running {what}: {error}")
    }
}

fn numbers(version: &str) -> Vec<u64> {
    version
        .split(['.', '-', ' '])
        .map_while(|part| part.parse().ok())
        .collect()
}

fn at_least(version: &str, wanted: &str) -> bool {
    let (have, wanted) = (numbers(version), numbers(wanted));
    (0..3)
        .map(|at| {
            (
                have.get(at).copied().unwrap_or(0),
                wanted.get(at).copied().unwrap_or(0),
            )
        })
        .find(|(have, wanted)| have != wanted)
        .is_none_or(|(have, wanted)| have > wanted)
}

fn installed(brew: bool, formula: &str, otherwise: Fix) -> Fix {
    if brew {
        Fix::Run(format!("brew install {formula}"))
    } else {
        otherwise
    }
}

fn rust(found: &Found, wanted: &str) -> Check {
    let install = "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y";
    let (name, problem, fix) = match (&found.rustc, found.rustup) {
        (None, _) | (_, false) => (
            "Rust".to_owned(),
            Some("isn't installed".to_owned()),
            Some(Fix::Run(install.to_owned())),
        ),
        (Some(version), true) if !at_least(version, wanted) => (
            format!("Rust {version}"),
            Some(format!("is older than the {wanted} extensions need")),
            Some(Fix::Run(
                "rustup default stable && rustup update stable".to_owned(),
            )),
        ),
        (Some(version), true) => (format!("Rust {version}"), None, None),
    };
    Check {
        group: BUILDING,
        name,
        problem,
        fix,
    }
}

fn targets(found: &Found) -> impl Iterator<Item = Check> + '_ {
    TARGETS.into_iter().map(|target| {
        let added = found.targets.iter().any(|have| have == target);
        Check {
            group: BUILDING,
            name: format!("{target} target"),
            problem: (!added).then(|| "isn't added".to_owned()),
            fix: (!added).then(|| Fix::Run(format!("rustup target add {target}"))),
        }
    })
}

pub fn checks(found: &Found, wanted: &str) -> Vec<Check> {
    let brew = found.brew;
    let mut checks = vec![rust(found, wanted)];
    checks.extend(targets(found));
    checks.extend([
        Check::found(
            BUILDING,
            "wasm-tools",
            found.wasm_tools.as_ref(),
            installed(
                brew,
                "wasm-tools",
                Fix::Run("cargo install wasm-tools --locked".to_owned()),
            ),
        ),
        Check::found(
            BUILDING,
            "git",
            found.git.as_ref(),
            Fix::Run("xcode-select --install".to_owned()),
        ),
        Check::found(
            "Claude in Mozaic",
            "node",
            found.node.as_ref(),
            installed(brew, "node", Fix::Visit("https://nodejs.org".to_owned())),
        ),
        Check::found(
            "Claude in Mozaic",
            "npm",
            found.npm.as_ref(),
            installed(brew, "node", Fix::Visit("https://nodejs.org".to_owned())),
        ),
        Check::found(
            "Claude in Mozaic",
            "Claude Code",
            found.claude.as_ref(),
            Fix::Run("curl -fsSL https://claude.ai/install.sh | bash".to_owned()),
        ),
        Check::found(
            SHARING,
            "gh",
            found.gh.as_ref(),
            installed(brew, "gh", Fix::Visit("https://cli.github.com".to_owned())),
        ),
    ]);
    checks.extend(signed_in(found));
    checks.extend([
        Check::found(
            "Terminals in containers",
            "Docker",
            found.docker.as_ref(),
            Fix::Visit("https://www.docker.com/products/docker-desktop/".to_owned()),
        ),
        bun(found),
    ]);
    checks
}

fn bun(found: &Found) -> Check {
    let group = "Working on Mozaic itself";
    match &found.bun {
        Some(version) if !at_least(version, BUN) => Check {
            group,
            name: format!("bun {version}"),
            problem: Some(format!(
                "is older than {BUN}, and an older bun rewrites bun.lock"
            )),
            fix: Some(Fix::Run("bun upgrade".to_owned())),
        },
        version => Check::found(
            group,
            "bun",
            version.as_ref(),
            Fix::Run("curl -fsSL https://bun.sh/install | bash".to_owned()),
        ),
    }
}

fn signed_in(found: &Found) -> Option<Check> {
    found.gh.as_ref()?;
    Some(Check {
        group: SHARING,
        name: "gh signed in".to_owned(),
        problem: (!found.gh_signed_in).then(|| "isn't signed in".to_owned()),
        fix: (!found.gh_signed_in).then(|| Fix::Run("gh auth login".to_owned())),
    })
}

struct Shell {
    path: String,
    dir: PathBuf,
}

impl Shell {
    fn new(home: &Path, dir: PathBuf) -> Shell {
        let tools = [".cargo/bin", ".bun/bin", ".local/bin"]
            .map(|tools| home.join(tools).display().to_string());
        let path = std::env::var("PATH").unwrap_or_default();
        Shell {
            path: format!("{}:{path}", tools.join(":")),
            dir,
        }
    }

    fn command(&self, program: &str) -> Command {
        let mut command = Command::new(program);
        command.env("PATH", &self.path).current_dir(&self.dir);
        command
    }

    fn said(&self, program: &str, args: &[&str]) -> Option<String> {
        let output = self
            .command(program)
            .args(args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()
            .filter(|output| output.status.success())?;
        Some(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    }

    fn version(&self, program: &str) -> Option<String> {
        let said = self.said(program, &["--version"])?;
        let line = said.lines().next().unwrap_or_default();
        Some(
            line.split_whitespace()
                .find(|word| {
                    word.trim_start_matches('v')
                        .starts_with(|first: char| first.is_ascii_digit())
                })
                .unwrap_or(line)
                .trim_end_matches(',')
                .to_owned(),
        )
    }

    fn look(&self) -> Found {
        Found {
            rustc: self.version("rustc"),
            rustup: self.said("rustup", &["--version"]).is_some(),
            targets: self
                .said("rustup", &["target", "list", "--installed"])
                .map(|listed| listed.lines().map(str::to_owned).collect())
                .unwrap_or_default(),
            wasm_tools: self.version("wasm-tools"),
            git: self.version("git"),
            node: self.version("node"),
            npm: self.version("npm"),
            claude: self.version("claude"),
            gh: self.version("gh"),
            gh_signed_in: self.said("gh", &["auth", "status"]).is_some(),
            docker: self.version("docker"),
            bun: self.version("bun"),
            brew: self.said("brew", &["--version"]).is_some(),
        }
    }

    fn run(&self, line: &str) -> bool {
        self.command("sh")
            .args(["-c", line])
            .status()
            .is_ok_and(|status| status.success())
    }
}

fn wanted_rust(sdk: &Path) -> String {
    std::fs::read_to_string(sdk.join("Cargo.toml"))
        .ok()
        .and_then(|text| text.parse::<toml::Table>().ok())
        .and_then(|manifest| {
            manifest
                .get("workspace")?
                .get("package")?
                .get("rust-version")?
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_else(|| RUST.to_owned())
}

fn shown(checks: &[Check]) {
    let mut group = "";
    for check in checks {
        if check.group != group {
            group = check.group;
            println!("{group}");
        }
        match (&check.problem, &check.fix) {
            (None, _) => println!("  ✓ {}", check.name),
            (Some(problem), Some(Fix::Run(line))) => {
                println!("  ✗ {} {problem}: {line}", check.name)
            }
            (Some(problem), Some(Fix::Visit(url))) => {
                println!("  ✗ {} {problem}: get it from {url}", check.name)
            }
            (Some(problem), None) => println!("  ✗ {} {problem}", check.name),
        }
    }
}

pub fn run(args: &[String]) -> Result<ExitCode, String> {
    let yes = match args {
        [] => false,
        [flag] if flag == YES => true,
        _ => return Err(crate::USAGE.to_owned()),
    };
    let paths = Paths::from_env().map_err(|error| format!("{error:#}"))?;
    let yours = paths.your_extensions();
    let dir = if yours.is_dir() {
        yours
    } else {
        paths.home.clone()
    };
    let shell = Shell::new(&paths.home, dir);
    let wanted = wanted_rust(&paths.sdk);
    let first = checks(&shell.look(), &wanted);
    shown(&first);
    let offered: Vec<&String> = first
        .iter()
        .filter_map(|check| match &check.fix {
            Some(Fix::Run(line)) => Some(line),
            _ => None,
        })
        .fold(Vec::new(), |mut lines, line| {
            if !lines.contains(&line) {
                lines.push(line);
            }
            lines
        });
    let asking = !yes && crate::prompt::answerable();
    let mut ran = false;
    for line in offered {
        if yes || (asking && crate::prompt::confirmed(&format!("Run `{line}`?"), true)) {
            ran = true;
            if !shell.run(line) {
                println!("`{line}` didn't finish; its output above says why.");
            }
        }
    }
    let last = if ran {
        println!();
        let again = checks(&shell.look(), &wanted);
        shown(&again);
        again
    } else {
        first
    };
    let missing: Vec<&str> = last
        .iter()
        .filter(|check| check.required() && check.problem.is_some())
        .map(|check| check.name.as_str())
        .collect();
    if missing.is_empty() {
        println!("You can build extensions.");
        return Ok(ExitCode::SUCCESS);
    }
    println!("Building extensions still needs: {}.", missing.join(", "));
    Ok(ExitCode::from(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Found {
        let have = |version: &str| Some(version.to_owned());
        Found {
            rustc: have("1.99.1"),
            rustup: true,
            targets: TARGETS.map(str::to_owned).to_vec(),
            wasm_tools: have("1.240.0"),
            git: have("2.50.1"),
            node: have("v24.1.0"),
            npm: have("11.3.0"),
            claude: have("2.1.308"),
            gh: have("2.80.0"),
            gh_signed_in: true,
            docker: have("28.3.2"),
            bun: have("1.4.0"),
            brew: true,
        }
    }

    fn problems(found: &Found) -> Vec<(String, Option<Fix>)> {
        checks(found, "1.99")
            .into_iter()
            .filter(|check| check.problem.is_some())
            .map(|check| (check.name, check.fix))
            .collect()
    }

    #[test]
    fn a_tool_that_isnt_installed_points_to_doctor() {
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(
            unran("wasm-tools component new", &missing),
            "couldn't run wasm-tools component new: it isn't installed, and mozaic doctor can set it up"
        );
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(unran("cargo test", &denied).starts_with("running cargo test: "));
    }

    #[test]
    fn everything_installed_has_nothing_to_fix() {
        assert_eq!(problems(&ready()), []);
    }

    #[test]
    fn a_missing_target_is_added_and_only_the_missing_one() {
        let found = Found {
            targets: vec![
                "wasm32-unknown-unknown".to_owned(),
                "aarch64-apple-darwin".to_owned(),
            ],
            ..ready()
        };
        assert_eq!(
            problems(&found),
            [(
                "wasm32-wasip2 target".to_owned(),
                Some(Fix::Run("rustup target add wasm32-wasip2".to_owned()))
            )]
        );
    }

    #[test]
    fn rust_older_than_the_sdk_wants_is_updated() {
        let found = Found {
            rustc: Some("1.85.0".to_owned()),
            ..ready()
        };
        assert_eq!(
            problems(&found),
            [(
                "Rust 1.85.0".to_owned(),
                Some(Fix::Run(
                    "rustup default stable && rustup update stable".to_owned()
                ))
            )]
        );
        assert!(at_least("1.99.1", "1.99"));
        assert!(at_least("1.100.0", "1.99"));
        assert!(!at_least("1.98.9", "1.99"));
    }

    #[test]
    fn bun_older_than_the_lockfile_needs_is_upgraded() {
        let found = Found {
            bun: Some("1.3.11".to_owned()),
            ..ready()
        };
        assert_eq!(
            problems(&found),
            [(
                "bun 1.3.11".to_owned(),
                Some(Fix::Run("bun upgrade".to_owned()))
            )]
        );
    }

    #[test]
    fn without_homebrew_tools_come_from_cargo_or_their_sites() {
        let found = Found {
            wasm_tools: None,
            node: None,
            gh: None,
            brew: false,
            ..ready()
        };
        assert_eq!(
            problems(&found),
            [
                (
                    "wasm-tools".to_owned(),
                    Some(Fix::Run("cargo install wasm-tools --locked".to_owned()))
                ),
                (
                    "node".to_owned(),
                    Some(Fix::Visit("https://nodejs.org".to_owned()))
                ),
                (
                    "gh".to_owned(),
                    Some(Fix::Visit("https://cli.github.com".to_owned()))
                ),
            ]
        );
        let brewed = Found {
            brew: true,
            ..found
        };
        assert_eq!(
            problems(&brewed)[0].1,
            Some(Fix::Run("brew install wasm-tools".to_owned()))
        );
    }

    #[test]
    fn gh_has_to_be_signed_in_to_send_feedback_and_offer_changes() {
        let signed_out = Found {
            gh_signed_in: false,
            ..ready()
        };
        assert_eq!(
            problems(&signed_out),
            [(
                "gh signed in".to_owned(),
                Some(Fix::Run("gh auth login".to_owned()))
            )]
        );
        let uninstalled = Found {
            gh: None,
            gh_signed_in: false,
            ..ready()
        };
        assert_eq!(problems(&uninstalled).len(), 1);
        assert!(
            checks(&signed_out, "1.99")
                .iter()
                .filter(|check| check.problem.is_some())
                .all(|check| !check.required())
        );
    }

    #[test]
    fn only_what_building_needs_is_required() {
        let found = Found {
            docker: None,
            bun: None,
            claude: None,
            ..ready()
        };
        assert!(
            checks(&found, "1.99")
                .iter()
                .filter(|check| check.problem.is_some())
                .all(|check| !check.required())
        );
        let unbuildable = Found {
            git: None,
            ..ready()
        };
        assert!(
            checks(&unbuildable, "1.99")
                .iter()
                .any(|check| check.required() && check.problem.is_some())
        );
    }
}
