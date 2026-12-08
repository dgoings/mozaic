use std::cell::RefCell;
use std::collections::HashMap;
use std::future::{self, Future};
use std::task::{Poll, Waker};

use futures::future::{Either, select};
use mozaic_agent::{Prompted, Said};
use mozaic_workspace::{AllPanels, Template, TemplatePanel};

use crate::clean::cut;
use crate::limits::MOST_TURN_REPLY;

const WORKSPACE: &str = "Workflows";
const STARTING_TRIES: u32 = 40;
const STARTING_MS: u32 = 250;
const TIMED_OUT: &str = "the agent hadn't finished after";

#[derive(Default)]
struct Waiting {
    skip: u32,
    finished: bool,
    waker: Option<Waker>,
}

thread_local! {
    static WAITING: RefCell<HashMap<String, Waiting>> = RefCell::new(HashMap::new());
}

pub struct Expecting {
    stream: String,
}

pub fn expect(stream: &str) -> Result<Expecting, String> {
    WAITING.with_borrow_mut(|waiting| {
        if waiting.contains_key(stream) {
            return Err(
                "another workflow is waiting on that terminal's agent, so this step can't use it yet"
                    .to_owned(),
            );
        }
        waiting.insert(stream.to_owned(), Waiting::default());
        Ok(Expecting {
            stream: stream.to_owned(),
        })
    })
}

pub fn hear(stream: &str) {
    let waker = WAITING.with_borrow_mut(|waiting| {
        let held = waiting.get_mut(stream)?;
        if held.skip > 0 {
            held.skip -= 1;
            return None;
        }
        held.finished = true;
        held.waker.take()
    });
    if let Some(waker) = waker {
        waker.wake();
    }
}

impl Expecting {
    pub fn skip_one(&self) {
        WAITING.with_borrow_mut(|waiting| {
            if let Some(held) = waiting.get_mut(&self.stream) {
                held.skip += 1;
            }
        });
    }

    fn finished(&self) -> impl Future<Output = ()> + '_ {
        future::poll_fn(move |cx| {
            WAITING.with_borrow_mut(|waiting| match waiting.get_mut(&self.stream) {
                Some(held) if held.finished => Poll::Ready(()),
                Some(held) => {
                    held.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
                None => Poll::Ready(()),
            })
        })
    }
}

impl Drop for Expecting {
    fn drop(&mut self) {
        WAITING.with_borrow_mut(|waiting| waiting.remove(&self.stream));
    }
}

pub trait Surroundings {
    async fn panels(&self) -> Result<AllPanels, String>;
    async fn open(&self, template: Template) -> Result<(), String>;
    async fn choose_provider(&self, terminal: &str, provider: &str) -> Result<(), String>;
    async fn wanted(&self, terminal: &str, folder: &str) -> Result<(), String>;
    async fn prompt(&self, terminal: &str, folder: &str, text: String) -> Result<Prompted, String>;
    fn said(&self, terminal: &str) -> Option<Said>;
    async fn pause(&self, ms: u32);
}

pub struct Asked<'a> {
    pub text: String,
    pub folder: &'a str,
    pub provider: Option<&'a str>,
    pub recorded: Option<&'a str>,
    pub timeout_ms: u32,
}

fn same_folder(one: &str, other: &str) -> bool {
    let real = |folder: &str| std::fs::canonicalize(folder).ok();
    one == other || real(one).is_some_and(|real_one| Some(real_one) == real(other))
}

pub fn found(listed: &AllPanels, recorded: Option<&str>, folder: &str) -> Option<String> {
    let terminals = || {
        listed
            .workspaces
            .iter()
            .flat_map(|workspace| &workspace.panels)
            .filter(|panel| panel.kind == mozaic_terminal::PACKAGE)
    };
    recorded
        .and_then(|recorded| terminals().find(|panel| panel.panel == recorded))
        .or_else(|| {
            terminals().find(|panel| {
                panel
                    .folder
                    .as_deref()
                    .is_some_and(|its| same_folder(its, folder))
            })
        })
        .map(|panel| panel.panel.clone())
}

fn workspace(folder: &str) -> Template {
    Template {
        name: WORKSPACE.to_owned(),
        glyph: None,
        color: None,
        panels: vec![TemplatePanel {
            id: "terminal".to_owned(),
            kind: mozaic_terminal::PACKAGE.to_owned(),
            cwd: Some(folder.to_owned()),
            run: None,
            path: None,
            view: None,
        }],
        groups: Vec::new(),
        places: Vec::new(),
        collapsed: Vec::new(),
        collapsed_groups: Vec::new(),
        view: None,
    }
}

async fn terminal_for<S: Surroundings>(
    surroundings: &S,
    recorded: Option<&str>,
    folder: &str,
) -> Result<String, String> {
    let listed = surroundings.panels().await?;
    if let Some(terminal) = found(&listed, recorded, folder) {
        return Ok(terminal);
    }
    if listed
        .workspaces
        .iter()
        .any(|workspace| workspace.name == WORKSPACE)
    {
        return Err(format!(
            "Open a terminal in {folder} in your {WORKSPACE} workspace, then run this again"
        ));
    }
    surroundings.open(workspace(folder)).await?;
    for _ in 0..STARTING_TRIES {
        surroundings.pause(STARTING_MS).await;
        if let Some(terminal) = found(&surroundings.panels().await?, None, folder) {
            return Ok(terminal);
        }
    }
    Err(format!(
        "Opened the {WORKSPACE} workspace, but its terminal hasn't started yet; run this again once it has"
    ))
}

pub fn timed_out(reason: &str) -> bool {
    reason.starts_with(TIMED_OUT)
}

pub fn last_reply(said: &Said) -> String {
    said.texts
        .iter()
        .rev()
        .find(|text| !text.trim().is_empty())
        .map(|text| cut(text, MOST_TURN_REPLY))
        .unwrap_or_default()
}

pub async fn prompt<S: Surroundings>(
    surroundings: &S,
    asked: Asked<'_>,
    found: impl FnOnce(&str),
) -> Result<String, String> {
    let terminal = terminal_for(surroundings, asked.recorded, asked.folder).await?;
    found(&terminal);
    if let Some(provider) = asked.provider {
        surroundings.choose_provider(&terminal, provider).await?;
    }
    surroundings.wanted(&terminal, asked.folder).await?;
    let expecting = expect(&terminal)?;
    let prompted = surroundings
        .prompt(&terminal, asked.folder, asked.text)
        .await?;
    if prompted == Prompted::Queued {
        expecting.skip_one();
    }
    let finished = expecting.finished();
    futures::pin_mut!(finished);
    let waited = surroundings.pause(asked.timeout_ms);
    futures::pin_mut!(waited);
    match select(finished, waited).await {
        Either::Left(_) => {}
        Either::Right(_) => {
            return Err(format!("{TIMED_OUT} {} minutes", asked.timeout_ms / 60_000));
        }
    }
    Ok(surroundings
        .said(&terminal)
        .map(|said| last_reply(&said))
        .unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use futures::FutureExt;
    use futures::executor::block_on;
    use mozaic_workspace::{ListedPanel, ListedWorkspace};
    use serde_json::json;

    use super::*;

    type Seen = (String, String, Option<String>);

    #[derive(Default)]
    struct Fake {
        panels: RefCell<Vec<(String, Vec<Seen>)>>,
        opened: Cell<u32>,
        chosen: RefCell<Vec<String>>,
        prompts: RefCell<Vec<String>>,
        answer: RefCell<Option<Prompted>>,
        finishes: Cell<u32>,
        said: RefCell<Option<Said>>,
        timeout: Cell<bool>,
    }

    fn panel(id: &str, folder: Option<&str>) -> Seen {
        (
            id.to_owned(),
            mozaic_terminal::PACKAGE.to_owned(),
            folder.map(str::to_owned),
        )
    }

    impl Fake {
        fn with(workspaces: Vec<(&str, Vec<Seen>)>) -> Fake {
            Fake {
                panels: RefCell::new(
                    workspaces
                        .into_iter()
                        .map(|(name, panels)| (name.to_owned(), panels))
                        .collect(),
                ),
                answer: RefCell::new(Some(Prompted::Started)),
                finishes: Cell::new(1),
                ..Fake::default()
            }
        }
    }

    impl Surroundings for Fake {
        async fn panels(&self) -> Result<AllPanels, String> {
            let workspaces = self
                .panels
                .borrow()
                .iter()
                .map(|(name, panels)| ListedWorkspace {
                    name: name.clone(),
                    open: true,
                    panels: panels
                        .iter()
                        .map(|(panel, kind, folder)| ListedPanel {
                            panel: panel.clone(),
                            kind: kind.clone(),
                            folder: folder.clone(),
                            running: false,
                            path: None,
                            yours: false,
                        })
                        .collect(),
                })
                .collect();
            Ok(AllPanels {
                you: String::new(),
                workspaces,
            })
        }

        async fn open(&self, template: Template) -> Result<(), String> {
            self.opened.set(self.opened.get() + 1);
            let folder = template.panels[0].cwd.clone();
            self.panels.borrow_mut().push((
                template.name,
                vec![panel("terminal:new", folder.as_deref())],
            ));
            Ok(())
        }

        async fn choose_provider(&self, _: &str, provider: &str) -> Result<(), String> {
            self.chosen.borrow_mut().push(provider.to_owned());
            Ok(())
        }

        async fn wanted(&self, _: &str, _: &str) -> Result<(), String> {
            Ok(())
        }

        async fn prompt(&self, terminal: &str, _: &str, text: String) -> Result<Prompted, String> {
            self.prompts.borrow_mut().push(text);
            for _ in 0..self.finishes.get() {
                hear(terminal);
            }
            Ok(self.answer.borrow().unwrap_or(Prompted::Started))
        }

        fn said(&self, _: &str) -> Option<Said> {
            self.said.borrow().clone()
        }

        async fn pause(&self, ms: u32) {
            if ms == STARTING_MS || self.timeout.get() {
                return;
            }
            future::pending::<()>().await;
        }
    }

    fn said(texts: &[&str]) -> Said {
        serde_json::from_value(json!({
            "turn": 1, "seq": "1", "prompt": "p", "texts": texts, "status": "finished"
        }))
        .unwrap()
    }

    fn asked<'a>(recorded: Option<&'a str>, provider: Option<&'a str>) -> Asked<'a> {
        Asked {
            text: "Triage my day".to_owned(),
            folder: "/work/app",
            provider,
            recorded,
            timeout_ms: 30 * 60_000,
        }
    }

    #[test]
    fn a_run_opens_one_terminal_and_the_next_reuses_the_one_the_first_recorded() {
        let fake = Fake::with(Vec::new());
        *fake.said.borrow_mut() = Some(said(&["first thought", "All done"]));
        let used = RefCell::new(String::new());
        let remember = |terminal: &str| *used.borrow_mut() = terminal.to_owned();
        let first = block_on(prompt(&fake, asked(None, None), remember)).unwrap();
        assert_eq!(*used.borrow(), "terminal:new");
        assert_eq!(first, "All done");
        assert_eq!(fake.opened.get(), 1);
        let recorded = used.borrow().clone();
        *used.borrow_mut() = String::new();
        block_on(prompt(&fake, asked(Some(&recorded), None), remember)).unwrap();
        assert_eq!(*used.borrow(), "terminal:new");
        assert_eq!(fake.opened.get(), 1);
        assert_eq!(fake.prompts.borrow().len(), 2);
        assert!(WAITING.with_borrow(HashMap::is_empty));
    }

    #[test]
    fn a_terminal_already_open_in_the_folder_is_used_and_no_provider_is_chosen_unless_named() {
        let fake = Fake::with(vec![(
            "Project",
            vec![
                panel("terminal:other", Some("/else")),
                panel("terminal:mine", Some("/work/app")),
            ],
        )]);
        let used = RefCell::new(String::new());
        block_on(prompt(&fake, asked(None, None), |terminal| {
            *used.borrow_mut() = terminal.to_owned();
        }))
        .unwrap();
        assert_eq!(*used.borrow(), "terminal:mine");
        assert_eq!(fake.opened.get(), 0);
        assert!(fake.chosen.borrow().is_empty());
        block_on(prompt(&fake, asked(None, Some("claude")), |_| {})).unwrap();
        assert_eq!(*fake.chosen.borrow(), ["claude"]);
    }

    #[test]
    fn a_workflows_workspace_without_the_terminal_is_not_opened_again() {
        let fake = Fake::with(vec![(
            "Workflows",
            vec![panel("terminal:x", Some("/else"))],
        )]);
        let refused = block_on(prompt(&fake, asked(None, None), |_| {})).unwrap_err();
        assert!(refused.contains("Open a terminal in /work/app"));
        assert_eq!(fake.opened.get(), 0);
        assert!(fake.prompts.borrow().is_empty());
    }

    #[test]
    fn a_turn_that_never_finishes_ends_the_step_at_the_timeout_and_leaves_nothing_waiting() {
        let fake = Fake::with(vec![("P", vec![panel("terminal:mine", Some("/work/app"))])]);
        fake.finishes.set(0);
        fake.timeout.set(true);
        let refused = block_on(prompt(&fake, asked(None, None), |_| {})).unwrap_err();
        assert!(refused.contains("hadn't finished after 30 minutes"));
        assert!(timed_out(&refused));
        assert!(WAITING.with_borrow(HashMap::is_empty));
    }

    #[test]
    fn a_prompt_queued_behind_a_running_turn_waits_for_the_turn_after_it() {
        let waiting = expect("terminal:queued").unwrap();
        waiting.skip_one();
        hear("terminal:queued");
        assert!(waiting.finished().now_or_never().is_none());
        hear("terminal:queued");
        assert!(waiting.finished().now_or_never().is_some());
    }

    #[test]
    fn a_terminal_another_workflow_waits_on_is_refused_and_a_turn_nobody_waits_for_is_ignored() {
        hear("terminal:nobody");
        let held = expect("terminal:a").unwrap();
        assert!(expect("terminal:a").is_err());
        drop(held);
        assert!(expect("terminal:a").is_ok());
    }

    #[test]
    fn the_last_reply_is_the_last_non_empty_text_cut_to_four_kilobytes() {
        assert_eq!(last_reply(&said(&["a", "b", "  "])), "b");
        assert_eq!(last_reply(&said(&[])), "");
        let long = "x".repeat(5_000);
        assert_eq!(last_reply(&said(&[&long])).len(), MOST_TURN_REPLY);
    }
}
