use std::collections::HashMap;
use std::time::Duration;

use mozaic_attention::{Outcome, RunFinished};
use mozaic_pty::{
    Cleared, CommandFinished, CommandStarted, End, FolderChanged, ListeningStarted,
    ListeningStopped, Open as OpenShell, Restart as RestartShell, ShellEnded, ShellStarted, Start,
    StopProcess as Stop, StyledRun as Styled, Write,
};
use mozaic_reactor::Restarted;
use mozaic_terminal::excerpt::{excerpt, page_lines, plain};
use mozaic_terminal::{
    Block, BlockFinished, BlockStarted, Close, CloseReply, CommandOutput, CommandOutputReply,
    CwdChanged, FindBlock, LastBlocks, NewTerminalFolder, Open, OpenPage, OpenPageReply, OpenReply,
    OutputLine, OutputText, OutputTextReply, Port, PortClosed, PortOpened, Reactor, RecentCommands,
    RecentCommandsReply, Restart, RestartReply, Run, RunReply, SendInput, SendInputReply,
    SessionEnded, SessionReason, SessionStarted, Settings, Start as StartShell, StartReply,
    StopProcess, StopProcessReply, StyledRun,
};
use mozaic_ui::{Does, Entry, Here, Sent};
use mozaic_web::Show;
use mozaic_wit_json::{Answer, Event, Request, U64, WitResult};

use crate::ran::{self, STOPPED_BY_YOU};

const WITHIN: Duration = Duration::from_secs(30);
const LOOKED_AT: u32 = 40;
const REPEATS: usize = 8;
const ATTENTION: &str = mozaic_attention::PACKAGE;

type Done = WitResult<(), String>;

#[derive(Default)]
pub struct Shells {
    running: HashMap<String, String>,
}

fn forward<R, P>(id: String, stream: String, shell: P) -> Result<Answer<Done>, String>
where
    R: Request<Reply = Done>,
    P: Request<Reply = Done> + Send + 'static,
{
    mozaic_reactor::spawn(async move {
        let done = mozaic_reactor::request(&stream, &shell)
            .await
            .unwrap_or_else(|value| WitResult::Err { value });
        if let Err(reason) = mozaic_reactor::reply::<R>(&id, &done) {
            eprintln!("couldn't answer {id}: {reason}");
        }
    });
    Ok(Answer::Later(WITHIN))
}

const COLUMNS: u16 = 80;
const ROWS: u16 = 24;

fn starting_folder(here: Option<&Here>) -> Option<String> {
    let current = mozaic_reactor::settings_or(Settings::defaults).new_terminal_folder
        == NewTerminalFolder::Current;
    let panels = &here.filter(|_| current)?.panels;
    panels
        .iter()
        .find(|panel| panel.front && panel.folder.is_some())
        .or_else(|| panels.iter().find(|panel| panel.folder.is_some()))
        .and_then(|panel| panel.folder.clone())
}

fn repeats<'a>(commands: impl DoubleEndedIterator<Item = &'a str>) -> Vec<Entry> {
    let mut seen: Vec<&str> = Vec::new();
    for command in commands.rev().map(str::trim) {
        if !command.is_empty() && !seen.contains(&command) {
            seen.push(command);
        }
        if seen.len() == REPEATS {
            break;
        }
    }
    seen.into_iter()
        .map(|command| Entry {
            label: command.to_owned(),
            description: Some("Run again".to_owned()),
            current: false,
            does: Does::Request(Sent {
                request: "run".to_owned(),
                payload: serde_json::json!({ "command": command }).to_string(),
            }),
            fold: None,
        })
        .collect()
}

fn announces(settings: &Settings, command: &str, took: Duration, exit_code: Option<i32>) -> bool {
    let after = Duration::from_secs(u64::from(settings.announce_after));
    let interrupted = exit_code.is_some_and(|code| STOPPED_BY_YOU.contains(&code));
    let first = command.split_whitespace().next().unwrap_or_default();
    !after.is_zero()
        && took >= after
        && (settings.announce_interrupted || !interrupted)
        && !settings.quiet_commands.iter().any(|quiet| quiet == first)
}

fn outcome(exit_code: Option<i32>) -> Outcome {
    match exit_code {
        Some(0) => Outcome::Finished,
        Some(value) => Outcome::Failed { value },
        None => Outcome::Stopped,
    }
}

fn unfinished_command(stream: &str) -> Option<String> {
    let blocks = mozaic_reactor::query(stream, &LastBlocks { count: 1 }).ok()?;
    let last = blocks.into_iter().last().filter(|block| !block.finished)?;
    Some(last.command)
}

fn announce(
    stream: &str,
    finished_by: &str,
    command: String,
    took_ms: U64,
    exit_code: Option<i32>,
) -> Result<(), String> {
    let settings = mozaic_reactor::settings::<Settings>()?;
    if !announces(
        &settings,
        &command,
        Duration::from_millis(took_ms.0),
        exit_code,
    ) {
        return Ok(());
    }
    let finished = RunFinished {
        key: format!("{stream}/{finished_by}"),
        what: command,
        outcome: outcome(exit_code),
        took_ms,
        panel: Some(stream.to_owned()),
    };
    mozaic_reactor::spawn(async move {
        drop(mozaic_reactor::request(ATTENTION, &finished).await);
    });
    Ok(())
}

fn found(stream: &str, id: U64) -> Result<Block, String> {
    mozaic_reactor::query(stream, &FindBlock { block: id })?
        .ok_or_else(|| format!("that terminal has no command {}", id.0))
}

fn printed_lines(block: &Block) -> Result<Vec<OutputLine>, String> {
    let mut lines = Vec::new();
    for page in &block.pages {
        let bytes = mozaic_reactor::content::read(page)
            .map_err(|_| "Mozaic no longer has that output".to_owned())?;
        lines.extend(page_lines(&bytes).map_err(|error| error.to_string())?);
    }
    Ok(lines)
}

fn printed(stream: &str, command: Option<U64>) -> Result<String, String> {
    let block = match command {
        Some(id) => found(stream, id)?,
        None => mozaic_reactor::query(stream, &LastBlocks { count: ran::MOST })?
            .into_iter()
            .rev()
            .find(|block| block.finished)
            .ok_or_else(|| "nothing has finished in that terminal yet".to_owned())?,
    };
    let lines = printed_lines(&block)?;
    Ok(format!(
        "$ {}\n{}\n\n{}",
        block.command,
        ran::status(&block),
        excerpt(&lines, block.dropped).text
    ))
}

fn styled(run: Styled) -> StyledRun {
    StyledRun {
        text: run.text,
        fg: run.fg,
        bg: run.bg,
        flgs: run.flgs,
        cells: run.cells,
    }
}

impl Restarted for Shells {}

impl Reactor for Shells {
    fn open(&mut self, event: Event<Open>) -> Result<Answer<OpenReply>, String> {
        let Open { columns, rows, cwd } = event.payload;
        forward::<Open, _>(event.id, event.stream, OpenShell { columns, rows, cwd })
    }

    fn start(&mut self, event: Event<StartShell>) -> Result<Answer<StartReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let StartShell { here, cwd, run } = payload;
        let cwd = cwd.or_else(|| starting_folder(here.as_ref()));
        mozaic_reactor::spawn(async move {
            let opening = OpenShell {
                columns: COLUMNS,
                rows: ROWS,
                cwd,
            };
            let mut done = mozaic_reactor::request(&stream, &opening)
                .await
                .unwrap_or_else(|value| WitResult::Err { value });
            if let (WitResult::Ok { .. }, Some(command)) = (&done, run) {
                let typed = Write {
                    text: format!("{command}\r"),
                    paste: false,
                };
                done = mozaic_reactor::request(&stream, &typed)
                    .await
                    .unwrap_or_else(|value| WitResult::Err { value });
            }
            if let Err(reason) = mozaic_reactor::reply::<StartShell>(&id, &done) {
                eprintln!("couldn't answer {id}: {reason}");
            }
        });
        Ok(Answer::Later(WITHIN))
    }

    fn send_input(&mut self, event: Event<SendInput>) -> Result<Answer<SendInputReply>, String> {
        let SendInput { text, paste } = event.payload;
        forward::<SendInput, _>(event.id, event.stream, Write { text, paste })
    }

    fn run(&mut self, event: Event<Run>) -> Result<Answer<RunReply>, String> {
        let text = format!("{}\r", event.payload.command);
        forward::<Run, _>(event.id, event.stream, Write { text, paste: false })
    }

    fn restart(&mut self, event: Event<Restart>) -> Result<Answer<RestartReply>, String> {
        let rebuild = event.payload.rebuild;
        forward::<Restart, _>(event.id, event.stream, RestartShell { rebuild })
    }

    fn stop_process(
        &mut self,
        event: Event<StopProcess>,
    ) -> Result<Answer<StopProcessReply>, String> {
        let pid = event.payload.pid;
        forward::<StopProcess, _>(event.id, event.stream, Stop { pid })
    }

    fn open_page(&mut self, event: Event<OpenPage>) -> Result<Answer<OpenPageReply>, String> {
        let show = Show {
            url: event.payload.url,
            beside: Some(event.stream.clone()),
        };
        forward::<OpenPage, _>(event.id, event.stream, show)
    }

    fn close(&mut self, event: Event<Close>) -> Result<Answer<CloseReply>, String> {
        forward::<Close, _>(event.id, event.stream, End {})
    }

    fn shell_started(&mut self, event: Event<ShellStarted>) -> Result<(), String> {
        let ShellStarted { shell, cwd, start } = event.payload;
        let reason = match start {
            Start::Started => SessionReason::Started,
            Start::Restarted => SessionReason::Restarted,
        };
        let started = SessionStarted { shell, cwd, reason };
        mozaic_reactor::emit(&event.stream, &started, Some(&event.id))
    }

    fn cleared(&mut self, event: Event<Cleared>) -> Result<(), String> {
        let Cleared { shell, cwd } = event.payload;
        let reason = SessionReason::Cleared;
        let started = SessionStarted { shell, cwd, reason };
        mozaic_reactor::emit(&event.stream, &started, Some(&event.id))
    }

    fn shell_ended(&mut self, event: Event<ShellEnded>) -> Result<(), String> {
        self.running.remove(&event.stream);
        let exit_code = event.payload.exit_code;
        mozaic_reactor::emit(&event.stream, &SessionEnded { exit_code }, Some(&event.id))
    }

    fn folder_changed(&mut self, event: Event<FolderChanged>) -> Result<(), String> {
        let cwd = event.payload.cwd;
        mozaic_reactor::emit(&event.stream, &CwdChanged { cwd }, Some(&event.id))
    }

    fn command_started(&mut self, event: Event<CommandStarted>) -> Result<(), String> {
        let CommandStarted {
            command,
            cwd,
            styled_command,
        } = event.payload;
        self.running.insert(event.stream.clone(), command.clone());
        let started = BlockStarted {
            command,
            cwd,
            styled_command: styled_command.map(|runs| runs.into_iter().map(styled).collect()),
        };
        mozaic_reactor::emit(&event.stream, &started, Some(&event.id))
    }

    fn command_finished(&mut self, event: Event<CommandFinished>) -> Result<(), String> {
        let command = self
            .running
            .remove(&event.stream)
            .or_else(|| unfinished_command(&event.stream));
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let CommandFinished {
            exit_code,
            duration_ms,
            lines,
            dropped,
            pages,
        } = payload;
        let finished = BlockFinished {
            block: None,
            exit_code,
            duration_ms,
            lines,
            dropped,
            pages,
        };
        mozaic_reactor::emit(&stream, &finished, Some(&id))?;
        command.map_or(Ok(()), |command| {
            announce(&stream, &id, command, duration_ms, exit_code)
        })
    }

    fn listening_started(&mut self, event: Event<ListeningStarted>) -> Result<(), String> {
        let ListeningStarted { pid, port, process } = event.payload;
        let opened = PortOpened {
            port: Port { pid, port, process },
        };
        mozaic_reactor::emit(&event.stream, &opened, Some(&event.id))
    }

    fn listening_stopped(&mut self, event: Event<ListeningStopped>) -> Result<(), String> {
        let ListeningStopped { pid, port } = event.payload;
        mozaic_reactor::emit(&event.stream, &PortClosed { pid, port }, Some(&event.id))
    }

    fn recent_commands(
        &mut self,
        event: Event<RecentCommands>,
    ) -> Result<Answer<RecentCommandsReply>, String> {
        let blocks = mozaic_reactor::query(&event.stream, &LastBlocks { count: LOOKED_AT })?;
        let value = repeats(blocks.iter().map(|block| block.command.as_str()));
        Ok(Answer::Now(RecentCommandsReply::Ok { value }))
    }

    fn command_output(
        &mut self,
        event: Event<CommandOutput>,
    ) -> Result<Answer<CommandOutputReply>, String> {
        let output = printed(&event.stream, event.payload.command);
        Ok(Answer::Now(output.into()))
    }

    fn output_text(&mut self, event: Event<OutputText>) -> Result<Answer<OutputTextReply>, String> {
        let text = found(&event.stream, event.payload.command)
            .and_then(|block| printed_lines(&block))
            .map(|lines| plain(&lines));
        Ok(Answer::Now(text.into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_distinct_commands_come_newest_first_each_run_again() {
        let entries = repeats(["ls", "git status", "ls", "  ", "npm test"].into_iter());
        let labels: Vec<&str> = entries.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["npm test", "ls", "git status"]);
        let Does::Request(sent) = &entries[0].does else {
            panic!("runs again with a request")
        };
        assert_eq!(
            (sent.request.as_str(), sent.payload.as_str()),
            ("run", r#"{"command":"npm test"}"#)
        );
    }
}
