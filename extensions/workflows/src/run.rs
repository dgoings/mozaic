use std::cell::RefCell;
use std::collections::HashMap;

use mozaic_agent::{
    AgentWanted, AgentWantedReply, ChooseProvider, ChooseProviderReply, LatestSaid, Prompt,
    PromptReply, Prompted, Said,
};
use mozaic_attention::{Action, Raise, Severity as Level};
use mozaic_wit_json::WitResult;
use mozaic_workspace::{
    AllPanels, ListPanels, ListPanelsReply, OpenTemplate, OpenTemplateReply, Template,
};
use serde_json::Value;

use crate::cap::{Cap, Verdict};
use crate::clean::{self, cut};
use crate::guard::{Admit, Guard};
use crate::limits::{MOST_REPLY, MOST_UNATTENDED_PROMPTS};
use crate::mozaic_workflows::{
    Outcome, PACKAGE, RunFinished, RunPrompted, Settings, Severity, Step, StepFinished, Terminal,
    Workflow, WorkflowPaused, WorkflowTerminal,
};
use crate::prompting::{self, Asked, Surroundings};
use crate::template::{self, Context, Heard};
use crate::time::now_ms;

const ATTENTION: &str = mozaic_attention::PACKAGE;
const WORKSPACES: &str = mozaic_workspace::PACKAGE;
const WHY_FAILED: usize = 200;
const LONGEST_WAIT_MINUTES: u32 = 24 * 60;

pub struct Queued {
    pub run: String,
    pub workflow: Workflow,
    pub fact: Option<Value>,
    pub event: Option<(String, i64)>,
    pub trigger: Option<String>,
    pub unattended: bool,
}

thread_local! {
    static CAP: RefCell<Cap> = RefCell::new(Cap::default());
    static GUARDS: RefCell<HashMap<String, Guard<Queued>>> = RefCell::new(HashMap::new());
}

pub fn admit(id: &str, now: i64, queued: Queued) -> Admit<Queued> {
    GUARDS.with_borrow_mut(|guards| guards.entry(id.to_owned()).or_default().admit(now, queued))
}

pub fn cap(now: i64, triggered: bool) -> Verdict {
    CAP.with_borrow_mut(|cap| cap.admit(now, triggered))
}

pub fn prompts_allowed(id: &str, now: i64, count: usize) -> bool {
    count == 0
        || GUARDS.with_borrow_mut(|guards| {
            guards
                .entry(id.to_owned())
                .or_default()
                .prompted(now, count)
        })
}

pub fn take_waiting(id: &str) -> Vec<Queued> {
    GUARDS.with_borrow_mut(|guards| {
        guards
            .get_mut(id)
            .map(Guard::take_waiting)
            .unwrap_or_default()
    })
}

pub fn resume(id: &str) {
    GUARDS.with_borrow_mut(|guards| {
        if let Some(guard) = guards.get_mut(id) {
            guard.resume();
        }
    });
}

fn finished(id: &str) -> Option<Queued> {
    GUARDS.with_borrow_mut(|guards| guards.get_mut(id).and_then(Guard::finished))
}

pub fn cause(run: &str) -> &str {
    run.split('~').next().unwrap_or(run)
}

pub fn record<F: mozaic_wit_json::Fact>(fact: &F, caused_by: &str) {
    let caused_by = cause(caused_by);
    if let Err(reason) = mozaic_reactor::emit(PACKAGE, fact, Some(caused_by)) {
        eprintln!("couldn't record a {}: {reason}", F::TYPE);
    }
}

pub fn finish(run: &str, outcome: Outcome) {
    record(
        &RunFinished {
            run: run.to_owned(),
            outcome,
        },
        run,
    );
}

pub fn paused_key(id: &str) -> String {
    format!("paused-{id}")
}

pub fn pause(workflow: &Workflow, why: &str, caused_by: &str) {
    record(
        &WorkflowPaused {
            id: workflow.id.clone(),
            why: why.to_owned(),
        },
        caused_by,
    );
    for waiting in take_waiting(&workflow.id) {
        finish(
            &waiting.run,
            Outcome::Skipped {
                value: "paused".to_owned(),
            },
        );
    }
    let raise = Raise {
        key: paused_key(&workflow.id),
        severity: Level::Warn,
        title: format!("{} was paused: {why}", workflow.name),
        panel: None,
        workspace: None,
        actions: vec![Action {
            label: "Resume".to_owned(),
            strm: PACKAGE.to_owned(),
            request: format!("{PACKAGE}/switch"),
            payload: serde_json::json!({"id": workflow.id, "on": true}).to_string(),
        }],
    };
    mozaic_reactor::spawn(async move {
        drop(mozaic_reactor::request(ATTENTION, &raise).await);
    });
}

pub fn too_many_prompts() -> String {
    format!(
        "its agent steps would run more than {MOST_UNATTENDED_PROMPTS} times in an hour without you starting them"
    )
}

fn level(severity: &Severity) -> Level {
    match severity {
        Severity::Bad => Level::Bad,
        Severity::Warn => Level::Warn,
        Severity::Info => Level::Info,
        Severity::Ok => Level::Ok,
    }
}

fn refused(reply: &str) -> Option<String> {
    let value: Value = serde_json::from_str(reply).ok()?;
    if value.get("_tag")? != "err" {
        return None;
    }
    Some(match value.get("value") {
        Some(Value::String(reason)) => reason.clone(),
        Some(other) => other.to_string(),
        None => "the request was refused".to_owned(),
    })
}

struct Live;

impl Surroundings for Live {
    async fn panels(&self) -> Result<AllPanels, String> {
        match mozaic_reactor::request(WORKSPACES, &ListPanels {}).await? {
            ListPanelsReply::Ok { value } => Ok(value),
            ListPanelsReply::Err { value } => Err(value),
        }
    }

    async fn open(&self, template: Template) -> Result<(), String> {
        match mozaic_reactor::request(WORKSPACES, &OpenTemplate { template }).await? {
            OpenTemplateReply::Ok { .. } => Ok(()),
            OpenTemplateReply::Err { value } => Err(value),
        }
    }

    async fn choose_provider(&self, terminal: &str, provider: &str) -> Result<(), String> {
        let choose = ChooseProvider {
            provider: provider.to_owned(),
        };
        match mozaic_reactor::request(terminal, &choose).await? {
            ChooseProviderReply::Ok { .. } => Ok(()),
            ChooseProviderReply::Err { value } => Err(value),
        }
    }

    async fn wanted(&self, terminal: &str, folder: &str) -> Result<(), String> {
        let wanted = AgentWanted {
            cwd: folder.to_owned(),
        };
        match mozaic_reactor::request(terminal, &wanted).await? {
            AgentWantedReply::Ok { .. } => Ok(()),
            AgentWantedReply::Err { value } => Err(value),
        }
    }

    async fn prompt(&self, terminal: &str, folder: &str, text: String) -> Result<Prompted, String> {
        let prompt = Prompt {
            text,
            cwd: folder.to_owned(),
            attachment: None,
            excerpts: Vec::new(),
        };
        match mozaic_reactor::request(terminal, &prompt).await? {
            PromptReply::Ok { value } => Ok(value),
            PromptReply::Err { value } => Err(value),
        }
    }

    fn said(&self, terminal: &str) -> Option<Said> {
        mozaic_reactor::query(terminal, &LatestSaid {})
            .ok()
            .flatten()
    }

    async fn pause(&self, ms: u32) {
        mozaic_reactor::sleep(ms).await;
    }
}

fn wait_ms() -> u32 {
    let settings: Settings = mozaic_reactor::settings_or(Settings::defaults);
    settings
        .prompt_timeout_minutes
        .clamp(1, LONGEST_WAIT_MINUTES)
        * 60_000
}

fn recorded_terminal(id: &str) -> Option<String> {
    mozaic_reactor::query(PACKAGE, &Terminal { id: id.to_owned() })
        .ok()
        .flatten()
}

async fn prompted(
    workflow: &Workflow,
    run: &str,
    step: &crate::mozaic_workflows::PromptStep,
    context: &Context<'_>,
    panel: &mut Option<String>,
) -> Result<String, String> {
    let recorded = recorded_terminal(&workflow.id);
    let asked = Asked {
        text: template::render(&step.text, context)?,
        folder: &step.folder,
        provider: step.provider.as_deref(),
        recorded: recorded.as_deref(),
        timeout_ms: wait_ms(),
    };
    let found = |terminal: &str| {
        *panel = Some(terminal.to_owned());
        if recorded.as_deref() != Some(terminal) {
            record(
                &WorkflowTerminal {
                    id: workflow.id.clone(),
                    panel: terminal.to_owned(),
                },
                run,
            );
        }
        record(
            &RunPrompted {
                run: run.to_owned(),
                panel: terminal.to_owned(),
            },
            run,
        );
    };
    prompting::prompt(&Live, asked, found).await
}

async fn perform(
    workflow: &Workflow,
    run: &str,
    number: usize,
    step: &Step,
    context: &Context<'_>,
    panel: &mut Option<String>,
) -> Result<String, String> {
    match step {
        Step::Signal(step) => {
            let title = template::render(&step.title, context)?;
            let raise = Raise {
                key: format!("{}-{number}", workflow.id),
                severity: level(&step.severity),
                title,
                panel: None,
                workspace: None,
                actions: Vec::new(),
            };
            match mozaic_reactor::request(ATTENTION, &raise).await? {
                WitResult::Ok { .. } => Ok("raised".to_owned()),
                WitResult::Err { value } => Err(value),
            }
        }
        Step::Request(step) => {
            clean::sendable(&step.r#type)?;
            let stream = template::render(&step.r#stream, context)?;
            let payload = template::render_args(&step.args, context)?;
            let reply = mozaic_reactor::request_named(&stream, &step.r#type, &payload).await?;
            match refused(&reply) {
                Some(reason) => Err(reason),
                None => Ok(reply),
            }
        }
        Step::Prompt(step) => prompted(workflow, run, step, context, panel).await,
    }
}

async fn run_one(queued: Queued) {
    let Queued {
        run,
        workflow,
        fact,
        event,
        trigger,
        unattended,
    } = queued;
    if trigger.is_some()
        && let Err(reason) = clean::unattended(&workflow)
    {
        finish(
            &run,
            Outcome::Skipped {
                value: cut(&reason, WHY_FAILED),
            },
        );
        return;
    }
    let mut replies: Vec<String> = Vec::new();
    let mut panel: Option<String> = None;
    for (at, step) in workflow.steps.iter().enumerate() {
        let number = at + 1;
        let context = Context {
            fact: fact.as_ref(),
            event: event.as_ref().map(|(stream, at)| Heard { stream, at: *at }),
            now: now_ms(),
            workflow: &workflow.name,
            replies: &replies,
        };
        let result = perform(&workflow, &run, number, step, &context, &mut panel).await;
        let (ok, reply) = match &result {
            Ok(reply) => (true, reply.clone()),
            Err(reason) => (false, reason.clone()),
        };
        let kept = match step {
            Step::Request(step) if ok => clean::kept_reply(&step.r#type, &reply),
            _ => reply.clone(),
        };
        record(
            &StepFinished {
                run: run.clone(),
                step: u32::try_from(number).unwrap_or(u32::MAX),
                ok,
                reply: cut(&kept, MOST_REPLY),
            },
            &run,
        );
        replies.push(reply);
        if let Err(reason) = result {
            let why = format!("step {number} failed: {}", cut(&reason, WHY_FAILED));
            finish(&run, Outcome::Failed { value: why.clone() });
            if unattended && matches!(step, Step::Prompt(_)) && prompting::timed_out(&reason) {
                pause(
                    &workflow,
                    "its agent didn't finish a turn while nobody was watching",
                    &run,
                );
            }
            if trigger.is_some() {
                failed_signal(&workflow, &why, panel);
            }
            return;
        }
    }
    finish(&run, Outcome::Finished);
}

pub async fn drive(first: Queued) {
    let mut next = Some(first);
    while let Some(queued) = next {
        let id = queued.workflow.id.clone();
        run_one(queued).await;
        next = finished(&id);
    }
}

fn failed_signal(workflow: &Workflow, why: &str, panel: Option<String>) {
    let raise = Raise {
        key: format!("failed-{}", workflow.id),
        severity: Level::Bad,
        title: format!("{} failed: {}", workflow.name, cut(why, WHY_FAILED)),
        panel,
        workspace: None,
        actions: Vec::new(),
    };
    mozaic_reactor::spawn(async move {
        drop(mozaic_reactor::request(ATTENTION, &raise).await);
    });
}
