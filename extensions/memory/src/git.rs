use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_reactor::{Command, Process};

const WITHIN_MS: u32 = 20_000;
const MOST_OUTPUT: usize = 64 * 1024;
const QUIETLY: &str = "exec git \"$@\" 2>/dev/null";
const NAME: &str = "Mozaic memory";
const EMAIL: &str = "memory@mozaic.invalid";

#[derive(Default)]
struct Queue {
    running: bool,
    waiting: Vec<(PathBuf, String)>,
}

#[derive(Clone, Default)]
pub struct Commits(Rc<RefCell<Queue>>);

pub fn ours(folder: &Path) -> bool {
    let kept = [
        crate::store::GENERAL,
        crate::store::PROJECTS,
        crate::store::TRASH,
        ".DS_Store",
    ];
    match std::fs::symlink_metadata(folder.join(".git")) {
        Ok(found) => {
            found.is_dir()
                && std::fs::read_to_string(folder.join(".git").join("config"))
                    .is_ok_and(|config| config.contains(EMAIL))
        }
        Err(_) => std::fs::read_dir(folder).is_ok_and(|listed| {
            listed
                .filter_map(Result::ok)
                .all(|entry| kept.contains(&entry.file_name().to_string_lossy().as_ref()))
        }),
    }
}

pub fn first_use(folder: &Path) -> Vec<Vec<String>> {
    if folder.join(".git").exists() {
        return Vec::new();
    }
    [
        vec!["init", "-q"],
        vec!["config", "--local", "user.name", NAME],
        vec!["config", "--local", "user.email", EMAIL],
        vec!["config", "--local", "commit.gpgsign", "false"],
    ]
    .into_iter()
    .map(|args| args.into_iter().map(str::to_owned).collect())
    .collect()
}

pub fn noted(tool: &str, path: &Path) -> String {
    format!("{tool} {}", crate::store::stem(path))
}

pub fn commit_message(written: &[String]) -> String {
    written.join("; ")
}

pub fn commit_args(message: &str) -> Vec<String> {
    [
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "commit.gpgsign=false",
        "-c",
        "core.fsmonitor=false",
        "commit",
        "-q",
        "--no-verify",
        "-m",
        message,
    ]
    .into_iter()
    .map(str::to_owned)
    .collect()
}

pub fn add_args() -> Vec<String> {
    vec!["add".to_owned(), "-A".to_owned()]
}

pub fn command(folder: &str, args: &[String]) -> Command {
    let mut argv: Vec<&str> = vec!["-c", QUIETLY, "git", "-C", folder];
    argv.extend(args.iter().map(String::as_str));
    let mut command = Command::new("/bin/sh", &argv, folder);
    command.env = vec![
        ("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned()),
        ("GIT_EDITOR".to_owned(), "true".to_owned()),
    ];
    command
}

async fn collected(process: Process) -> Option<(Vec<u8>, Option<i32>)> {
    let mut bytes = Vec::new();
    while let Some(chunk) = process.read().await {
        if bytes.len() + chunk.len() > MOST_OUTPUT {
            return None;
        }
        bytes.extend(chunk);
    }
    Some((bytes, process.exited().await))
}

async fn drained(process: Process) {
    while process.read().await.is_some() {}
}

pub async fn ran(command: &Command) -> Result<String, String> {
    let process = Process::start(command);
    let collecting = collected(process);
    let limit = mozaic_reactor::sleep(WITHIN_MS);
    pin_mut!(collecting, limit);
    match future::select(collecting, limit).await {
        Either::Left((Some((bytes, Some(0))), _)) => {
            Ok(String::from_utf8_lossy(&bytes).into_owned())
        }
        Either::Left((Some((_, code)), _)) => Err(match code {
            Some(code) => format!("exit code {code}"),
            None => "no exit code".to_owned(),
        }),
        Either::Left((None, _)) | Either::Right(_) => {
            process.kill();
            mozaic_reactor::spawn(drained(process));
            Err("stopped after 20 s".to_owned())
        }
    }
}

pub async fn root_of(cwd: &str) -> Option<String> {
    let args = ["rev-parse".to_owned(), "--show-toplevel".to_owned()];
    let found = ran(&command(cwd, &args)).await.ok()?;
    let root = found.lines().next()?.trim();
    root.starts_with('/').then(|| root.to_owned())
}

async fn committed(commits: &Commits, folder: &Path) {
    let at = folder.display().to_string();
    if !ours(folder) {
        eprintln!(
            "memory: the memory folder holds other files or a Git repository memory didn't make, so nothing is committed"
        );
        commits.taken(folder);
        return;
    }
    for args in first_use(folder) {
        if let Err(why) = ran(&command(&at, &args)).await {
            eprintln!("memory: git {} failed: {why}", args[0]);
            commits.taken(folder);
            return;
        }
    }
    let message = commit_message(&commits.taken(folder));
    if let Err(why) = ran(&command(&at, &add_args())).await {
        eprintln!("memory: git add failed: {why}");
        return;
    }
    if let Err(why) = ran(&command(&at, &commit_args(&message))).await {
        eprintln!("memory: git commit failed: {why}");
    }
}

impl Commits {
    pub fn wrote(&self, folder: &Path, what: String) {
        let mut queue = self.0.borrow_mut();
        queue.waiting.push((folder.to_owned(), what));
        if queue.running {
            return;
        }
        queue.running = true;
        mozaic_reactor::spawn(committing(self.clone()));
    }

    fn next(&self) -> Option<PathBuf> {
        let mut queue = self.0.borrow_mut();
        let folder = queue.waiting.first().map(|(folder, _)| folder.clone());
        if folder.is_none() {
            queue.running = false;
        }
        folder
    }

    fn taken(&self, folder: &Path) -> Vec<String> {
        let mut queue = self.0.borrow_mut();
        let (same, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut queue.waiting)
            .into_iter()
            .partition(|(each, _)| each == folder);
        queue.waiting = rest;
        same.into_iter().map(|(_, what)| what).collect()
    }
}

async fn committing(commits: Commits) {
    while let Some(folder) = commits.next() {
        committed(&commits, &folder).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commit_names_the_tool_and_slug_and_runs_no_hooks_or_signing() {
        let message =
            commit_message(&["remember green-tea".to_owned(), "forget kettle".to_owned()]);
        let args = commit_args(&message);
        assert_eq!(args.last().unwrap(), "remember green-tea; forget kettle");
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-c", "core.hooksPath=/dev/null"])
        );
        assert!(
            args.windows(2)
                .any(|pair| pair == ["-c", "commit.gpgsign=false"])
        );
        let command = command("/m", &args);
        assert_eq!(command.program, "/bin/sh");
        assert_eq!(&command.args[2..5], ["git", "-C", "/m"]);
        assert!(
            command
                .env
                .contains(&("GIT_TERMINAL_PROMPT".to_owned(), "0".to_owned()))
        );
    }

    #[test]
    fn the_commit_message_holds_the_slug_and_never_the_text() {
        let folder = tempfile::tempdir().unwrap();
        let header = crate::store::Header {
            title: "Door code".to_owned(),
            tags: Vec::new(),
            updated: "2026-12-08T17:00:00Z".to_owned(),
            by: "claude terminal:a".to_owned(),
            root: None,
        };
        let (relative, _) = crate::store::remember(
            folder.path(),
            &crate::store::Place::General,
            &header,
            "The code is 4821",
        )
        .unwrap();
        let noted = noted("remember", &folder.path().join(relative));
        assert_eq!(noted, "remember door-code");
        let args = commit_args(&commit_message(&[noted]));
        assert!(args.iter().all(|arg| !arg.contains("4821")));
        assert!(
            command("/m", &args)
                .args
                .iter()
                .all(|arg| !arg.contains("4821"))
        );
    }

    #[test]
    fn git_runs_only_in_a_folder_of_memories_or_memory_s_own_repository() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("general")).unwrap();
        std::fs::create_dir(folder.path().join(".trash")).unwrap();
        assert!(ours(folder.path()));

        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("general")).unwrap();
        std::fs::write(home.path().join("taxes.pdf"), "mine").unwrap();
        assert!(!ours(home.path()));

        let project = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(project.path().join(".git")).unwrap();
        std::fs::write(
            project.path().join(".git/config"),
            "[user]\n\temail = me@example.com\n",
        )
        .unwrap();
        assert!(!ours(project.path()));

        std::fs::write(
            project.path().join(".git/config"),
            format!("[user]\n\temail = {EMAIL}\n"),
        )
        .unwrap();
        std::fs::write(project.path().join("notes.txt"), "by hand").unwrap();
        assert!(ours(project.path()));
    }

    #[test]
    fn git_is_set_up_only_where_there_is_none() {
        let folder = tempfile::tempdir().unwrap();
        let steps = first_use(folder.path());
        assert_eq!(steps[0], ["init", "-q"]);
        assert!(
            steps
                .iter()
                .all(|step| step[0] != "config" || step[1] == "--local")
        );
        std::fs::create_dir(folder.path().join(".git")).unwrap();
        assert!(first_use(folder.path()).is_empty());
    }
}
