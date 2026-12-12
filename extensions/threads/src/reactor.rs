use std::collections::HashMap;
use std::time::Duration;

use mozaic_agent::{
    AskInThread, LinkTerminal as AgentLinkTerminal, ThreadAnswered, ThreadQuestion,
    ThreadTarget as AgentThreadTarget,
};
use mozaic_attention::{Clear, Raise, Severity};
use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event, WitResult};

use crate::mozaic_threads::{
    AgentsOffered, ClaudeTarget, ClaudeTargetReply, Comment, LinkTerminal, LinkTerminalReply,
    Reactor, ReopenThread, ReopenThreadReply, ReplyThread, ReplyThreadReply, ResolveThread,
    ResolveThreadReply, SeeThread, SeeThreadReply, Settings, StartThread, StartThreadReply, Thread,
    ThreadAsked, ThreadReopened, ThreadReplied, ThreadResolved, ThreadSeen, ThreadStarted,
    Threads as AllThreads,
};
use crate::subjects::{STREAM, place_of, quote_of, stream_of, subject_of};

const NOTHING_TO_QUOTE: &str = "Select some words, or right-click a line, to start a thread on";
const EMPTY: &str = "A comment needs some words";
const STARTED: &str = "Thread started";
const AGENT_WITHIN: Duration = Duration::from_secs(10);
const ATTENTION: &str = mozaic_attention::PACKAGE;

struct Asking {
    panel: String,
    place: String,
}

#[derive(Default)]
pub struct Threads {
    asking: HashMap<String, Asking>,
}

fn settings() -> Settings {
    mozaic_reactor::settings_or(Settings::defaults)
}

fn said(text: &str) -> Result<&str, String> {
    match text.trim() {
        "" => Err(EMPTY.to_owned()),
        said => Ok(said),
    }
}

fn signal_key(thread: &str) -> String {
    format!("thread-{thread}")
}

fn thread_on(stream: &str, id: &str) -> Option<Thread> {
    mozaic_reactor::query(stream, &AllThreads {})
        .ok()?
        .into_iter()
        .find(|thread| thread.id == id)
}

async fn put(question: ThreadQuestion, near: Option<String>, to: Option<String>) {
    let place = question.place.clone();
    let (thread, strm) = (question.thread.clone(), question.strm.clone());
    let on = near.clone().or_else(|| to.clone()).unwrap_or_default();
    let asked = mozaic_reactor::request(&on, &AskInThread { question, near, to }).await;
    let agent = match asked {
        Ok(WitResult::Ok { value }) => value,
        Ok(WitResult::Err { value }) | Err(value) => {
            eprintln!("couldn't put thread {thread} to an agent: {value}");
            return;
        }
    };
    let asked = ThreadAsked {
        thread,
        terminal: agent.terminal,
        name: agent.name,
        place,
    };
    if let Err(reason) = mozaic_reactor::emit(&strm, &asked, None) {
        eprintln!("couldn't note who answers: {reason}");
    }
}

async fn announce(thread: String, name: String, quote: String) {
    let raise = Raise {
        key: signal_key(&thread),
        severity: Severity::Info,
        title: format!("{name} answered your thread on “{quote}”"),
        panel: None,
        workspace: None,
        actions: Vec::new(),
    };
    drop(mozaic_reactor::request(ATTENTION, &raise).await);
}

async fn forget(thread: String) {
    let clear = Clear {
        key: signal_key(&thread),
    };
    drop(mozaic_reactor::request(ATTENTION, &clear).await);
}

impl Restarted for Threads {}

impl Reactor for Threads {
    fn start_thread(
        &mut self,
        event: Event<StartThread>,
    ) -> Result<Answer<StartThreadReply>, String> {
        let StartThread { selection, text } = &event.payload;
        let started = quote_of(selection)
            .ok_or_else(|| NOTHING_TO_QUOTE.to_owned())
            .and_then(|quote| {
                let text = said(text)?.to_owned();
                let fact = ThreadStarted {
                    quote,
                    line: selection.first_line,
                    author: settings().your_name,
                    text,
                };
                self.asking.insert(
                    event.id.clone(),
                    Asking {
                        panel: selection.panel.clone(),
                        place: place_of(selection),
                    },
                );
                mozaic_reactor::emit(&stream_of(&subject_of(selection)), &fact, Some(&event.id))
            })
            .map(|()| STARTED.to_owned());
        Ok(Answer::Now(WitResult::from(started)))
    }

    fn thread_started(&mut self, event: Event<ThreadStarted>) -> Result<(), String> {
        let Some(asking) = event
            .caused_by
            .as_deref()
            .and_then(|request| self.asking.remove(request))
        else {
            return Ok(());
        };
        let ThreadStarted {
            quote,
            author,
            text,
            ..
        } = event.payload;
        let question = ThreadQuestion {
            thread: event.id,
            strm: event.stream,
            author,
            place: asking.place,
            quote,
            text,
            reply: false,
        };
        mozaic_reactor::spawn(put(question, Some(asking.panel), None));
        Ok(())
    }

    fn reply_thread(
        &mut self,
        event: Event<ReplyThread>,
    ) -> Result<Answer<ReplyThreadReply>, String> {
        let ReplyThread { thread, text } = &event.payload;
        let replied = said(text).and_then(|text| {
            let author = settings().your_name;
            let fact = ThreadReplied {
                thread: thread.clone(),
                comment: Comment {
                    author: author.clone(),
                    agent: false,
                    text: text.to_owned(),
                },
            };
            mozaic_reactor::emit(&event.stream, &fact, Some(&event.id))?;
            if let Some(held) = thread_on(&event.stream, thread)
                && let Some(terminal) = held.agent
            {
                let question = ThreadQuestion {
                    thread: held.id,
                    strm: event.stream.clone(),
                    author,
                    place: held.place.unwrap_or_default(),
                    quote: held.quote,
                    text: text.to_owned(),
                    reply: true,
                };
                mozaic_reactor::spawn(put(question, None, Some(terminal)));
            }
            Ok(())
        });
        Ok(Answer::Now(WitResult::from(replied)))
    }

    fn thread_answered(&mut self, event: Event<ThreadAnswered>) -> Result<(), String> {
        let ThreadAnswered {
            thread,
            strm,
            name,
            text,
        } = event.payload;
        if !strm.starts_with(STREAM) {
            return Ok(());
        }
        let quote = thread_on(&strm, &thread).map(|held| held.quote);
        let replied = ThreadReplied {
            thread: thread.clone(),
            comment: Comment {
                author: name.clone(),
                agent: true,
                text,
            },
        };
        mozaic_reactor::emit(&strm, &replied, Some(&event.id))?;
        if settings().inbox {
            mozaic_reactor::spawn(announce(thread, name, quote.unwrap_or_default()));
        }
        Ok(())
    }

    fn see_thread(&mut self, event: Event<SeeThread>) -> Result<Answer<SeeThreadReply>, String> {
        let SeeThread { thread } = event.payload;
        let seen = ThreadSeen {
            thread: thread.clone(),
        };
        let noted = mozaic_reactor::emit(&event.stream, &seen, Some(&event.id));
        mozaic_reactor::spawn(forget(thread));
        Ok(Answer::Now(WitResult::from(noted)))
    }

    fn claude_target(
        &mut self,
        event: Event<ClaudeTarget>,
    ) -> Result<Answer<ClaudeTargetReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let everyone = matches!(settings().agents, AgentsOffered::EveryAgent);
        mozaic_reactor::spawn(async move {
            let asked = AgentThreadTarget {
                panel: payload.panel,
                everyone,
            };
            let answer = match mozaic_reactor::request(&stream, &asked).await {
                Ok(answer) => answer,
                Err(value) => WitResult::Err { value },
            };
            if let Err(reason) = mozaic_reactor::reply::<ClaudeTarget>(&id, &answer) {
                eprintln!("couldn't answer {id}: {reason}");
            }
        });
        Ok(Answer::Later(AGENT_WITHIN))
    }

    fn link_terminal(
        &mut self,
        event: Event<LinkTerminal>,
    ) -> Result<Answer<LinkTerminalReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        mozaic_reactor::spawn(async move {
            let linked = AgentLinkTerminal {
                panel: payload.panel,
                terminal: payload.terminal,
            };
            let answer = match mozaic_reactor::request(&stream, &linked).await {
                Ok(answer) => answer,
                Err(value) => WitResult::Err { value },
            };
            if let Err(reason) = mozaic_reactor::reply::<LinkTerminal>(&id, &answer) {
                eprintln!("couldn't answer {id}: {reason}");
            }
        });
        Ok(Answer::Later(AGENT_WITHIN))
    }

    fn resolve_thread(
        &mut self,
        event: Event<ResolveThread>,
    ) -> Result<Answer<ResolveThreadReply>, String> {
        let ResolveThread { thread } = &event.payload;
        let fact = ThreadResolved {
            thread: thread.clone(),
        };
        let resolved = mozaic_reactor::emit(&event.stream, &fact, Some(&event.id));
        Ok(Answer::Now(WitResult::from(resolved)))
    }

    fn reopen_thread(
        &mut self,
        event: Event<ReopenThread>,
    ) -> Result<Answer<ReopenThreadReply>, String> {
        let ReopenThread { thread } = &event.payload;
        let fact = ThreadReopened {
            thread: thread.clone(),
        };
        let reopened = mozaic_reactor::emit(&event.stream, &fact, Some(&event.id));
        Ok(Answer::Now(WitResult::from(reopened)))
    }
}
