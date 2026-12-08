use std::cell::RefCell;
use std::collections::HashMap;

use mozaic_attention::{Raise, Severity as Level};
use mozaic_wit_json::WitResult;
use serde_json::Value;

use crate::clean::{self, cut};
use crate::guard::{Admit, Guard};
use crate::limits::MOST_REPLY;
use crate::mozaic_workflows::{
    Outcome, PACKAGE, RunFinished, Severity, Step, StepFinished, Workflow,
};
use crate::template::{self, Context, Heard};
use crate::time::now_ms;

const ATTENTION: &str = mozaic_attention::PACKAGE;
const WHY_FAILED: usize = 200;

pub struct Queued {
    pub run: String,
    pub workflow: Workflow,
    pub fact: Option<Value>,
    pub event: Option<(String, i64)>,
}

thread_local! {
    static GUARDS: RefCell<HashMap<String, Guard<Queued>>> = RefCell::new(HashMap::new());
}

pub fn admit(id: &str, now: i64, queued: Queued) -> Admit<Queued> {
    GUARDS.with_borrow_mut(|guards| guards.entry(id.to_owned()).or_default().admit(now, queued))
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

pub fn record<F: mozaic_wit_json::Fact>(fact: &F, caused_by: &str) {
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

async fn perform(
    workflow: &Workflow,
    number: usize,
    step: &Step,
    context: &Context<'_>,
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
        Step::Prompt(_) => Err("prompt steps aren't available yet".to_owned()),
    }
}

async fn run_one(queued: Queued) {
    let Queued {
        run,
        workflow,
        fact,
        event,
    } = queued;
    let mut replies: Vec<String> = Vec::new();
    for (at, step) in workflow.steps.iter().enumerate() {
        let number = at + 1;
        let context = Context {
            fact: fact.as_ref(),
            event: event.as_ref().map(|(stream, at)| Heard { stream, at: *at }),
            now: now_ms(),
            workflow: &workflow.name,
            replies: &replies,
        };
        let result = perform(&workflow, number, step, &context).await;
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
            finish(&run, Outcome::Failed { value: why });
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
