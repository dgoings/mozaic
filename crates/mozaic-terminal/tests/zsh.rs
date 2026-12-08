use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use mozaic_terminal::OutputLine;
use mozaic_terminal::capture::{Capture, Captured};
use mozaic_vt::{Alacritty, Signal, VtEngine};
use portable_pty::{Child, CommandBuilder, PtySize, native_pty_system};

const STARTUP: Duration = Duration::from_secs(40);
const ANSWER: Duration = Duration::from_secs(15);
const COLUMNS: u16 = 400;
fn throwaway_home(name: &str) -> PathBuf {
    mozaic_testing::throwaway_home(Path::new(env!("CARGO_TARGET_TMPDIR")), name)
}

fn launchd_like_zsh(mozaic: bool, fake_home: &Path) -> CommandBuilder {
    let mut command = CommandBuilder::new("/bin/zsh");
    command.env_clear();
    command.arg("-il");
    for key in ["USER", "LOGNAME", "TMPDIR"] {
        if let Ok(value) = std::env::var(key) {
            command.env(key, value);
        }
    }
    command.env(
        "LANG",
        std::env::var("LANG").unwrap_or_else(|_| "en_US.UTF-8".into()),
    );
    command.env("SHELL", "/bin/zsh");
    command.env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
    command.env("TERM", "xterm-256color");
    command.env("COLORTERM", "truecolor");
    command.env("DISABLE_AUTO_UPDATE", "true");
    command.env("HOME", fake_home);
    if mozaic {
        command.env(
            "ZDOTDIR",
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shell/zsh"),
        );
    }
    command.cwd(fake_home);
    command
}

#[derive(Default)]
struct Seen {
    captured: Vec<Captured>,
    prompts: usize,
    empty_reports: usize,
}

struct Shell {
    vt: Arc<Mutex<Alacritty>>,
    seen: Arc<Mutex<Seen>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    child: Box<dyn Child + Send + Sync>,
}

impl Shell {
    fn start(mozaic: bool, fake_home: &Path) -> Self {
        let pair = native_pty_system()
            .openpty(PtySize {
                rows: 40,
                cols: COLUMNS,
                pixel_width: 0,
                pixel_height: 0,
            })
            .unwrap();
        let child = pair
            .slave
            .spawn_command(launchd_like_zsh(mozaic, fake_home))
            .unwrap();
        drop(pair.slave);
        let writer = Arc::new(Mutex::new(pair.master.take_writer().unwrap()));
        let vt = Arc::new(Mutex::new(Alacritty::new(COLUMNS, 40, 10_000)));
        let seen = Arc::new(Mutex::new(Seen::default()));
        let mut reader = pair.master.try_clone_reader().unwrap();
        thread::spawn({
            let (vt, seen, writer) = (Arc::clone(&vt), Arc::clone(&seen), Arc::clone(&writer));
            let mut capture = Capture::default();
            let _master = pair.master;
            move || {
                let mut buffer = vec![0; 16 * 1024];
                while let Ok(read) = reader.read(&mut buffer) {
                    if read == 0 {
                        break;
                    }
                    let mut vt = vt.lock().unwrap();
                    let fed = vt.feed(&buffer[..read]);
                    if !fed.replies.is_empty() {
                        drop(writer.lock().unwrap().write_all(&fed.replies));
                    }
                    let captured = capture.marks(&fed.marks, &*vt);
                    let mut seen = seen.lock().unwrap();
                    seen.captured.extend(captured);
                    seen.prompts += fed
                        .marks
                        .iter()
                        .filter(|mark| mark.signal == Signal::InputStart)
                        .count();
                    seen.empty_reports += fed
                        .marks
                        .iter()
                        .filter(|mark| mark.signal == Signal::EmptyInput(true))
                        .count();
                }
            }
        });
        let shell = Shell {
            vt,
            seen,
            writer,
            child,
        };
        if mozaic {
            shell.wait_for("the first prompt", STARTUP, |shell| shell.prompted() > 0);
        }
        shell.wait_stable(Duration::from_millis(800), STARTUP);
        shell
    }

    fn prompted(&self) -> usize {
        self.seen.lock().unwrap().prompts
    }

    fn screen(&self) -> Vec<String> {
        let vt = self.vt.lock().unwrap();
        vt.screen()
            .lines
            .iter()
            .map(|(_, cells)| {
                cells
                    .iter()
                    .map(|cell| cell.c)
                    .collect::<String>()
                    .trim_end()
                    .to_owned()
            })
            .collect()
    }

    fn wait_for(&self, what: &str, timeout: Duration, ready: impl Fn(&Shell) -> bool) {
        let deadline = Instant::now() + timeout;
        while !ready(self) {
            assert!(
                Instant::now() < deadline,
                "timed out waiting for {what}:\n{}",
                self.screen().join("\n")
            );
            thread::sleep(Duration::from_millis(10));
        }
    }

    fn wait_stable(&self, quiet: Duration, timeout: Duration) {
        let deadline = Instant::now() + timeout;
        let mut last = self.screen();
        let mut since = Instant::now();
        while Instant::now() < deadline {
            thread::sleep(Duration::from_millis(50));
            let now = self.screen();
            if now != last {
                last = now;
                since = Instant::now();
            } else if since.elapsed() >= quiet && last.iter().any(|line| !line.is_empty()) {
                return;
            }
        }
        panic!("the screen never settled:\n{}", self.screen().join("\n"));
    }

    fn type_line(&self, text: &str) {
        self.type_keys(&format!("{text}\r"));
    }

    fn type_keys(&self, keys: &str) {
        let mut writer = self.writer.lock().unwrap();
        writer.write_all(keys.as_bytes()).unwrap();
        writer.flush().unwrap();
    }

    fn empty_input(&self) -> bool {
        self.vt.lock().unwrap().screen().empty_input
    }

    fn run(&self, command: &str) -> Ran {
        let (from, prompts) = {
            let seen = self.seen.lock().unwrap();
            (seen.captured.len(), seen.prompts)
        };
        let since = |shell: &Shell| shell.seen.lock().unwrap().captured[from..].to_vec();
        self.type_line(command);
        if command.is_empty() {
            self.wait_for("the next prompt", ANSWER, |shell| {
                shell.prompted() > prompts
            });
            self.wait_stable(Duration::from_millis(300), ANSWER);
        } else {
            self.wait_for(command, ANSWER, |shell| {
                since(shell)
                    .iter()
                    .any(|captured| matches!(captured, Captured::BlockFinished { .. }))
            });
        }
        Ran {
            captured: since(self),
        }
    }

    fn answer(&self, expression: &str) -> String {
        let ran = self.run(&format!("print -r -- \"{expression}\""));
        ran.output().join("\n")
    }

    fn screen_answers(&self) -> Vec<String> {
        self.type_line(&queries_line());
        self.wait_for("the answers", ANSWER, |shell| {
            shell.screen().iter().any(|line| line == QUERIES_DONE)
        });
        self.wait_stable(Duration::from_millis(300), ANSWER);
        answers_in(&self.screen())
    }

    fn block_answers(&self) -> Vec<String> {
        answers_in(&self.run(&queries_line()).output())
    }

    fn prompt_after_marker(&self) -> Vec<String> {
        self.type_line("print -r -- MZQ_READY");
        self.wait_for("the ready marker", ANSWER, |shell| {
            shell.screen().iter().any(|line| line == "MZQ_READY")
        });
        self.wait_stable(Duration::from_millis(300), ANSWER);
        let screen = self.screen();
        let at = screen.iter().position(|line| line == "MZQ_READY").unwrap();
        screen[at + 1..]
            .iter()
            .filter(|line| !line.is_empty())
            .cloned()
            .collect()
    }
}

impl Drop for Shell {
    fn drop(&mut self) {
        drop(self.child.kill());
    }
}

struct Ran {
    captured: Vec<Captured>,
}

impl Ran {
    fn started(&self) -> (String, String, Option<String>) {
        self.captured
            .iter()
            .find_map(|captured| match captured {
                Captured::BlockStarted {
                    command,
                    cwd,
                    styled_command,
                } => Some((
                    command.clone(),
                    cwd.clone(),
                    styled_command
                        .as_ref()
                        .map(|runs| runs.iter().map(|run| run.text.as_str()).collect()),
                )),
                _ => None,
            })
            .expect("a started block")
    }

    fn finished(&self) -> (Option<i32>, &[OutputLine]) {
        self.captured
            .iter()
            .find_map(|captured| match captured {
                Captured::BlockFinished {
                    exit_code, lines, ..
                } => Some((*exit_code, lines.as_slice())),
                _ => None,
            })
            .expect("a finished block")
    }

    fn output(&self) -> Vec<String> {
        self.finished()
            .1
            .iter()
            .map(|line| line.runs.iter().map(|run| run.text.as_str()).collect())
            .collect()
    }

    fn cwd(&self) -> Option<&str> {
        self.captured.iter().find_map(|captured| match captured {
            Captured::CwdChanged(cwd) => Some(cwd.as_str()),
            _ => None,
        })
    }
}

#[test]
#[ignore = "drives a real zsh with your config, so it runs in the real tier"]
fn blocks_work_on_top_of_the_real_config() {
    let shell = Shell::start(true, &throwaway_home("blocks"));
    let echo = shell.run("echo hi");
    let (command, _, styled) = echo.started();
    assert_eq!(command, "echo hi");
    assert_eq!(styled.as_deref(), Some("echo hi"));
    assert_eq!(echo.finished().0, Some(0));
    assert_eq!(echo.output(), ["hi"]);
    assert_eq!(shell.run("false").finished().0, Some(1));
    assert_eq!(shell.run("sh -c 'exit 7'").finished().0, Some(7));
    assert_eq!(shell.run("cd /usr").cwd(), Some("/usr"));
    assert_eq!(shell.run("pwd").started().1, "/usr");
    assert_eq!(shell.run("seq 1 60").output().len(), 60);
    assert_eq!(shell.run("printf no-newline").output(), ["no-newline"]);
    let empty = shell.run("");
    assert!(
        !empty
            .captured
            .iter()
            .any(|captured| matches!(captured, Captured::BlockStarted { .. }))
    );
}

#[test]
#[ignore = "drives a real zsh with your config, so it runs in the real tier"]
fn the_shell_says_when_its_input_is_empty() {
    let shell = Shell::start(true, &throwaway_home("empty-input"));
    shell.wait_for("an empty input", ANSWER, Shell::empty_input);
    shell.wait_stable(Duration::from_millis(300), ANSWER);
    let reports = shell.seen.lock().unwrap().empty_reports;
    shell.type_keys("\x7f");
    shell.wait_for(
        "a report after a key that changes nothing",
        ANSWER,
        |shell| shell.seen.lock().unwrap().empty_reports > reports,
    );
    shell.type_keys("ech");
    shell.wait_for("a typed input", ANSWER, |shell| !shell.empty_input());
    shell.type_keys("\x7f\x7f\x7f");
    shell.wait_for("an empty input again", ANSWER, Shell::empty_input);
    shell.type_keys("ech");
    shell.wait_for("a typed input", ANSWER, |shell| !shell.empty_input());
    shell.type_keys("\x03");
    shell.wait_for("an empty input after ⌃C", ANSWER, Shell::empty_input);
    shell.type_line("sleep 1");
    shell.wait_for("a running command", ANSWER, |shell| !shell.empty_input());
    shell.wait_for("the next prompt's empty input", ANSWER, Shell::empty_input);
}

#[test]
#[ignore = "drives a real zsh with your config, so it runs in the real tier"]
fn a_nested_zsh_loads_the_users_own_config() {
    let shell = Shell::start(true, &throwaway_home("nested"));
    let nested = shell.answer("$(zsh -ic 'print -r -- ${ZDOTDIR-unset}' 2>/dev/null | tail -1)");
    assert_eq!(nested, "unset");
}

const QUERIES: &[(&str, &str)] = &[
    (
        "MZQ_ALIASES",
        "$(alias | wc -l | tr -d ' ') $(alias | shasum | cut -c1-12)",
    ),
    (
        "MZQ_FUNCTIONS",
        "$(print -l ${(k)functions:#(__mz*|add-zle-hook-widget|azhw:*)} | sort | shasum | cut -c1-12)",
    ),
    ("MZQ_PATH", "$(print -r -- $PATH | shasum | cut -c1-12)"),
    ("MZQ_OPTIONS", "$(setopt | shasum | cut -c1-12)"),
    ("MZQ_BINDKEYS", "$(bindkey | wc -l | tr -d ' ')"),
    ("MZQ_ZDOTDIR", "${ZDOTDIR-unset}"),
    ("MZQ_HISTFILE", "$HISTFILE"),
    (
        "MZQ_USER_HOOKS",
        "${#${(@)precmd_functions:#__mz*}} $(print -l -- ${(@)precmd_functions:#__mz*} | shasum | cut -c1-8) / ${#${(@)preexec_functions:#__mz*}} $(print -l -- ${(@)preexec_functions:#__mz*} | shasum | cut -c1-8)",
    ),
    (
        "MZQ_ENV",
        "$(env | grep -v '^_=' | grep -vi '^OLDPWD=' | sort | shasum | cut -c1-12)",
    ),
];

const QUERIES_DONE: &str = "MZQ_DONE";

fn queries_line() -> String {
    QUERIES
        .iter()
        .map(|(key, expression)| format!("print -r -- \"{key}={expression}\""))
        .chain([format!("print -r -- {QUERIES_DONE}")])
        .collect::<Vec<_>>()
        .join("; ")
}

fn answers_in(lines: &[String]) -> Vec<String> {
    QUERIES
        .iter()
        .map(|(key, _)| {
            let marker = format!("{key}=");
            lines
                .iter()
                .rev()
                .find_map(|line| line.strip_prefix(&marker))
                .unwrap_or("missing")
                .trim()
                .to_owned()
        })
        .collect()
}

#[test]
#[ignore = "drives a real zsh with your config, so it runs in the real tier"]
fn the_shell_with_mozaic_matches_the_plain_shell() {
    let fake_home = throwaway_home("compare");
    let plain = Shell::start(false, &fake_home);
    let mozaic = Shell::start(true, &fake_home);
    assert_eq!(
        mozaic.prompt_after_marker(),
        plain.prompt_after_marker(),
        "the prompt should look exactly like the plain shell's"
    );
    let without = plain.screen_answers();
    let with = mozaic.block_answers();
    let differences: Vec<String> = QUERIES
        .iter()
        .zip(without.iter().zip(&with))
        .filter(|(_, (without, with))| without != with)
        .map(|((key, _), (without, with))| format!("{key}: {without} | {with}"))
        .collect();
    assert!(differences.is_empty(), "Mozaic changed {differences:#?}");
}

#[test]
#[ignore = "drives a real zsh with your config, so it runs in the real tier"]
fn the_shell_never_touches_the_real_history_or_z_files() {
    let before = mozaic_testing::real_history();
    let fake_home = throwaway_home("history");
    let shell = Shell::start(true, &fake_home);
    shell.run("echo mozaic-history-probe");
    shell.run("cd /usr");
    shell.run("pwd");
    shell.wait_stable(Duration::from_millis(500), ANSWER);
    drop(shell);
    assert_eq!(
        before,
        mozaic_testing::real_history(),
        "the real ~/.zsh_history or ~/.z changed"
    );
    let history = std::fs::read_to_string(fake_home.join(".zsh_history")).unwrap_or_default();
    assert!(
        history.contains("mozaic-history-probe"),
        "the throwaway HOME should have received the history"
    );
}
