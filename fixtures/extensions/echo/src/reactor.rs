use std::time::Duration;

use mozaic_reactor::{Command, Process, Restarted};
use mozaic_terminal::{BlockStarted, CwdChanged, SessionReason, SessionStarted};
use mozaic_wit_json::{Answer, Event};

use mozaic_pty::Launch;

use crate::fixture_echo::{
    Delayed, DelayedReply, Echoed, Keep, KeepReply, LaunchHere, LaunchHereReply, Murmur,
    MurmurReply, Murmured, Reactor, Recall, RecallReply, Recovered, Refused, Relay, RelayReply,
    Shout, ShoutReply, Ticked, Variable, VariableReply,
};

const TICK_MS: u32 = 20;
const SLOW_MS: u32 = 500;
const STREAM: &str = crate::fixture_echo::PACKAGE;
const LAUNCHED_HERE: &str = "/echo-launched";

#[derive(Default)]
pub struct Echo {
    held: Vec<Process>,
}

fn command(program: &str, args: Vec<String>) -> Command {
    Command {
        program: program.into(),
        args,
        cwd: "/".into(),
        env: Vec::new(),
        terminal: None,
    }
}

impl Reactor for Echo {
    fn block_started(&mut self, event: Event<BlockStarted>) -> Result<(), String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if payload.command == "trap" {
            panic!("asked to trap");
        }
        if payload.command == "spin" {
            loop {
                std::hint::black_box(&payload);
            }
        }
        if let Some(cwd) = payload.command.strip_prefix("log-cwd ") {
            let changed = CwdChanged { cwd: cwd.into() };
            let text = match mozaic_reactor::emit(&stream, &changed, Some(&id)) {
                Ok(()) => format!("logged {cwd}"),
                Err(reason) => reason,
            };
            return mozaic_reactor::emit(&stream, &Echoed { text }, Some(&id));
        }
        if payload.command == "log-session" {
            let started = SessionStarted {
                shell: "zsh".into(),
                cwd: "/".into(),
                reason: SessionReason::Started,
            };
            if let Err(reason) = mozaic_reactor::emit(&stream, &started, Some(&id)) {
                return mozaic_reactor::emit(&stream, &Refused { reason }, Some(&id));
            }
            return Ok(());
        }
        if payload.command == "listen-for-me" {
            let args = [
                "-c",
                "import socket, time; server = socket.create_server(('127.0.0.1', 0)); time.sleep(3600)",
            ]
            .map(str::to_owned);
            self.held.push(Process::start(&Command {
                terminal: Some(stream),
                ..command("python3", args.to_vec())
            }));
            return Ok(());
        }
        if let Some(seconds) = payload.command.strip_prefix("hold ") {
            self.held
                .push(Process::start(&command("/bin/sleep", vec![seconds.into()])));
            return Ok(());
        }
        let (delay, text) = match payload.command.strip_prefix("slow ") {
            Some(text) => (SLOW_MS, text.to_owned()),
            None => (0, payload.command),
        };
        let run = match text.strip_prefix("printenv ") {
            Some(name) => command("/usr/bin/printenv", vec![name.into()]),
            None => command("/bin/echo", vec![text]),
        };
        mozaic_reactor::spawn(async move {
            if delay > 0 {
                mozaic_reactor::sleep(delay).await;
            }
            let process = Process::start(&run);
            let mut text = Vec::new();
            while let Some(chunk) = process.read().await {
                text.extend(chunk);
            }
            let text = String::from_utf8_lossy(&text).trim_end().to_owned();
            drop(mozaic_reactor::emit(&stream, &Echoed { text }, Some(&id)));
            mozaic_reactor::sleep(TICK_MS).await;
            drop(mozaic_reactor::emit(
                &stream,
                &Ticked { after_ms: TICK_MS },
                Some(&id),
            ));
        });
        Ok(())
    }

    fn shout(&mut self, event: Event<Shout>) -> Result<Answer<ShoutReply>, String> {
        let text = event.payload.text;
        match text.as_str() {
            "trap" => panic!("asked to trap"),
            "fail" => Err("asked to fail".into()),
            "" => Ok(Answer::Now(ShoutReply::Err {
                value: "nothing to shout".into(),
            })),
            _ => Ok(Answer::Now(ShoutReply::Ok {
                value: text.to_uppercase(),
            })),
        }
    }

    fn delayed(&mut self, event: Event<Delayed>) -> Result<Answer<DelayedReply>, String> {
        let Event { id, payload, .. } = event;
        let within = Duration::from_millis(payload.within_ms.into());
        mozaic_reactor::spawn(async move {
            if payload.after_ms > 0 {
                mozaic_reactor::sleep(payload.after_ms).await;
            }
            let replied = if payload.text == "invalid" {
                mozaic_reactor::host::reply(&id, r#"{"_tag":"failed","value":"from echo"}"#)
            } else {
                mozaic_reactor::reply::<Delayed>(
                    &id,
                    &DelayedReply::Ok {
                        value: payload.text,
                    },
                )
            };
            if let Err(reason) = replied {
                drop(mozaic_reactor::emit(STREAM, &Refused { reason }, Some(&id)));
            }
        });
        Ok(Answer::Later(within))
    }

    fn launch_here(&mut self, event: Event<LaunchHere>) -> Result<Answer<LaunchHereReply>, String> {
        let value = event.payload.cwd.ends_with(LAUNCHED_HERE).then(|| Launch {
            program: "/bin/zsh".into(),
            args: vec!["-il".into()],
            env: vec![("MOZAIC_ECHO_LAUNCHED".into(), "yes".into())],
            shell: "echo:zsh".into(),
        });
        Ok(Answer::Now(LaunchHereReply::Ok { value }))
    }

    fn relay(&mut self, event: Event<Relay>) -> Result<Answer<RelayReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        mozaic_reactor::spawn(async move {
            let shout = Shout { text: payload.text };
            let reply = match mozaic_reactor::request(&stream, &shout).await {
                Ok(ShoutReply::Ok { value }) => RelayReply::Ok {
                    value: format!("relayed {value}"),
                },
                Ok(ShoutReply::Err { value }) | Err(value) => RelayReply::Err { value },
            };
            if let Err(reason) = mozaic_reactor::reply::<Relay>(&id, &reply) {
                drop(mozaic_reactor::emit(STREAM, &Refused { reason }, Some(&id)));
            }
        });
        Ok(Answer::Later(Duration::from_secs(5)))
    }

    fn keep(&mut self, event: Event<Keep>) -> Result<Answer<KeepReply>, String> {
        let kept = mozaic_reactor::host::put_content("note", event.payload.text.as_bytes())?;
        Ok(Answer::Now(KeepReply::Ok {
            value: format!("{} {}", kept.hash, kept.bytes),
        }))
    }

    fn recall(&mut self, event: Event<Recall>) -> Result<Answer<RecallReply>, String> {
        let content = mozaic_reactor::host::ContentRef {
            hash: event.payload.hash,
            bytes: 0,
        };
        Ok(Answer::Now(
            match mozaic_reactor::host::read_content(&content) {
                Ok(bytes) => RecallReply::Ok {
                    value: String::from_utf8_lossy(&bytes).into_owned(),
                },
                Err(value) => RecallReply::Err { value },
            },
        ))
    }

    fn murmur(&mut self, event: Event<Murmur>) -> Result<Answer<MurmurReply>, String> {
        let Event {
            stream, payload, ..
        } = event;
        mozaic_reactor::live(&stream, &Murmured { text: payload.text })?;
        let refused = mozaic_reactor::host::live(&stream, "fixture:echo/echoed", "{}");
        Ok(Answer::Now(match refused {
            Ok(()) => MurmurReply::Err {
                value: "a fact was sent as a live update".into(),
            },
            Err(_) => MurmurReply::Ok { value: () },
        }))
    }

    fn variable(&mut self, event: Event<Variable>) -> Result<Answer<VariableReply>, String> {
        Ok(Answer::Now(match std::env::var(&event.payload.name) {
            Ok(value) => VariableReply::Ok { value },
            Err(error) => VariableReply::Err {
                value: error.to_string(),
            },
        }))
    }
}

impl Restarted for Echo {
    fn restarted(&mut self, reason: &str) -> Result<(), String> {
        let reason = reason.to_owned();
        mozaic_reactor::emit(STREAM, &Recovered { reason }, None)
    }
}
