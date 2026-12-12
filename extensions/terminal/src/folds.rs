use std::path::Path;

use mozaic_terminal::{
    Block, BlockFinished, BlockStarted, BusyReply, CommandStateReply, CommandsReply,
    CurrentSessionReply, CwdChanged, CwdReply, FindBlockReply, FolderReply, ItemsReply,
    LastBlocksReply, PanelReply, Port, PortChipsReply, PortClosed, PortOpened, PortsReply,
    RecentCommand, Session, SessionEnded, SessionReason, SessionStarted, SessionsReply, StyledRun,
    v0_1_0, v0_2_0, v0_3_0, v0_4_0, v0_5_0,
};
use mozaic_ui::{
    Block as Shown, Does, Entry, Item, Placing, Quiet, Sent, StreamItem, TerminalTuning,
    TerminalView,
};
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::{ran, stream};

const RECENT: u32 = 10;

#[derive(Default, Serialize, Deserialize)]
pub struct Terminal {
    sessions: Vec<Session>,
    blocks: Vec<Block>,
    ports: Vec<Port>,
}

impl Terminal {
    fn current(&self) -> U64 {
        self.sessions
            .last()
            .map_or(U64(0), |session| session.session)
    }

    fn cleared(&self) -> u64 {
        self.sessions
            .iter()
            .rev()
            .find(|session| session.reason == SessionReason::Cleared)
            .map_or(0, |session| session.session.0)
    }

    fn close_running(&mut self, stopped: bool) {
        for block in self.blocks.iter_mut().filter(|block| !block.finished) {
            block.finished = true;
            block.stopped = stopped;
        }
    }
}

const PORT_CHIP_SECONDS: u32 = 10;

fn port_chip(port: &Port) -> Item {
    let entry = |label: String, does: Does| Entry {
        label,
        description: None,
        current: false,
        does,
        fold: None,
    };
    let address = format!("http://localhost:{}", port.port);
    let stop = Sent {
        request: "stop-process".to_owned(),
        payload: serde_json::json!({ "pid": port.pid }).to_string(),
    };
    let open = Sent {
        request: "open-page".to_owned(),
        payload: serde_json::json!({ "url": address }).to_string(),
    };
    Item {
        text: format!("● {}", port.process),
        detail: Some(format!(":{}", port.port)),
        tone: None,
        placing: Some(Placing {
            quiet: Some(Quiet::AfterSeconds {
                value: PORT_CHIP_SECONDS,
            }),
            section: Some("Servers".to_owned()),
            inline: false,
            hover: Some(address.clone()),
        }),
        menu: vec![
            entry(
                format!("Open localhost:{} in Mozaic", port.port),
                Does::Request(open),
            ),
            entry(
                format!("Open localhost:{} in your browser", port.port),
                Does::Link { value: address },
            ),
            entry(format!("Stop {}", port.process), Does::Request(stop)),
        ],
        more: None,
    }
}

fn latest<T: Clone>(items: impl DoubleEndedIterator<Item = T>, count: u32) -> Vec<T> {
    let mut latest: Vec<T> = items.rev().take(count as usize).collect();
    latest.reverse();
    latest
}

impl mozaic_terminal::Fold for Terminal {
    fn session_started(&mut self, event: Event<SessionStarted>) -> Result<(), String> {
        self.close_running(true);
        self.ports.clear();
        self.sessions.push(Session {
            session: U64(event.seq),
            shell: event.payload.shell,
            cwd: event.payload.cwd,
            busy: false,
            ended: false,
            reason: event.payload.reason,
            started_at: U64(event.ts),
        });
        Ok(())
    }

    fn cwd_changed(&mut self, event: Event<CwdChanged>) -> Result<(), String> {
        if let Some(session) = self.sessions.last_mut() {
            session.cwd = event.payload.cwd;
        }
        Ok(())
    }

    fn block_started(&mut self, event: Event<BlockStarted>) -> Result<(), String> {
        self.close_running(false);
        let session = self.current();
        self.blocks.push(Block {
            block: U64(event.seq),
            session,
            command: event.payload.command,
            cwd: event.payload.cwd,
            finished: false,
            stopped: false,
            exit_code: None,
            duration_ms: U64(0),
            lines: 0,
            dropped: 0,
            pages: Vec::new(),
            styled_command: event.payload.styled_command,
            started_at: U64(event.ts),
        });
        Ok(())
    }

    fn block_finished(&mut self, event: Event<BlockFinished>) -> Result<(), String> {
        let finished = event.payload;
        let finishes = |block: &&mut Block| match finished.block {
            Some(id) => block.block == id,
            None => !block.finished,
        };
        if let Some(block) = self.blocks.iter_mut().rev().find(finishes) {
            block.finished = true;
            block.exit_code = finished.exit_code;
            block.duration_ms = finished.duration_ms;
            block.lines = finished.lines;
            block.dropped = finished.dropped;
            block.pages = finished.pages;
        }
        Ok(())
    }

    fn session_ended(&mut self, _event: Event<SessionEnded>) -> Result<(), String> {
        self.close_running(true);
        self.ports.clear();
        if let Some(session) = self.sessions.last_mut() {
            session.ended = true;
        }
        Ok(())
    }

    fn port_opened(&mut self, event: Event<PortOpened>) -> Result<(), String> {
        let opened = event.payload.port;
        self.ports
            .retain(|port| (port.pid, port.port) != (opened.pid, opened.port));
        self.ports.push(opened);
        Ok(())
    }

    fn port_closed(&mut self, event: Event<PortClosed>) -> Result<(), String> {
        let closed = event.payload;
        self.ports
            .retain(|port| (port.pid, port.port) != (closed.pid, closed.port));
        Ok(())
    }

    fn commands(&self, count: Option<u32>) -> CommandsReply {
        let count = count.unwrap_or(RECENT).clamp(1, ran::MOST);
        self.last_blocks(count)
            .iter()
            .map(|block| RecentCommand {
                command: block.block,
                ran: block.command.clone(),
                folder: block.cwd.clone(),
                status: ran::status(block),
            })
            .collect()
    }

    fn ports(&self) -> PortsReply {
        self.ports.clone()
    }

    fn port_chips(&self) -> PortChipsReply {
        self.ports.iter().map(port_chip).collect()
    }

    fn folder(&self) -> FolderReply {
        let cwd = self.sessions.last()?.cwd.clone();
        let name = Path::new(&cwd)
            .file_name()
            .map_or_else(|| cwd.clone(), |name| name.to_string_lossy().into_owned());
        Some(Item {
            text: name,
            detail: None,
            tone: None,
            menu: vec![Entry {
                label: "Copy path".to_owned(),
                description: None,
                current: false,
                does: Does::Copy { value: cwd.clone() },
                fold: None,
            }],
            more: None,
            placing: Some(Placing {
                quiet: None,
                section: None,
                inline: false,
                hover: Some(cwd),
            }),
        })
    }

    fn panel(&self) -> PanelReply {
        let named = |name: &str| Some(name.to_owned());
        let place = |id: &str| Some(format!("{}/{id}", mozaic_terminal::PACKAGE));
        vec![Shown::Terminal(TerminalView {
            open: "open".to_owned(),
            head: place("prompt.head"),
            lead: place("prompt.where"),
            trail: place("prompt.status"),
            tuning: TerminalTuning {
                density: named("density"),
                keep_open: named("keep-open"),
                chapters: named("chapters"),
                spacing: named("spacing"),
                cursor: named("cursor"),
                option_as_meta: named("option-as-meta"),
                font: named("font"),
                font_size: named("font-size"),
            },
        })]
    }

    fn cwd(&self) -> CwdReply {
        self.sessions.last().map(|session| session.cwd.clone())
    }

    fn busy(&self) -> BusyReply {
        let current = self.current();
        self.blocks
            .iter()
            .any(|block| block.session == current && !block.finished)
    }

    fn command_state(&self) -> CommandStateReply {
        let current = self.current();
        self.blocks
            .iter()
            .rev()
            .find(|block| block.session == current)
            .and_then(ran::progress)
    }

    fn current_session(&self) -> CurrentSessionReply {
        let current = self.current();
        let busy = self
            .blocks
            .iter()
            .any(|block| block.session == current && !block.finished);
        self.sessions
            .last()
            .cloned()
            .map(|session| Session { busy, ..session })
    }

    fn last_blocks(&self, count: u32) -> LastBlocksReply {
        let cleared = self.cleared();
        latest(
            self.blocks
                .iter()
                .filter(|block| block.session.0 >= cleared)
                .cloned(),
            count,
        )
    }

    fn sessions(&self, count: u32) -> SessionsReply {
        let cleared = self.cleared();
        latest(
            self.sessions
                .iter()
                .filter(|session| session.session.0 >= cleared)
                .cloned(),
            count,
        )
    }

    fn items(&self, count: u32) -> ItemsReply {
        let cleared = self.cleared();
        let finished: Vec<&Block> = self
            .blocks
            .iter()
            .filter(|block| block.finished && block.session.0 >= cleared)
            .collect();
        let shown: Vec<Block> = latest(finished.iter().map(|block| (*block).clone()), count);
        let sessions: Vec<Session> = self
            .sessions
            .iter()
            .filter(|session| session.session.0 >= cleared)
            .cloned()
            .collect();
        let mut items = stream::items(&shown, &sessions, finished.len() > shown.len());
        let running = self
            .blocks
            .iter()
            .rev()
            .find(|block| !block.finished && block.session.0 >= cleared);
        items.extend(running.map(|block| StreamItem::Entry(stream::running(block))));
        items
    }

    fn find_block(&self, block: U64) -> FindBlockReply {
        self.blocks
            .iter()
            .rev()
            .find(|found| found.block == block)
            .cloned()
    }
}

impl mozaic_terminal::Upcasters for Terminal {
    fn block_finished_0_4_0(old: v0_4_0::BlockFinished) -> BlockFinished {
        BlockFinished {
            block: Some(old.block),
            exit_code: old.exit_code,
            duration_ms: old.duration_ms,
            lines: old.lines,
            dropped: old.dropped,
            pages: old.pages,
        }
    }

    fn block_started_0_1_0(old: v0_1_0::BlockStarted) -> v0_2_0::BlockStarted {
        v0_2_0::BlockStarted {
            command: old.command,
            cwd: old.cwd,
            styled_command: None,
        }
    }

    fn block_started_0_3_0(old: v0_3_0::BlockStarted) -> BlockStarted {
        BlockStarted {
            command: old.command,
            cwd: old.cwd,
            styled_command: old.styled_command.map(|runs| {
                runs.into_iter()
                    .map(|run| StyledRun {
                        text: run.text,
                        fg: run.fg,
                        bg: run.bg,
                        flgs: run.flags,
                        cells: run.cells,
                    })
                    .collect()
            }),
        }
    }

    fn session_started_0_2_0(old: v0_2_0::SessionStarted) -> SessionStarted {
        SessionStarted {
            shell: old.shell,
            cwd: old.cwd,
            reason: SessionReason::Restarted,
        }
    }

    fn port_opened_0_5_0(old: v0_5_0::PortOpened) -> PortOpened {
        PortOpened {
            port: Port {
                pid: old.pid,
                port: old.port,
                process: old.process,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    fn folded() -> Folded<Terminal> {
        mozaic_fold::folded!(Terminal, mozaic_terminal).on("terminal:1")
    }

    trait Shell {
        fn session(&mut self) -> u64;
        fn session_for(&mut self, reason: &str) -> u64;
        fn started(&mut self, command: &str) -> u64;
        fn finished(&mut self, block: u64, exit_code: i32);
        fn commands(&self) -> Vec<String>;
    }

    impl Shell for Folded<Terminal> {
        fn session(&mut self) -> u64 {
            self.session_for("started")
        }

        fn session_for(&mut self, reason: &str) -> u64 {
            self.fold(
                "session-started",
                json!({"shell": "zsh", "cwd": "/", "reason": reason}),
            )
        }

        fn started(&mut self, command: &str) -> u64 {
            self.fold(
                "block-started",
                json!({"command": command, "cwd": "/", "styledCommand": null}),
            )
        }

        fn finished(&mut self, block: u64, exit_code: i32) {
            self.fold(
                "block-finished",
                json!({
                    "block": block.to_string(),
                    "exitCode": exit_code,
                    "durationMs": "12",
                    "lines": 1,
                    "dropped": 0,
                    "pages": [{"hash": "abc", "bytes": "40"}],
                }),
            );
        }

        fn commands(&self) -> Vec<String> {
            self.ask("last-blocks", json!({"count": 100}))
                .as_array()
                .unwrap()
                .iter()
                .map(|block| block["command"].as_str().unwrap().to_owned())
                .collect()
        }
    }

    #[test]
    fn a_finish_without_its_block_finishes_the_running_one_and_an_older_one_names_its_block() {
        let mut terminal = folded();
        terminal.session();
        terminal.started("make");
        terminal.fold(
            "block-finished",
            json!({"block": null, "exitCode": 2, "durationMs": "5", "lines": 0, "dropped": 0, "pages": []}),
        );
        let block = &terminal.ask("last-blocks", json!({"count": 1}))[0];
        assert_eq!(
            (&block["finished"], &block["exitCode"]),
            (&json!(true), &json!(2))
        );
        let older =
            r#"{"block":"7","exitCode":0,"durationMs":"1","lines":0,"dropped":0,"pages":[]}"#;
        let upcast = mozaic_terminal::upcast::<Terminal>(
            "mozaic:terminal/block-finished",
            "0.4.0",
            older.to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&upcast).unwrap()["block"],
            "7"
        );
    }

    #[test]
    fn a_port_stays_listed_until_it_closes_or_its_shell_restarts() {
        let mut terminal = folded();
        terminal.session();
        terminal.fold(
            "port-opened",
            json!({"port": {"pid": 41, "port": 4201, "process": "node"}}),
        );
        terminal.fold(
            "port-opened",
            json!({"port": {"pid": 42, "port": 5432, "process": "postgres"}}),
        );
        terminal.fold("port-closed", json!({"pid": 42, "port": 5432}));
        assert_eq!(
            terminal.ask("ports", json!({})),
            json!([{"pid": 41, "port": 4201, "process": "node"}])
        );
        terminal.session_for("restarted");
        assert_eq!(terminal.ask("ports", json!({})), json!([]));
    }

    #[test]
    fn each_port_is_a_chip_that_opens_it_or_stops_its_process() {
        let mut terminal = folded();
        terminal.session();
        terminal.fold(
            "port-opened",
            json!({"port": {"pid": 41, "port": 4201, "process": "node"}}),
        );
        let chips = terminal.ask("port-chips", json!({}));
        assert_eq!(chips[0]["text"], "● node");
        assert_eq!(chips[0]["detail"], ":4201");
        assert_eq!(
            chips[0]["menu"][0]["does"],
            json!({"_tag": "request", "request": "open-page", "payload": r#"{"url":"http://localhost:4201"}"#})
        );
        assert_eq!(
            chips[0]["menu"][1]["does"],
            json!({"_tag": "link", "value": "http://localhost:4201"})
        );
        assert_eq!(chips[0]["menu"][2]["label"], "Stop node");
        assert_eq!(
            chips[0]["menu"][2]["does"],
            json!({"_tag": "request", "request": "stop-process", "payload": r#"{"pid":41}"#})
        );
    }

    #[test]
    fn a_command_still_running_when_its_shell_restarts_is_marked_stopped() {
        let mut terminal = folded();
        terminal.session();
        terminal.started("npm run dev");
        terminal.started("ls");
        terminal.session_for("restarted");
        let blocks = terminal.ask("last-blocks", json!({"count": 10}));
        let stopped: Vec<(&Value, &Value)> = blocks
            .as_array()
            .unwrap()
            .iter()
            .map(|block| (&block["finished"], &block["stopped"]))
            .collect();
        assert_eq!(
            stopped,
            [(&json!(true), &json!(false)), (&json!(true), &json!(true))]
        );
    }

    #[test]
    fn a_running_command_shows_last_with_stop_and_one_you_stopped_reads_interrupted() {
        let mut terminal = folded();
        terminal.session();
        let server = terminal.started("python3 -m http.server");
        terminal.finished(server, 143);
        terminal.started("cargo build");
        let items = terminal.ask("items", json!({"count": 10}));
        let entries: Vec<(&Value, &Value, &Value)> = items
            .as_array()
            .unwrap()
            .iter()
            .map(|item| (&item["title"], &item["chip"], &item["durationMs"]))
            .collect();
        assert_eq!(
            entries,
            [
                (
                    &json!("python3 -m http.server"),
                    &json!("interrupted"),
                    &json!("12")
                ),
                (&json!("cargo build"), &json!("running"), &Value::Null),
            ]
        );
        assert_eq!(items[1]["stop"]["request"], "send-input");
        assert_eq!(
            items[1]["stop"]["payload"],
            r#"{"paste":false,"text":"\u0003"}"#
        );
    }

    #[test]
    fn a_running_block_makes_the_session_busy_until_it_finishes() {
        let mut terminal = folded();
        terminal.session();
        let block = terminal.started("cargo test");
        assert_eq!(terminal.ask("current-session", json!({}))["busy"], true);
        terminal.finished(block, 0);
        let session = terminal.ask("current-session", json!({}));
        assert_eq!(session["busy"], false);
        let found = terminal.ask("find-block", json!({"block": block.to_string()}));
        assert_eq!(found["exitCode"], 0);
        assert_eq!(found["pages"][0]["hash"], "abc");
    }

    #[test]
    fn a_new_block_closes_one_whose_finish_never_came() {
        let mut terminal = folded();
        terminal.session();
        let lost = terminal.started("killed mid-command");
        terminal.started("ls");
        let found = terminal.ask("find-block", json!({"block": lost.to_string()}));
        assert_eq!(found["finished"], true);
        assert_eq!(found["exitCode"], Value::Null);
    }

    #[test]
    fn a_restarted_shell_keeps_showing_the_blocks_before_it() {
        let mut terminal = folded();
        let first = terminal.session();
        let old = terminal.started("before restart");
        terminal.finished(old, 0);
        let second = terminal.session_for("restarted");
        terminal.started("after restart");
        assert_eq!(terminal.commands(), ["before restart", "after restart"]);
        let sessions = terminal.ask("sessions", json!({"count": 10}));
        assert_eq!(sessions[0]["session"], first.to_string());
        assert_eq!(sessions[1]["session"], second.to_string());
        assert_eq!(sessions[1]["reason"], "restarted");
        assert_eq!(
            sessions[1]["startedAt"],
            (1_700_000_000_000_u64 + second).to_string()
        );
    }

    #[test]
    fn a_clear_starts_fresh_and_keeps_the_old_blocks_findable() {
        let mut terminal = folded();
        terminal.session();
        let old = terminal.started("before clear");
        terminal.finished(old, 0);
        let cleared = terminal.session_for("cleared");
        terminal.started("after clear");
        assert_eq!(terminal.commands(), ["after clear"]);
        let sessions = terminal.ask("sessions", json!({"count": 10}));
        assert_eq!(sessions.as_array().unwrap().len(), 1);
        assert_eq!(sessions[0]["session"], cleared.to_string());
        let found = terminal.ask("find-block", json!({"block": old.to_string()}));
        assert_eq!(found["command"], "before clear");
    }

    #[test]
    fn a_session_from_before_reasons_were_kept_was_a_restart() {
        let upcast = mozaic_terminal::upcast::<Terminal>(
            "mozaic:terminal/session-started",
            "0.2.0",
            json!({"shell": "zsh", "cwd": "/"}).to_string(),
        )
        .unwrap();
        let upcast: Value = serde_json::from_str(&upcast).unwrap();
        assert_eq!(upcast["reason"], "restarted");
    }

    #[test]
    fn the_last_blocks_come_oldest_first() {
        let mut terminal = folded();
        terminal.session();
        for command in ["one", "two", "three"] {
            terminal.started(command);
        }
        let last_two = terminal.ask("last-blocks", json!({"count": 2}));
        assert_eq!(last_two[0]["command"], "two");
        assert_eq!(last_two[1]["command"], "three");
    }

    #[test]
    fn recent_commands_say_how_each_ended_ten_unless_asked_and_never_more_than_fifty() {
        let mut terminal = folded();
        terminal.session();
        let failed = terminal.started("npm test");
        terminal.finished(failed, 1);
        terminal.started("npm run dev");
        let listed = terminal.ask("commands", json!({"count": null}));
        assert_eq!(listed[0]["command"], failed.to_string());
        assert_eq!(listed[0]["ran"], "npm test");
        assert!(
            listed[0]["status"]
                .as_str()
                .unwrap()
                .starts_with("exit 1 after "),
            "{listed}"
        );
        assert_eq!(listed[1]["status"], "still running");
        for command in 0..60 {
            terminal.started(&format!("echo {command}"));
        }
        let count = |asked: Value| {
            terminal
                .ask("commands", json!({"count": asked}))
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(count(Value::Null), 10);
        assert_eq!(count(json!(3)), 3);
        assert_eq!(count(json!(500)), 50);
    }

    #[test]
    fn the_session_follows_the_cwd_and_ends_with_the_shell() {
        let mut terminal = folded();
        terminal.session();
        terminal.fold("cwd-changed", json!({"cwd": "/tmp"}));
        terminal.started("sleep 9");
        terminal.fold("session-ended", json!({"exitCode": 0}));
        let session = terminal.ask("current-session", json!({}));
        assert_eq!(session["cwd"], "/tmp");
        assert_eq!(session["ended"], true);
        assert_eq!(session["busy"], false);
    }

    #[test]
    fn a_block_keeps_the_colors_its_command_was_drawn_in() {
        let mut terminal = folded();
        terminal.session();
        let styled = json!([{"text": "ls", "fg": 2, "bg": 257, "flgs": 0, "cells": 2}]);
        terminal.fold(
            "block-started",
            json!({"command": "ls", "cwd": "/", "styledCommand": styled}),
        );
        let blocks = terminal.ask("last-blocks", json!({"count": 1}));
        assert_eq!(blocks[0]["styledCommand"], styled);
    }

    #[test]
    fn a_block_whose_colors_were_logged_by_0_3_0_keeps_them() {
        let upcast = mozaic_terminal::upcast::<Terminal>(
            "mozaic:terminal/block-started",
            "0.3.0",
            json!({"command": "ls", "cwd": "/", "styledCommand": [
                {"text": "ls", "fg": 2, "bg": 257, "flags": 1, "cells": 2}
            ]})
            .to_string(),
        )
        .unwrap();
        let upcast: Value = serde_json::from_str(&upcast).unwrap();
        assert_eq!(
            upcast["styledCommand"],
            json!([{"text": "ls", "fg": 2, "bg": 257, "flgs": 1, "cells": 2}])
        );
    }

    #[test]
    fn a_block_from_before_colors_were_kept_has_none() {
        let upcast = mozaic_terminal::upcast::<Terminal>(
            "mozaic:terminal/block-started",
            "0.1.0",
            json!({"command": "ls", "cwd": "/"}).to_string(),
        )
        .unwrap();
        let upcast: Value = serde_json::from_str(&upcast).unwrap();
        assert_eq!(
            upcast,
            json!({"command": "ls", "cwd": "/", "styledCommand": null})
        );
    }

    #[test]
    fn a_terminal_panel_is_its_grid_named_for_its_folder_and_busy_while_a_command_runs() {
        let mut terminal = folded();
        let panel = terminal.ask("panel", json!({}));
        assert_eq!(panel[0]["_tag"], "terminal");
        assert_eq!(panel[0]["open"], "open");
        assert_eq!(panel[0]["head"], "mozaic:terminal/prompt.head");
        assert_eq!(panel[0]["lead"], "mozaic:terminal/prompt.where");
        assert_eq!(panel[0]["tuning"]["keepOpen"], "keep-open");
        assert_eq!(terminal.ask("cwd", json!({})), Value::Null);
        terminal.session_for("started");
        assert_eq!(terminal.ask("cwd", json!({})), "/");
        let folder = terminal.ask("folder", json!({}));
        assert_eq!(folder["text"], "/");
        assert_eq!(folder["placing"]["hover"], "/");
        assert_eq!(terminal.ask("busy", json!({})), false);
        terminal.started("make");
        assert_eq!(terminal.ask("busy", json!({})), true);
    }

    #[test]
    fn a_terminal_stands_as_running_then_failed_until_the_next_command() {
        let mut terminal = folded();
        assert_eq!(terminal.ask("command-state", json!({})), Value::Null);
        terminal.session_for("started");
        assert_eq!(terminal.ask("command-state", json!({})), Value::Null);
        let tests = terminal.started("bun test");
        let running = terminal.ask("command-state", json!({}));
        assert_eq!(running["state"], "working");
        assert_eq!(running["doing"], "bun test");
        terminal.finished(tests, 1);
        let failed = terminal.ask("command-state", json!({}));
        assert_eq!(failed["state"], "failed");
        assert_eq!(failed["reason"], "exit 1");
        let fine = terminal.started("ls");
        terminal.finished(fine, 0);
        assert_eq!(terminal.ask("command-state", json!({})), Value::Null);
    }

    #[test]
    fn a_port_chip_stays_ten_seconds_then_lives_in_the_menu_under_servers() {
        let chip = port_chip(&Port {
            pid: 7,
            port: 5173,
            process: "vite".to_owned(),
        });
        let placing = chip.placing.unwrap();
        assert_eq!(placing.quiet, Some(Quiet::AfterSeconds { value: 10 }));
        assert_eq!(placing.section.as_deref(), Some("Servers"));
        assert!(!placing.inline);
    }
}
