mod build;
mod bump;
mod daemon;
mod doctor;
mod ext;
mod feedback;
mod git;
mod key;
mod lint;
mod mcp;
mod offer;
mod prompt;
mod review;
mod scaffold;
mod setting;
mod share;
mod shipped;
mod upstream;
mod watch;

use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, bail};
use daemon::{Daemon, POOL, absolute_file, socket};
use mozaic_window::{ToDaemon, ToWindow};
use serde_json::{Value, json};

const USAGE: &str = "usage: mozaic stop | mozaic health | mozaic build [extension folder] [--into <folder>] [--watch] [--json] [--release] | mozaic build --prepare <extension folder>... [--release] | mozaic ext list | mozaic ext link <extension folder> | mozaic ext unlink <name> | mozaic ext customize <name> | mozaic ext diff <name> | mozaic ext shipped <name> | mozaic ext reset <name> | mozaic ext retire <name> | mozaic ext offer <name> --review <file> [--title <title>] | mozaic ext offered <name> [--url <url>] | mozaic ext new <name> [--template <template>] | mozaic ext add <git url> [--yes] | mozaic ext update <name> [--yes] | mozaic ext remove <name> | mozaic ext bump [extension folder] [--to <version>] | mozaic test [extension folder] | mozaic lint [extension folder] | mozaic doctor [--yes] | mozaic setting [<extension> <key> [<value>]] | mozaic feedback <what happened or what you'd like> [--about <extension name> | window] [--changing] [--dry-run] [--preview] | mozaic open <file> | mozaic key set <anthropic|openai> | mozaic key remove <anthropic|openai> | mozaic key list | mozaic mcp [reads | acts] | mozaic <a command an extension adds, such as http> [args]";

#[tokio::main]
async fn main() -> anyhow::Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [command, rest @ ..] if command == "build" => Ok(reported("build", build::run(rest))),
        [command, rest @ ..] if command == "ext" => Ok(reported("ext", ext::run(rest))),
        [command, rest @ ..] if command == "test" => Ok(reported("test", test(rest))),
        [command, rest @ ..] if command == "lint" => Ok(reported("lint", lint::run(rest))),
        [command, rest @ ..] if command == "doctor" => Ok(reported("doctor", doctor::run(rest))),
        [command, rest @ ..] if command == "key" => Ok(reported("key", key::run(rest))),
        [command, rest @ ..] if command == "feedback" => {
            Ok(reported("feedback", feedback::feedback(rest)))
        }
        [command, rest @ ..] if command == "setting" => {
            Ok(reported("setting", setting::run(rest).await))
        }
        [command] if command == "stop" => stop().await.map(|()| ExitCode::SUCCESS),
        [command] if command == "health" => health().await.map(|()| ExitCode::SUCCESS),
        [command, file] if command == "open" => open(file).await.map(|()| ExitCode::SUCCESS),
        [command, rest @ ..] if command == "mcp" => match mcp::Part::named(rest) {
            Some(part) => mcp::serve(part).await.map(|()| ExitCode::SUCCESS),
            None => bail!(USAGE),
        },
        [command, rest @ ..] => added(command, rest).await,
        [] => bail!(USAGE),
    }
}

async fn added(name: &str, args: &[String]) -> anyhow::Result<ExitCode> {
    let mut daemon = Daemon::connect(&socket()?).await?;
    let offered = daemon.contributions("shell-command").await?;
    let typ = offered.iter().find_map(|offered| {
        let table: Value = serde_json::from_str(&offered.table).ok()?;
        let request = table["request"].as_str()?;
        (table["name"] == name).then(|| format!("{}/{request}", offered.pkg))
    });
    let Some(typ) = typ else {
        bail!("no extension adds `mozaic {name}`\n{USAGE}");
    };
    let stream = std::env::var("MOZAIC_TERMINAL").unwrap_or_else(|_| POOL.to_owned());
    let cwd = std::env::current_dir()?.display().to_string();
    let colored = std::io::stdout().is_terminal();
    let printed = daemon
        .request(
            &stream,
            &typ,
            &json!({ "args": args, "cwd": cwd, "colored": colored }),
        )
        .await?;
    let text = printed["text"]
        .as_str()
        .context("the command printed nothing readable")?;
    let code = printed["code"]
        .as_u64()
        .and_then(|code| u8::try_from(code).ok())
        .unwrap_or(1);
    let mut stdout = std::io::stdout();
    stdout.write_all(text.as_bytes())?;
    if !text.is_empty() && !text.ends_with('\n') {
        stdout.write_all(b"\n")?;
    }
    Ok(ExitCode::from(code))
}

fn reported(command: &str, result: Result<ExitCode, String>) -> ExitCode {
    result.unwrap_or_else(|problem| {
        eprintln!("mozaic {command}: {problem}");
        ExitCode::from(2)
    })
}

async fn stop() -> anyhow::Result<()> {
    let socket = socket()?;
    let mut daemon = Daemon::connect(&socket).await?;
    daemon.send(&ToDaemon::Stop).await?;
    let deadline = Instant::now() + Duration::from_secs(10);
    while socket.exists() {
        if Instant::now() > deadline {
            bail!("mozaicd didn't stop within 10 s");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("mozaicd stopped");
    Ok(())
}

async fn health() -> anyhow::Result<()> {
    let mut daemon = Daemon::connect(&socket()?).await?;
    daemon.send(&ToDaemon::Health).await?;
    let health = daemon
        .until(|message| match message {
            ToWindow::Health(health) => Some(Ok(health)),
            _ => None,
        })
        .await?;
    println!(
        "writer {}, last seq {}, fold memory {} bytes",
        health.writer, health.last_seq.0, health.fold_memory.0
    );
    Ok(())
}

async fn open(file: &str) -> anyhow::Result<()> {
    let path = absolute_file(file)?;
    let terminal = std::env::var("MOZAIC_TERMINAL").ok();
    Daemon::connect(&socket()?)
        .await?
        .open_file(&path, terminal.as_deref())
        .await
}

fn checkout(folder: &Path) -> Option<PathBuf> {
    folder
        .ancestors()
        .find(|dir| dir.join("scripts/build-wasm").is_file())
        .map(Path::to_path_buf)
}

fn extension(args: &[String]) -> Result<(PathBuf, Option<PathBuf>), String> {
    let given = match args {
        [] => PathBuf::from("."),
        [folder] => PathBuf::from(folder),
        _ => return Err(USAGE.to_owned()),
    };
    let folder = given
        .canonicalize()
        .map_err(|error| format!("{}: {error}", given.display()))?;
    if !folder.join("mozaic.toml").is_file() {
        return Err(format!(
            "{} has no mozaic.toml, so it isn't an extension",
            folder.display()
        ));
    }
    let repo = checkout(&folder);
    Ok((folder, repo))
}

fn test(args: &[String]) -> Result<ExitCode, String> {
    let (folder, repo) = extension(args)?;
    let built = match repo {
        Some(repo) => Command::new(repo.join("scripts/build-wasm"))
            .stdin(Stdio::null())
            .current_dir(&repo)
            .status()
            .map_err(|error| format!("building the extensions: {error}"))?
            .success(),
        None => build::build(&folder, &folder)
            .map_err(|problem| eprintln!("mozaic test: {problem}"))
            .is_ok(),
    };
    if !built {
        return Ok(ExitCode::from(1));
    }
    if !folder.join("Cargo.toml").is_file() {
        println!(
            "{} is data only, so it has no tests to run",
            folder.display()
        );
        return Ok(ExitCode::SUCCESS);
    }
    let tested = Command::new("cargo")
        .stdin(Stdio::null())
        .current_dir(&folder)
        .args(["test", "--quiet", "--manifest-path"])
        .arg(folder.join("Cargo.toml"))
        .args(["--", "--include-ignored"])
        .status()
        .map_err(|error| doctor::unran("cargo test", &error))?;
    Ok(if tested.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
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

    #[test]
    fn an_extension_folder_is_found_inside_its_checkout() {
        let folder = repo().join("extensions/agent");
        let (found, checkout) = extension(&[folder.display().to_string()]).unwrap();
        assert_eq!((found, checkout), (folder, Some(repo())));
    }

    #[test]
    fn a_folder_without_a_manifest_is_refused_and_one_outside_a_checkout_has_none() {
        let crate_folder = repo().join("crates/mozaicd");
        assert_eq!(
            extension(&[crate_folder.display().to_string()]).unwrap_err(),
            format!(
                "{} has no mozaic.toml, so it isn't an extension",
                crate_folder.display()
            )
        );
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("mozaic.toml"), "id = \"x\"\n").unwrap();
        let outside_folder = outside.path().canonicalize().unwrap();
        assert_eq!(
            extension(&[outside_folder.display().to_string()]).unwrap(),
            (outside_folder, None)
        );
        assert_eq!(extension(&["a".into(), "b".into()]).unwrap_err(), USAGE);
    }
}
