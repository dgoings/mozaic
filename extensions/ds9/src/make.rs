use std::rc::Rc;
use std::time::Duration;

use futures::channel::oneshot;
use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_agent::{Prompt, PromptReply};
use mozaic_reactor::Showing;
use mozaic_ui::Here;
use mozaic_wit_json::WitResult;
use mozaic_workspace::{AddPanel, Opened};
use serde_json::json;

use crate::back::{self, Pick};
use crate::boxes::pick;
use crate::bringing;
use crate::jobs::{self, Ended, Launch};
use crate::link;
use crate::making::{
    self, BASELINE_STEP, CREATE, GitSaid, Last, Next, Plan, Repo, Tools, WORKSPACE, form_key,
    front_folder,
};
use crate::mozaic_ds9::{
    InUse, Jobs, MakeFailed, MakeFailure, MakeFromForm, MakeStarted, Makes, Making, Network,
    NewSandboxConfirmed, NewSandboxOpened, NewSandboxRefused, PACKAGE, SandboxMade, SandboxSpec,
    SandboxWork,
};
use crate::reactor::{
    NO_NODE, POOL, PROBE_WITHIN_MS, Shared, TERMINAL, choose, claude_sandbox, ensure_listed,
    folder, list, new_panel, node_path, run, settings, short,
};

pub const MAKE_WITHIN: Duration = Duration::from_secs(80 * 60);
pub const CONFIRM_WITHIN: Duration = Duration::from_secs(30 * 60);
pub const FORM: &str = "new-sandbox";
const MOST_GIT_SAID: usize = 64 * 1024;
const MOST_PROMPT: usize = 256 * 1024;

pub struct Look {
    pub repo: Option<Repo>,
    pub file_network: Option<Network>,
    pub env_files: Vec<String>,
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

async fn git(folder: &str, args: &[&str]) -> Option<String> {
    let mut all = vec!["-C", folder];
    all.extend_from_slice(args);
    let ran = run("git", &all, PROBE_WITHIN_MS, MOST_GIT_SAID)
        .await
        .ok()?;
    (ran.code == Some(0)).then_some(ran.said)
}

async fn git_said(folder: &str) -> GitSaid {
    let origin = git(folder, &["remote", "get-url", "origin"]).await;
    if origin.as_deref().and_then(making::github_repo).is_none() {
        return GitSaid {
            origin,
            ..GitSaid::default()
        };
    }
    let upstream = git(
        folder,
        &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"],
    )
    .await;
    if upstream.is_none() {
        return GitSaid {
            origin,
            ..GitSaid::default()
        };
    }
    GitSaid {
        origin,
        upstream,
        porcelain: git(folder, &["--no-optional-locks", "status", "--porcelain"]).await,
        unpushed: git(folder, &["rev-list", "@{u}..HEAD"]).await,
    }
}

pub async fn look(folder: &str, known_home: Option<&str>) -> Result<Look, String> {
    let own = home();
    let homes: Vec<&str> = std::iter::once(own.as_str()).chain(known_home).collect();
    making::folder_fits(folder, &homes)?;
    if !std::path::Path::new(folder).is_dir() {
        return Err(format!("{folder} isn't a folder on this Mac"));
    }
    let said = git_said(folder).await;
    let file_network = std::fs::read_to_string(format!("{folder}/.ds9/sandbox.json"))
        .ok()
        .and_then(|text| making::network_in(&text));
    let names = std::fs::read_dir(folder)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(Look {
        repo: making::repo_of(&said),
        file_network,
        env_files: making::env_files(names),
    })
}

fn seed(shared: &Shared) -> u64 {
    crate::reactor::now_ms()
        .unsigned_abs()
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(shared.attempt())
}

fn plan_for(shared: &Shared, spec: &SandboxSpec, look: &Look) -> Plan {
    Plan {
        name: spec
            .name
            .clone()
            .unwrap_or_else(|| making::suggested_name(&spec.folder, seed(shared))),
        side: spec.side.unwrap_or(settings().create_on),
        network: fixed_network(look, spec.network.unwrap_or(Network::Open)),
        folder: spec.folder.clone(),
        repo: look.repo.clone(),
    }
}

fn fixed_network(look: &Look, picked: Network) -> Network {
    if look.file_network == Some(Network::Restricted) {
        Network::Restricted
    } else {
        picked
    }
}

pub fn opened(
    shared: &Shared,
    spec: &SandboxSpec,
    look: &Look,
    asked: Option<String>,
) -> NewSandboxOpened {
    let picked = spec.network.or(look.file_network).unwrap_or(Network::Open);
    let plan = plan_for(
        shared,
        &SandboxSpec {
            network: Some(picked),
            ..spec.clone()
        },
        look,
    );
    NewSandboxOpened {
        folder: plan.folder,
        name: plan.name,
        side: plan.side,
        network: plan.network,
        network_fixed: look.file_network == Some(Network::Restricted),
        repo: look.repo.as_ref().map(Repo::source),
        env_files: look.env_files.clone(),
        asked,
        cloud_ttl: settings().cloud_ttl,
    }
}

fn started_from(plan: &Plan) -> MakeStarted {
    MakeStarted {
        name: plan.name.clone(),
        side: plan.side,
        source: making::source_of(plan.repo.as_ref()),
        folder: plan.folder.clone(),
        network: plan.network,
    }
}

pub async fn begin(shared: &Rc<Shared>, plan: Plan) -> Result<String, String> {
    making::plan_fits(&plan, &settings().cloud_ttl)?;
    let name = plan.name.clone();
    if shared.driving.borrow().contains(&name) {
        return Err(format!("{name} is already being made"));
    }
    making::room_to_make(shared.driving.borrow().len())?;
    let listed = ensure_listed(shared)
        .await
        .ok_or("ds9 couldn't list your sandboxes")?;
    if pick(&listed, &name).is_some() {
        return Err(format!("You already have a sandbox named {name}"));
    }
    node_path(shared).await.ok_or(NO_NODE)?;
    let started = started_from(&plan);
    mozaic_reactor::emit(PACKAGE, &started, None)?;
    shared.driving.borrow_mut().insert(name.clone());
    mozaic_reactor::spawn(drive(Rc::clone(shared), started, None, None));
    Ok(name)
}

struct Step {
    step: String,
    ok: bool,
    said: String,
}

fn launch_for<'a>(
    step: &'static str,
    made: &'a MakeStarted,
    node: &'a str,
) -> Result<Launch<'a>, String> {
    let settings = settings();
    let ds9 = settings.ds9_command.clone();
    let (argv, ok_said) = match step {
        CREATE => {
            let plan = Plan {
                name: made.name.clone(),
                side: made.side,
                network: made.network,
                folder: made.folder.clone(),
                repo: making::repo_from_source(&made.source),
            };
            making::plan_fits(&plan, &settings.cloud_ttl)?;
            let mut argv = vec![ds9];
            argv.extend(making::create_args(&plan, &settings.cloud_ttl));
            (argv, made.name.clone())
        }
        BASELINE_STEP => {
            let mut argv = vec![ds9];
            argv.extend(making::baseline_args(&made.name, made.side));
            (argv, String::new())
        }
        _ => {
            let cache = folder("MOZAIC_EXTENSION_CACHE")?;
            link::ensure(&cache, 0)?;
            let carrier = link::carrier(&cache);
            let tools = Tools {
                carrier: &carrier,
                sbx: &settings.sbx_command,
                ds9: &ds9,
            };
            let mut argv = vec![node.to_owned()];
            argv.extend(making::runtime_args(&tools, &made.name, made.side));
            (argv, String::new())
        }
    };
    Ok(Launch {
        kind: step,
        sandbox: &made.name,
        node,
        argv,
        within_minutes: making::within_minutes(step),
        ok_said,
    })
}

async fn run_step(shared: &Rc<Shared>, step: &'static str, made: &MakeStarted) -> Ended {
    let Some(node) = node_path(shared).await else {
        return Ended::failed(NO_NODE);
    };
    match launch_for(step, made, &node) {
        Ok(launch) => jobs::run_job(Rc::clone(shared), launch).await,
        Err(said) => Ended::failed(said),
    }
}

fn finish(shared: &Shared, name: &str, result: &Result<(), String>) {
    shared.driving.borrow_mut().remove(name);
    let waiting = shared.made_waiters.borrow_mut().remove(name);
    for waiter in waiting.unwrap_or_default() {
        drop(waiter.send(result.clone()));
    }
}

async fn drive(
    shared: Rc<Shared>,
    made: MakeStarted,
    mut last: Option<Step>,
    mut running: Option<(String, String)>,
) {
    let upload = making::repo_from_source(&made.source).is_none();
    let result = loop {
        if let Some((id, step)) = running.take() {
            let within = making::within_minutes(&step);
            let ended = jobs::adopt(Rc::clone(&shared), id, within).await;
            last = Some(Step {
                step,
                ok: ended.ok,
                said: ended.said,
            });
            continue;
        }
        let shown = last.as_ref().map(|last| Last {
            step: &last.step,
            ok: last.ok,
            said: &last.said,
        });
        match making::next(upload, shown.as_ref()) {
            Next::Run(step) => {
                let ended = run_step(&shared, step, &made).await;
                last = Some(Step {
                    step: step.to_owned(),
                    ok: ended.ok,
                    said: ended.said,
                });
            }
            Next::Made => break Ok(()),
            Next::Failed(reason) => break Err(reason),
        }
    };
    let form = shared.form_streams.borrow_mut().remove(&made.name);
    let mut streams = std::iter::once(PACKAGE.to_owned()).chain(form);
    let recorded = streams.try_for_each(|stream| match &result {
        Ok(()) => mozaic_reactor::emit(
            &stream,
            &SandboxMade {
                name: made.name.clone(),
                side: made.side,
                source: made.source.clone(),
                folder: made.folder.clone(),
                network: made.network,
            },
            None,
        ),
        Err(reason) => mozaic_reactor::emit(
            &stream,
            &MakeFailed {
                make_failure: MakeFailure {
                    name: made.name.clone(),
                    reason: short(&format!("Couldn't make {}: {reason}", made.name)),
                },
            },
            None,
        ),
    });
    if let Err(reason) = recorded {
        eprintln!("couldn't record how making {} went: {reason}", made.name);
    }
    list(Rc::clone(&shared)).await;
    finish(
        &shared,
        &made.name,
        &result.map_err(|reason| short(&reason)),
    );
}

pub fn resume(shared: &Rc<Shared>) {
    let makes = mozaic_reactor::query(PACKAGE, &Makes {}).unwrap_or_default();
    let jobs = mozaic_reactor::query(PACKAGE, &Jobs {}).unwrap_or_default();
    for job in &jobs {
        if crate::moving::ours(&job.kind)
            || makes
                .iter()
                .any(|making| making.job.as_deref() == Some(job.id.as_str()))
        {
            continue;
        }
        mozaic_reactor::spawn(bringing::adopted(Rc::clone(shared), job.clone()));
    }
    for making in makes {
        if !shared.driving.borrow_mut().insert(making.name.clone()) {
            continue;
        }
        let (last, running) = resumed(&making);
        let made = MakeStarted {
            name: making.name,
            side: making.side,
            source: making.source,
            folder: making.folder,
            network: making.network,
        };
        mozaic_reactor::spawn(drive(Rc::clone(shared), made, last, running));
    }
}

fn resumed(making: &Making) -> (Option<Step>, Option<(String, String)>) {
    let step = making.step.clone().unwrap_or_else(|| CREATE.to_owned());
    match (&making.job, making.ok) {
        (Some(id), _) => (None, Some((id.clone(), step))),
        (None, Some(ok)) => (
            Some(Step {
                step,
                ok,
                said: making.said.clone().unwrap_or_default(),
            }),
            None,
        ),
        (None, None) => (None, None),
    }
}

pub async fn wait_made(shared: &Shared, name: &str) -> Result<(), String> {
    if !shared.driving.borrow().contains(name) {
        return Err(format!("{name} isn't being made"));
    }
    let (sender, made) = oneshot::channel();
    shared
        .made_waiters
        .borrow_mut()
        .entry(name.to_owned())
        .or_default()
        .push(sender);
    made.await
        .unwrap_or_else(|_| Err(format!("Mozaic stopped waiting for {name}")))
}

pub fn show_form(
    spec: &SandboxSpec,
    asked: Option<&str>,
    beside: Option<String>,
) -> Result<(), String> {
    let args = json!({
        "folder": spec.folder,
        "name": spec.name,
        "side": spec.side,
        "network": spec.network,
        "asked": asked,
    });
    let showing = Showing {
        key: Some(form_key(&spec.folder, asked)),
        beside,
        line: None,
    };
    mozaic_reactor::show_panel(Some(FORM), &args, showing)
}

pub fn spec_of(folder: String) -> SandboxSpec {
    SandboxSpec {
        folder,
        name: None,
        side: None,
        network: None,
    }
}

fn no_folder(stream: &str) -> Result<(), String> {
    let reason = "Click the terminal you want a sandbox for, so it is the only one in front, and wait until it has said which folder it's in";
    let fact = NewSandboxRefused {
        folder: String::new(),
        reason: reason.to_owned(),
    };
    mozaic_reactor::emit(stream, &fact, None)?;
    Err(reason.to_owned())
}

pub async fn fill_form(
    shared: Rc<Shared>,
    stream: String,
    spec: Option<SandboxSpec>,
    here: Option<Here>,
    asked: Option<String>,
) -> Result<(), String> {
    let known_home = here.as_ref().map(|here| here.home.clone());
    let spec = match spec {
        Some(spec) => spec,
        None => match here.as_ref().and_then(front_folder) {
            Some(folder) => spec_of(folder),
            None => return no_folder(&stream),
        },
    };
    match look(&spec.folder, known_home.as_deref()).await {
        Ok(look) => {
            let fact = opened(&shared, &spec, &look, asked);
            mozaic_reactor::emit(&stream, &fact, None)
        }
        Err(reason) => {
            let fact = NewSandboxRefused {
                folder: spec.folder.clone(),
                reason: short(&reason),
            };
            mozaic_reactor::emit(&stream, &fact, None)?;
            Err(reason)
        }
    }
}

pub async fn from_form(
    shared: Rc<Shared>,
    stream: String,
    form: MakeFromForm,
) -> Result<String, String> {
    let look = look(&form.folder, None).await?;
    if look.repo.as_ref().map(Repo::source) != form.repo {
        return Err(format!(
            "{} changed since the form opened, so it would get in another way: close this and open New sandbox again",
            form.folder
        ));
    }
    let plan = Plan {
        name: form.name.trim().to_owned(),
        side: form.side,
        network: fixed_network(&look, form.network),
        folder: form.folder,
        repo: look.repo,
    };
    let name = begin(&shared, plan).await?;
    mozaic_reactor::emit(&stream, &NewSandboxConfirmed { name: name.clone() }, None)?;
    if stream != PACKAGE {
        shared
            .form_streams
            .borrow_mut()
            .insert(name.clone(), stream.clone());
    }
    if let Some(asked) = form.asked
        && let Some(waiting) = shared.confirming.borrow_mut().remove(&asked)
    {
        drop(waiting.send(name.clone()));
    }
    Ok(name)
}

async fn confirmed(shared: &Rc<Shared>, spec: SandboxSpec, asked: &str) -> Result<String, String> {
    let look = look(&spec.folder, None).await?;
    let plan = plan_for(shared, &spec, &look);
    if !back::asks_first(look.repo.is_some(), plan.side) {
        return begin(shared, plan).await;
    }
    making::room_to_ask(shared.confirming.borrow().len())?;
    let (sender, confirmed) = oneshot::channel();
    shared
        .confirming
        .borrow_mut()
        .insert(asked.to_owned(), sender);
    show_form(&spec, Some(asked), None)?;
    let limit =
        mozaic_reactor::sleep(u32::try_from(CONFIRM_WITHIN.as_millis()).unwrap_or(u32::MAX));
    pin_mut!(limit);
    match future::select(confirmed, limit).await {
        Either::Left((Ok(name), _)) => Ok(name),
        _ => {
            shared.confirming.borrow_mut().remove(asked);
            Err(format!(
                "Nobody confirmed making a sandbox from {}",
                spec.folder
            ))
        }
    }
}

pub async fn make(shared: Rc<Shared>, asked: String, spec: SandboxSpec) -> Result<String, String> {
    let name = confirmed(&shared, spec, &asked).await?;
    wait_made(&shared, &name).await?;
    Ok(name)
}

fn users_of(name: &str) -> Vec<(String, bool)> {
    mozaic_reactor::query(PACKAGE, &InUse {})
        .unwrap_or_default()
        .into_iter()
        .filter(|used| used.sandbox == name)
        .map(|used| (used.terminal, used.working))
        .collect()
}

async fn prompt(terminal: &str, text: &str) -> Result<(), String> {
    let asked = Prompt {
        text: text.to_owned(),
        cwd: WORKSPACE.to_owned(),
        attachment: None,
        excerpts: Vec::new(),
    };
    match mozaic_reactor::request(terminal, &asked).await? {
        PromptReply::Ok { .. } => Ok(()),
        PromptReply::Err { value } => Err(value),
    }
}

pub async fn run_in(
    shared: Rc<Shared>,
    asked: String,
    work: SandboxWork,
) -> Result<String, String> {
    if work.prompt.trim().is_empty() {
        return Err("Give Claude a prompt to run".to_owned());
    }
    if work.prompt.len() > MOST_PROMPT {
        return Err(format!("The prompt is over {} KB", MOST_PROMPT / 1024));
    }
    let (name, fresh) = match (work.sandbox, work.spec) {
        (Some(name), _) => {
            let name = claude_sandbox(&shared, &name).await?.name;
            match back::terminal_for(&users_of(&name)) {
                Pick::Reuse(terminal) => {
                    prompt(&terminal, &work.prompt).await?;
                    return Ok(terminal);
                }
                Pick::Full => return Err(back::full_said(&name)),
                Pick::New => (name, false),
            }
        }
        (None, Some(spec)) => (confirmed(&shared, spec, &asked).await?, true),
        (None, None) => return Err("Name a sandbox, or say how to make one".to_owned()),
    };
    let workspace = match work.workspace {
        Some(workspace) => workspace,
        None => mozaic_reactor::query(POOL, &Opened {})?
            .ok_or("Open a workspace first, so the terminal has somewhere to go")?,
    };
    let panel = new_panel(&shared);
    choose(&panel, &name).await?;
    let adding = AddPanel {
        workspace,
        panel: panel.clone(),
        kind: TERMINAL.to_owned(),
    };
    if let WitResult::Err { value } = mozaic_reactor::request(POOL, &adding).await? {
        return Err(value);
    }
    if fresh {
        let (terminal, text) = (panel.clone(), work.prompt);
        mozaic_reactor::spawn(async move {
            match wait_made(&shared, &name).await {
                Ok(()) => {
                    if let Err(reason) = prompt(&terminal, &text).await {
                        eprintln!("couldn't prompt Claude in {name}: {reason}");
                    }
                }
                Err(reason) => eprintln!("didn't prompt Claude in {name}: {reason}"),
            }
        });
    } else {
        prompt(&panel, &work.prompt).await?;
    }
    Ok(panel)
}
