use std::collections::BTreeMap;

use mozaic_ui::{Does, Entry, Item, Mark, Sent, Tone};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::mozaic_language_servers::{
    ChipReply, DocumentClosed, DocumentOpened, Fold, MarksReply, Problem, ProblemsPublished,
    Reported, Server, ServerMissing, ServerStarted, ServerStopped, ServersLost, Severity,
    StoppedWhy, Upcasters,
};

const MOST_DOCUMENTS: usize = 500;

#[derive(Clone, Serialize, Deserialize)]
enum Standing {
    Running,
    Stopped(StoppedWhy),
    Missing { install: Option<String> },
}

#[derive(Clone, Serialize, Deserialize)]
struct Known {
    server: Server,
    standing: Standing,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Servers {
    servers: BTreeMap<String, Known>,
    documents: BTreeMap<String, String>,
    problems: BTreeMap<String, Vec<Problem>>,
}

fn tone_of(severity: Severity) -> Tone {
    match severity {
        Severity::Error => Tone::Bad,
        Severity::Warning => Tone::Warn,
        Severity::Information => Tone::Info,
    }
}

fn mark(problem: &Problem) -> Mark {
    let message = match &problem.code {
        Some(code) => format!("{code}: {}", problem.message),
        None => problem.message.clone(),
    };
    Mark {
        line: problem.line,
        column: Some(problem.column),
        tone: tone_of(problem.severity),
        message,
    }
}

fn entry(label: &str, description: Option<&str>, does: Does) -> Entry {
    Entry {
        label: label.to_owned(),
        description: description.map(str::to_owned),
        current: false,
        fold: None,
        does,
    }
}

fn asks(request: &str, key: &str) -> Does {
    Does::Request(Sent {
        request: request.to_owned(),
        payload: json!({ "server": key }).to_string(),
    })
}

fn program_of(command: &str) -> &str {
    command.rsplit('/').next().unwrap_or(command)
}

fn running_menu(server: &Server) -> Vec<Entry> {
    vec![
        entry("Restart", None, asks("restart", &server.key)),
        entry("Stop", None, asks("stop", &server.key)),
        entry(
            &format!("Stops after {} idle minutes", server.idle_minutes),
            Some(&server.folder),
            Does::Heading,
        ),
    ]
}

fn stopped_menu(server: &Server, why: StoppedWhy) -> Vec<Entry> {
    let said = match why {
        StoppedWhy::Idle => "Stopped when it went unused",
        StoppedWhy::You => "You stopped it",
        StoppedWhy::Exited => "It ended by itself",
    };
    vec![
        entry("Start", None, asks("start", &server.key)),
        entry("Restart", None, asks("restart", &server.key)),
        entry(said, Some(&server.folder), Does::Heading),
    ]
}

fn missing_menu(server: &Server, install: Option<&str>) -> Vec<Entry> {
    let mut menu = vec![entry(
        &format!("{} isn't on your PATH", server.command),
        Some("Syntax colors still work"),
        Does::Heading,
    )];
    if let Some(line) = install {
        menu.push(entry(
            "Copy install line",
            Some(line),
            Does::Copy {
                value: line.to_owned(),
            },
        ));
    }
    menu.push(entry(
        "Check again",
        Some("After installing it"),
        asks("restart", &server.key),
    ));
    menu.push(entry(
        "Change the command in Settings → Language servers",
        None,
        Does::Heading,
    ));
    menu
}

fn chip_of(known: &Known) -> Item {
    let server = &known.server;
    let (detail, tone, menu) = match &known.standing {
        Standing::Running => ("running", Tone::Ok, running_menu(server)),
        Standing::Stopped(why) => ("stopped", Tone::Idle, stopped_menu(server, *why)),
        Standing::Missing { install } => (
            "not found",
            Tone::Idle,
            missing_menu(server, install.as_deref()),
        ),
    };
    Item {
        text: program_of(&server.command).to_owned(),
        detail: Some(detail.to_owned()),
        tone: Some(tone),
        menu,
        more: None,
        placing: None,
    }
}

impl Servers {
    fn settle(&mut self, server: Server, standing: Standing) {
        self.servers
            .insert(server.key.clone(), Known { server, standing });
    }

    fn forget_problems_of(&mut self, key: &str) {
        let held: Vec<&String> = self
            .documents
            .iter()
            .filter(|(_, served)| *served == key)
            .map(|(path, _)| path)
            .collect();
        let paths: Vec<String> = held.into_iter().cloned().collect();
        for path in paths {
            self.problems.remove(&path);
        }
    }
}

impl Fold for Servers {
    fn server_started(&mut self, event: Event<ServerStarted>) -> Result<(), String> {
        self.settle(event.payload.server, Standing::Running);
        Ok(())
    }

    fn server_stopped(&mut self, event: Event<ServerStopped>) -> Result<(), String> {
        let ServerStopped { key, why } = event.payload;
        self.forget_problems_of(&key);
        if let Some(known) = self.servers.get_mut(&key) {
            known.standing = Standing::Stopped(why);
        }
        Ok(())
    }

    fn server_missing(&mut self, event: Event<ServerMissing>) -> Result<(), String> {
        let ServerMissing { server, install } = event.payload;
        self.settle(server, Standing::Missing { install });
        Ok(())
    }

    fn document_opened(&mut self, event: Event<DocumentOpened>) -> Result<(), String> {
        let document = event.payload.document;
        if self.documents.len() >= MOST_DOCUMENTS
            && !self.documents.contains_key(&document.path)
            && let Some(oldest) = self.documents.keys().next().cloned()
        {
            self.documents.remove(&oldest);
            self.problems.remove(&oldest);
        }
        self.documents.insert(document.path, document.server);
        Ok(())
    }

    fn document_closed(&mut self, event: Event<DocumentClosed>) -> Result<(), String> {
        self.documents.remove(&event.payload.path);
        self.problems.remove(&event.payload.path);
        Ok(())
    }

    fn problems_published(&mut self, event: Event<ProblemsPublished>) -> Result<(), String> {
        let Reported { path, problems } = event.payload.reported;
        if problems.is_empty() {
            self.problems.remove(&path);
        } else if self.documents.contains_key(&path) {
            self.problems.insert(path, problems);
        }
        Ok(())
    }

    fn servers_lost(&mut self, _event: Event<ServersLost>) -> Result<(), String> {
        *self = Servers::default();
        Ok(())
    }

    fn marks(&self, path: String) -> MarksReply {
        self.problems
            .get(&path)
            .map(|problems| problems.iter().map(mark).collect())
            .unwrap_or_default()
    }

    fn chip(&self, path: String) -> ChipReply {
        let key = self.documents.get(&path)?;
        self.servers.get(key).map(chip_of)
    }
}

impl Upcasters for Servers {}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn server(key: &str, command: &str) -> Value {
        json!({"key": key, "language": "rust", "command": command, "folder": "/work", "idleMinutes": 10})
    }

    fn problem(severity: &str, line: u32, code: Value, message: &str) -> Value {
        json!({"severity": severity, "line": line, "column": 5, "message": message, "code": code})
    }

    fn opened(folded: &mut mozaic_fold::testing::Folded<Servers>, path: &str, key: &str) {
        folded.fold(
            "document-opened",
            json!({"document": {"path": path, "server": key}}),
        );
    }

    fn published(
        folded: &mut mozaic_fold::testing::Folded<Servers>,
        path: &str,
        problems: Vec<Value>,
    ) {
        folded.fold(
            "problems-published",
            json!({"reported": {"path": path, "problems": problems}}),
        );
    }

    fn running() -> mozaic_fold::testing::Folded<Servers> {
        let mut folded = mozaic_fold::folded!(Servers, crate::mozaic_language_servers);
        folded.fold(
            "server-started",
            json!({"server": server("k", "/bin/rust-analyzer")}),
        );
        opened(&mut folded, "/work/a.rs", "k");
        folded
    }

    #[test]
    fn problems_become_marks_in_their_tones_with_the_code_in_front() {
        let mut folded = running();
        published(
            &mut folded,
            "/work/a.rs",
            vec![
                problem("error", 3, json!("E0308"), "mismatched types"),
                problem("warning", 4, Value::Null, "unused variable"),
                problem("information", 9, Value::Null, "see also"),
            ],
        );
        let marks = folded.ask("marks", json!({"path": "/work/a.rs"}));
        assert_eq!(marks[0]["tone"], "bad");
        assert_eq!(marks[0]["line"], 3);
        assert_eq!(marks[0]["column"], 5);
        assert_eq!(marks[0]["message"], "E0308: mismatched types");
        assert_eq!(marks[1]["tone"], "warn");
        assert_eq!(marks[1]["message"], "unused variable");
        assert_eq!(marks[2]["tone"], "info");
        assert_eq!(
            folded.ask("marks", json!({"path": "/work/b.rs"})),
            json!([])
        );
    }

    #[test]
    fn what_a_server_says_again_replaces_what_it_said_and_an_empty_list_clears_it() {
        let mut folded = running();
        published(
            &mut folded,
            "/work/a.rs",
            vec![problem("error", 1, Value::Null, "one")],
        );
        published(
            &mut folded,
            "/work/a.rs",
            vec![problem("error", 2, Value::Null, "two")],
        );
        let marks = folded.ask("marks", json!({"path": "/work/a.rs"}));
        assert_eq!(
            (marks.as_array().unwrap().len(), marks[0]["line"].clone()),
            (1, json!(2))
        );
        published(&mut folded, "/work/a.rs", vec![]);
        assert_eq!(
            folded.ask("marks", json!({"path": "/work/a.rs"})),
            json!([])
        );
    }

    #[test]
    fn problems_for_a_file_no_panel_holds_are_not_kept() {
        let mut folded = running();
        published(
            &mut folded,
            "/work/other.rs",
            vec![problem("error", 1, Value::Null, "x")],
        );
        assert_eq!(
            folded.ask("marks", json!({"path": "/work/other.rs"})),
            json!([])
        );
        published(
            &mut folded,
            "/work/a.rs",
            vec![problem("error", 1, Value::Null, "x")],
        );
        folded.fold("document-closed", json!({"path": "/work/a.rs"}));
        assert_eq!(
            folded.ask("marks", json!({"path": "/work/a.rs"})),
            json!([])
        );
        assert_eq!(
            folded.ask("chip", json!({"path": "/work/a.rs"})),
            Value::Null
        );
    }

    #[test]
    fn a_stopped_server_takes_its_files_problems_with_it_and_says_why_in_the_chip() {
        let mut folded = running();
        published(
            &mut folded,
            "/work/a.rs",
            vec![problem("error", 1, Value::Null, "x")],
        );
        folded.fold("server-stopped", json!({"key": "k", "why": "idle"}));
        assert_eq!(
            folded.ask("marks", json!({"path": "/work/a.rs"})),
            json!([])
        );
        let chip = folded.ask("chip", json!({"path": "/work/a.rs"}));
        assert_eq!(chip["detail"], "stopped");
        assert_eq!(chip["menu"][0]["label"], "Start");
        assert_eq!(chip["menu"][0]["does"]["request"], "start");
        assert_eq!(chip["menu"][2]["label"], "Stopped when it went unused");
    }

    #[test]
    fn the_chip_of_a_running_server_names_its_command_and_offers_restart_and_stop() {
        let folded = running();
        let chip = folded.ask("chip", json!({"path": "/work/a.rs"}));
        assert_eq!(chip["text"], "rust-analyzer");
        assert_eq!(chip["detail"], "running");
        assert_eq!(chip["tone"], "ok");
        assert_eq!(chip["menu"][0]["does"]["request"], "restart");
        assert_eq!(chip["menu"][0]["does"]["payload"], r#"{"server":"k"}"#);
        assert_eq!(chip["menu"][1]["does"]["request"], "stop");
        assert_eq!(chip["menu"][2]["label"], "Stops after 10 idle minutes");
    }

    #[test]
    fn a_missing_command_is_said_quietly_with_the_setting_and_the_install_line() {
        let mut folded = mozaic_fold::folded!(Servers, crate::mozaic_language_servers);
        folded.fold(
            "server-missing",
            json!({"server": server("m", "rust-analyzer"), "install": "rustup component add rust-analyzer"}),
        );
        opened(&mut folded, "/work/a.rs", "m");
        let chip = folded.ask("chip", json!({"path": "/work/a.rs"}));
        assert_eq!(chip["tone"], "idle");
        assert_eq!(chip["detail"], "not found");
        assert_eq!(chip["menu"][0]["label"], "rust-analyzer isn't on your PATH");
        assert_eq!(
            chip["menu"][1]["does"]["value"],
            "rustup component add rust-analyzer"
        );
        assert_eq!(chip["menu"][2]["label"], "Check again");
        assert_eq!(
            chip["menu"][3]["label"],
            "Change the command in Settings → Language servers"
        );
    }

    #[test]
    fn a_missing_command_with_no_known_install_line_offers_no_copy() {
        let mut folded = mozaic_fold::folded!(Servers, crate::mozaic_language_servers);
        folded.fold(
            "server-missing",
            json!({"server": server("m", "pylsp"), "install": null}),
        );
        opened(&mut folded, "/work/a.rs", "m");
        let chip = folded.ask("chip", json!({"path": "/work/a.rs"}));
        let labels: Vec<&str> = chip["menu"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["label"].as_str().unwrap())
            .collect();
        assert!(!labels.contains(&"Copy install line"));
    }

    #[test]
    fn a_restart_of_the_extension_forgets_every_server_and_file() {
        let mut folded = running();
        published(
            &mut folded,
            "/work/a.rs",
            vec![problem("error", 1, Value::Null, "x")],
        );
        folded.fold("servers-lost", json!({"reason": "reloaded"}));
        assert_eq!(
            folded.ask("chip", json!({"path": "/work/a.rs"})),
            Value::Null
        );
        assert_eq!(
            folded.ask("marks", json!({"path": "/work/a.rs"})),
            json!([])
        );
    }

    #[test]
    fn the_files_kept_are_bounded_dropping_the_first_by_name() {
        let mut folded = running();
        for at in 0..MOST_DOCUMENTS + 5 {
            opened(&mut folded, &format!("/work/f{at:04}.rs"), "k");
        }
        assert_eq!(
            folded.ask("chip", json!({"path": "/work/a.rs"})),
            Value::Null
        );
        assert_ne!(
            folded.ask(
                "chip",
                json!({"path": format!("/work/f{:04}.rs", MOST_DOCUMENTS + 4)})
            ),
            Value::Null
        );
    }
}
