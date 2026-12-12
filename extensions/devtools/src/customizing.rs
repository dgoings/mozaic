use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;

use futures::StreamExt;
use mozaic_agent::{Prompt, PromptReply};
use mozaic_catalog::{Show, ShowReply};
use mozaic_file::CloseFile;
use mozaic_reactor::{Command, Process};
use mozaic_terminal::Close;
use mozaic_wit_json::{Request, U64};
use mozaic_workspace::{
    AllPanels, CloseWorkspace, CloseWorkspaceReply, ListPanels, ListPanelsReply, ListedPanel,
    OpenTemplate, OpenTemplateReply, OpenWorkspace, OpenWorkspaceReply, Template, TemplatePanel,
    Workspaces,
};
use serde::Deserialize;

use crate::checkout;
use crate::mozaic_devtools::{
    ChangeCopy, ChangeCore, ChangedFile, ChangesSeen, CopyReset, CopyRetired, Customized,
    ExtensionBuilding, ExtensionBuilt, ExtensionMade, ExtensionTested, FinishedBuild, Fix, Merge,
    OfferUpstream, Offered, Problem, PullRequest, PullRequestSeen, PullRequestState, Reset,
    RunTests, Settings, ShippedSeen, TestRun, YourExtension, Yours,
};
use crate::names::{WINDOW, subject};
use crate::progress;

const STREAM: &str = crate::mozaic_devtools::PACKAGE;
const WORKSPACES: &str = mozaic_workspace::PACKAGE;
const TERMINAL: &str = mozaic_terminal::PACKAGE;
const FILE: &str = mozaic_file::PACKAGE;
const APP: &str = "mozaic:app";
const CATALOG: &str = mozaic_catalog::PACKAGE;
const PATCH: &str = "patch";
const CHECK_EVERY_MS: u32 = 10 * 60 * 1000;
const STARTING_TRIES: u32 = 40;
const STARTING_MS: u32 = 250;
const FIXING: &str = "This extension, {name}, {what}:\n\n{said}\n\nFix it: change what's needed, run `mozaic test`, and commit with a message that says what changed. Mozaic rebuilds it each time a file changes. Ask me when you can't tell what's wrong.";
const OFFERING: &str = "I'd like to offer my change to Mozaic's {name} extension back to Mozaic, as a pull request. First review it as a careful stranger would, and don't soften what you find: commit everything first (`git status` should be clean), then read `mozaic ext diff {name}` and the files around it. Check:\n- Correctness: logic errors, unhandled cases, bad edge conditions, and tests that don't test what they claim.\n- Where it lives: the change belongs in this extension's folder; tell me when it needs the daemon, the host, or `wit/reactor.wit`, which need an issue first.\n- No code comments: flag every comment the change adds.\n- Neighboring conventions: naming, layout, error handling, test style, and imports match the files beside the change, with shared code pulled out rather than copied.\n- Shared types: a changed record shape in `wit/` has `mozaic ext bump` and upcasters.\n- Checks: run `mozaic test` yourself now, after the last change, and report whether it passed.\n- Visible design choices: layout, wording, sizes, and interactions nothing settles must be listed with 2 to 4 options and a recommendation, not picked silently.\n- Nothing stray: no secrets, personal paths or names, or build output, and no decision entries or release notes.\nFix what you can in a small commit with a message that says what changed, and run `mozaic test` again; leave design questions in Left. Then write the review to `{review}` in this shape, with no Reviewed line, since Mozaic adds the commit it offers:\n### Found\n- <finding, with file:line> (fixed in <short sha> | left)\n### Checked\n- `<command>`: passed | failed | not run (<why>)\n### Fixed\n- <what the review's own commits changed, or nothing>\n### Left\n- <open item for me, or nothing>\nThen run `mozaic ext offer {name} --review {review}` and tell me the pull request's address, or what stopped it. Ask me when you can't tell what I mean.";
const OFFER_EVERY_MS: u32 = 5000;
const OFFER_TRIES: u32 = 720;
const MERGING: &str = "Mozaic now ships a newer {name} than the one this copy last took in; it's on the `shipped` branch. Merge it into this copy: run `git merge shipped`, resolve any conflicts so my changes still do what they did (ask me when you can't tell), run `mozaic test`, and commit the merge.";

#[derive(Clone)]
pub struct Tools {
    mozaic: String,
    config: String,
    cache: String,
    sdk: String,
}

impl Tools {
    pub fn from_env() -> Option<Self> {
        let bin = std::env::var("MOZAIC_BIN").ok()?;
        Some(Tools {
            mozaic: format!("{bin}/mozaic"),
            config: std::env::var("MOZAIC_CONFIG_DIR").ok()?,
            cache: std::env::var("MOZAIC_CACHE_DIR").ok()?,
            sdk: std::env::var("MOZAIC_SDK").ok()?,
        })
    }

    fn command(&self, program: &str, args: &[&str]) -> Command {
        let mut command = Command::new(program, args, "/");
        command.env = vec![
            ("MOZAIC_CONFIG_DIR".to_owned(), self.config.clone()),
            ("MOZAIC_CACHE_DIR".to_owned(), self.cache.clone()),
            ("MOZAIC_SDK".to_owned(), self.sdk.clone()),
        ];
        command
    }

    pub fn cli(&self, args: &[&str]) -> Command {
        let script = ["-c", "\"$0\" \"$@\" 2>&1", &self.mozaic];
        self.command("/bin/sh", &[&script[..], args].concat())
    }

    fn ext(&self, command: &str, name: &str) -> Command {
        self.cli(&["ext", command, name])
    }

    pub fn folder(&self, name: &str) -> String {
        format!("{}/extensions/{name}", self.config)
    }

    pub fn sdk(&self) -> &str {
        &self.sdk
    }
}

pub fn named(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

#[derive(Clone, Default)]
pub struct Watching(Rc<RefCell<HashMap<String, Process>>>);

impl Watching {
    pub fn start(&self, tools: &Tools, folder: &str) {
        let watch = tools.command(&tools.mozaic, &["build", "--watch", "--json", folder]);
        let process = Process::start(&watch);
        if let Some(old) = self.0.borrow_mut().insert(folder.to_owned(), process) {
            old.kill();
        }
        mozaic_reactor::spawn(report(
            tools.clone(),
            self.clone(),
            process,
            folder.to_owned(),
        ));
    }

    fn stop(&self, folder: &str) {
        if let Some(process) = self.0.borrow_mut().remove(folder) {
            process.kill();
        }
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Said {
    Started {},
    Finished {
        succeeded: bool,
        problems: Vec<Problem>,
        ms: u64,
    },
}

fn name_of(folder: &str) -> String {
    std::path::Path::new(folder).file_name().map_or_else(
        || folder.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

async fn patched(
    tools: &Tools,
    command: &str,
    name: &str,
) -> Result<Option<Vec<ChangedFile>>, String> {
    let output = Process::run(&tools.ext(command, name)).await;
    if !output.succeeded() {
        return Ok(None);
    }
    crate::changes::split(&output.text())
        .into_iter()
        .map(|file| {
            Ok(ChangedFile {
                path: file.path,
                patch: mozaic_reactor::content::put(PATCH, file.patch.as_bytes())?,
                added: file.added,
                removed: file.removed,
            })
        })
        .collect::<Result<Vec<_>, String>>()
        .map(Some)
}

fn pull_request_merged(yours: &YourExtension) -> bool {
    yours
        .pull_request
        .as_ref()
        .is_some_and(|seen| seen.state == PullRequestState::Merged)
}

fn final_state(yours: &YourExtension) -> bool {
    yours.pull_request.as_ref().is_some_and(|seen| {
        matches!(
            seen.state,
            PullRequestState::Merged | PullRequestState::Closed
        )
    })
}

fn shipped_notice(name: &str) -> (String, String) {
    (
        format!("Your change to {name} shipped"),
        format!(
            "Mozaic's {name} now has everything yours had, so your copy went to the Trash and Mozaic's runs again."
        ),
    )
}

async fn retired(tools: &Tools, watching: &Watching, folder: &str) -> Result<(), String> {
    let name = name_of(folder);
    let output = Process::run(&tools.ext("retire", &name)).await;
    if !output.succeeded() {
        return Ok(());
    }
    watching.stop(folder);
    let retired = CopyRetired {
        name: name.clone(),
        folder: folder.to_owned(),
    };
    mozaic_reactor::emit(STREAM, &retired, None)?;
    progress::reported(folder).await;
    let (title, detail) = shipped_notice(&name);
    mozaic_reactor::notify(&title, &detail, false);
    Ok(())
}

async fn seen_pull_request(
    tools: &Tools,
    yours: &YourExtension,
    url: &str,
) -> Result<PullRequest, String> {
    let output = Process::run(&tools.cli(&["ext", "offered", &yours.name, "--url", url])).await;
    if !output.succeeded() {
        return Err(output.tail(1));
    }
    let seen: PullRequest =
        serde_json::from_str(&output.text()).map_err(|error| format!("{error}"))?;
    if yours.pull_request.as_ref() != Some(&seen) {
        let recorded = PullRequestSeen {
            folder: yours.folder.clone(),
            pull_request: seen.clone(),
        };
        mozaic_reactor::emit(STREAM, &recorded, None)?;
        progress::reported(&yours.folder).await;
    }
    Ok(seen)
}

async fn checked_offer(
    tools: &Tools,
    watching: &Watching,
    yours: &YourExtension,
) -> Result<(), String> {
    let Some(url) = &yours.offered else {
        return Ok(());
    };
    let seen = seen_pull_request(tools, yours, url).await?;
    if seen.state == PullRequestState::Merged {
        retired(tools, watching, &yours.folder).await?;
    }
    Ok(())
}

pub async fn follow_offers(tools: Tools, watching: Watching) {
    loop {
        match mozaic_reactor::query(STREAM, &Yours {}) {
            Ok(yours) => {
                for each in yours.iter().filter(|each| !final_state(each)) {
                    if let Err(reason) = checked_offer(&tools, &watching, each).await {
                        eprintln!("checking {}'s pull request: {reason}", each.name);
                    }
                }
            }
            Err(reason) => eprintln!("listing your extensions: {reason}"),
        }
        mozaic_reactor::sleep(CHECK_EVERY_MS).await;
    }
}

fn yours_at(folder: &str) -> Result<Option<YourExtension>, String> {
    let yours = mozaic_reactor::query(STREAM, &Yours {})?;
    Ok(yours.into_iter().find(|each| each.folder == folder))
}

async fn compared(tools: &Tools, watching: &Watching, folder: &str) -> Result<(), String> {
    let name = name_of(folder);
    let Some(files) = patched(tools, "diff", &name).await? else {
        return Ok(());
    };
    let changed = ChangesSeen {
        folder: folder.to_owned(),
        files,
    };
    mozaic_reactor::emit(STREAM, &changed, None)?;
    let Some(files) = patched(tools, "shipped", &name).await? else {
        return Ok(());
    };
    let newer = ShippedSeen {
        folder: folder.to_owned(),
        files,
    };
    mozaic_reactor::emit(STREAM, &newer, None)?;
    match yours_at(folder)? {
        Some(yours) if pull_request_merged(&yours) => retired(tools, watching, folder).await,
        _ => Ok(()),
    }
}

async fn report(tools: Tools, watching: Watching, process: Process, folder: String) {
    let mut lines = Box::pin(process.lines());
    while let Some(line) = lines.next().await {
        let recorded = match serde_json::from_str::<Said>(&line) {
            Ok(Said::Started {}) => {
                let building = ExtensionBuilding {
                    folder: folder.clone(),
                };
                let emitted = mozaic_reactor::emit(STREAM, &building, None);
                progress::reported(&folder).await;
                emitted
            }
            Ok(Said::Finished {
                succeeded,
                problems,
                ms,
            }) => {
                let built = ExtensionBuilt {
                    folder: folder.clone(),
                    build: FinishedBuild {
                        succeeded,
                        problems,
                        ms: U64(ms),
                    },
                };
                let recorded = match mozaic_reactor::emit(STREAM, &built, None) {
                    Ok(()) => compared(&tools, &watching, &folder).await,
                    Err(reason) => Err(reason),
                };
                progress::reported(&folder).await;
                recorded
            }
            Err(_) => {
                eprintln!("mozaic build said: {line}");
                Ok(())
            }
        };
        if let Err(reason) = recorded {
            eprintln!("couldn't record a build of {folder}: {reason}");
        }
    }
}

#[derive(Clone)]
pub enum Making {
    Copy,
    New { template: Option<String> },
}

pub fn answer<R>(id: &str, result: Result<String, String>)
where
    R: Request,
    R::Reply: From<Result<String, String>>,
{
    if let Err(reason) = mozaic_reactor::reply::<R>(id, &R::Reply::from(result)) {
        eprintln!("couldn't answer {id}: {reason}");
    }
}

pub async fn make<R>(tools: Tools, name: String, id: String, watching: Watching, making: Making)
where
    R: Request,
    R::Reply: From<Result<String, String>>,
{
    answer::<R>(&id, made(&tools, &name, &id, &watching, making).await);
}

pub async fn made(
    tools: &Tools,
    name: &str,
    id: &str,
    watching: &Watching,
    making: Making,
) -> Result<String, String> {
    let command = match &making {
        Making::Copy => tools.ext("customize", name),
        Making::New {
            template: Some(template),
        } => tools.cli(&["ext", "new", name, "--template", template]),
        Making::New { template: None } => tools.ext("new", name),
    };
    let output = Process::run(&command).await;
    if !output.succeeded() {
        return Err(output.tail(1));
    }
    let folder = tools.folder(name);
    let (named, recorded) = (name.to_owned(), folder.clone());
    match making {
        Making::Copy => {
            let customized = Customized {
                name: named,
                folder: recorded,
            };
            mozaic_reactor::emit(STREAM, &customized, Some(id))?;
        }
        Making::New { .. } => {
            let made = ExtensionMade {
                name: named,
                folder: recorded,
            };
            mozaic_reactor::emit(STREAM, &made, Some(id))?;
        }
    }
    progress::reported(&folder).await;
    watching.start(tools, &folder);
    if let Err(reason) = shown(&folder).await {
        eprintln!("couldn't show {name} in Extensions: {reason}");
    }
    let template = workspace(name, &folder);
    match mozaic_reactor::request(WORKSPACES, &OpenTemplate { template }).await? {
        OpenTemplateReply::Ok { .. } => Ok(folder),
        OpenTemplateReply::Err { value } => Err(value),
    }
}

pub fn package_in(wit: &str) -> Option<String> {
    let line = wit
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("package "))?;
    let named = line.strip_prefix("package ")?.trim_end_matches(';');
    Some(named.split('@').next()?.trim().to_owned())
}

fn package_of(folder: &str) -> Result<String, String> {
    let wit = Path::new(folder).join("wit");
    let listed = std::fs::read_dir(&wit).map_err(|error| format!("{}: {error}", wit.display()))?;
    listed
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "wit"))
        .find_map(|path| package_in(&std::fs::read_to_string(path).ok()?))
        .ok_or_else(|| format!("{} names no package", wit.display()))
}

async fn shown(folder: &str) -> Result<(), String> {
    let pkg = Some(package_of(folder)?);
    match mozaic_reactor::request(CATALOG, &Show { pkg }).await? {
        ShowReply::Ok { .. } => Ok(()),
        ShowReply::Err { value } => Err(value),
    }
}

pub async fn test(tools: Tools, name: String, id: String) {
    answer::<RunTests>(&id, tested(&tools, &name, &id).await);
}

async fn tested(tools: &Tools, name: &str, id: &str) -> Result<String, String> {
    let folder = tools.folder(name);
    let output = Process::run(&tools.cli(&["test", &folder])).await;
    let summary = output
        .lines
        .iter()
        .rev()
        .find(|line| line.starts_with("test result:"))
        .cloned()
        .unwrap_or_else(|| output.tail(1));
    let run = TestRun {
        passed: output.succeeded(),
        summary: summary.clone(),
    };
    mozaic_reactor::emit(
        STREAM,
        &ExtensionTested {
            folder: folder.clone(),
            run,
        },
        Some(id),
    )?;
    progress::reported(&folder).await;
    Ok(summary)
}

pub async fn offer(tools: Tools, name: String, id: String) {
    answer::<OfferUpstream>(&id, offered(&tools, &name).await);
}

pub fn upstream(mut command: Command) -> Result<Command, String> {
    let settings: Settings = mozaic_reactor::settings()?;
    let upstream = settings.upstream.trim();
    if !upstream.is_empty() {
        command
            .env
            .push(("MOZAIC_UPSTREAM".to_owned(), upstream.to_owned()));
    }
    Ok(command)
}

fn offering(name: &str, review: &str) -> String {
    OFFERING.replace("{name}", name).replace("{review}", review)
}

async fn offered(tools: &Tools, name: &str) -> Result<String, String> {
    let folder = tools.folder(name);
    let before = yours_at(&folder)?.and_then(|yours| yours.offered);
    let terminal = started_terminal(name, &folder).await?;
    let review = format!("{folder}/.git/mozaic-review.md");
    prompted(&terminal, &folder, offering(name, &review)).await?;
    mozaic_reactor::spawn(offer_followed(tools.clone(), name.to_owned(), before));
    Ok(format!(
        "Asked your agent to review your {name} change and offer it, in the terminal in your copy's folder"
    ))
}

async fn offer_recorded(tools: &Tools, name: &str, url: &str) -> Result<(), String> {
    let folder = tools.folder(name);
    let offered = Offered {
        name: name.to_owned(),
        folder: folder.clone(),
        url: url.to_owned(),
    };
    mozaic_reactor::emit(STREAM, &offered, None)?;
    progress::reported(&folder).await;
    if let Some(yours) = yours_at(&folder)?
        && let Err(reason) = seen_pull_request(tools, &yours, url).await
    {
        eprintln!("checking {name}'s new pull request: {reason}");
    }
    Ok(())
}

async fn offered_url(tools: &Tools, name: &str) -> Option<String> {
    let folder = tools.folder(name);
    let asked = tools.command("git", &["-C", &folder, "config", "--get", "mozaic.offered"]);
    let output = Process::run(&asked).await;
    output
        .succeeded()
        .then(|| output.tail(1))
        .filter(|url| !url.is_empty())
}

async fn offer_followed(tools: Tools, name: String, before: Option<String>) {
    for _ in 0..OFFER_TRIES {
        mozaic_reactor::sleep(OFFER_EVERY_MS).await;
        let Some(url) = offered_url(&tools, &name)
            .await
            .filter(|url| before.as_ref() != Some(url))
        else {
            continue;
        };
        if let Err(reason) = offer_recorded(&tools, &name, &url).await {
            eprintln!("recording {name}'s pull request: {reason}");
        }
        return;
    }
}

pub async fn reset(tools: Tools, name: String, id: String, watching: Watching) {
    answer::<Reset>(&id, put_back(&tools, &name, &id, &watching).await);
}

async fn put_back(
    tools: &Tools,
    name: &str,
    id: &str,
    watching: &Watching,
) -> Result<String, String> {
    let output = Process::run(&tools.ext("reset", name)).await;
    let said = output.tail(1);
    if !output.succeeded() {
        return Err(said);
    }
    let folder = tools.folder(name);
    watching.stop(&folder);
    let reset = CopyReset {
        name: name.to_owned(),
        folder,
    };
    mozaic_reactor::emit(STREAM, &reset, Some(id))?;
    progress::reported(&reset.folder).await;
    if let Err(reason) = closed_workspace(name, &reset.folder).await {
        eprintln!("couldn't close the workspace of {name}'s copy: {reason}");
    }
    Ok(said)
}

fn made_here(panel: &ListedPanel, folder: &str) -> bool {
    let inside = |path: &Option<String>| {
        path.as_deref()
            .is_some_and(|path| Path::new(path).starts_with(folder))
    };
    match panel.kind.as_str() {
        TERMINAL => inside(&panel.folder),
        FILE => inside(&panel.path),
        APP => true,
        _ => false,
    }
}

async fn closed_workspace(name: &str, folder: &str) -> Result<(), String> {
    let ListPanelsReply::Ok { value: listed } =
        mozaic_reactor::request(WORKSPACES, &ListPanels {}).await?
    else {
        return Ok(());
    };
    let named = workspace_name(name);
    let Some(made) = listed
        .workspaces
        .iter()
        .find(|workspace| workspace.name == named)
    else {
        return Ok(());
    };
    if !made.panels.iter().all(|panel| made_here(panel, folder)) {
        return Ok(());
    }
    for panel in &made.panels {
        let ended = match panel.kind.as_str() {
            TERMINAL => mozaic_reactor::request(&panel.panel, &Close {})
                .await
                .map(drop),
            FILE => mozaic_reactor::request(&panel.panel, &CloseFile {})
                .await
                .map(drop),
            _ => Ok(()),
        };
        if let Err(reason) = ended {
            eprintln!("couldn't close {}: {reason}", panel.panel);
        }
    }
    let workspaces = mozaic_reactor::query(WORKSPACES, &Workspaces {})?;
    let Some(workspace) = workspaces
        .into_iter()
        .find(|workspace| workspace.name == named)
    else {
        return Ok(());
    };
    let closing = CloseWorkspace {
        workspace: workspace.workspace,
    };
    match mozaic_reactor::request(WORKSPACES, &closing).await? {
        CloseWorkspaceReply::Ok { .. } => Ok(()),
        CloseWorkspaceReply::Err { value } => Err(value),
    }
}

fn same_folder(one: &str, other: &str) -> bool {
    let real = |folder: &str| std::fs::canonicalize(folder).ok();
    one == other || real(one).is_some_and(|real_one| Some(real_one) == real(other))
}

fn workspace_name(name: &str) -> String {
    if name == WINDOW {
        subject(name)
    } else {
        format!("Extension: {name}")
    }
}

enum Found {
    Terminal(String),
    Workspace,
    Nothing,
}

fn found(listed: AllPanels, name: &str, folder: &str) -> Found {
    let terminal = listed
        .workspaces
        .iter()
        .flat_map(|workspace| &workspace.panels)
        .find(|panel| {
            panel.kind == TERMINAL
                && panel
                    .folder
                    .as_deref()
                    .is_some_and(|its| same_folder(its, folder))
        });
    match terminal {
        Some(panel) => Found::Terminal(panel.panel.clone()),
        None if listed
            .workspaces
            .iter()
            .any(|workspace| workspace.name == workspace_name(name)) =>
        {
            Found::Workspace
        }
        None => Found::Nothing,
    }
}

async fn looked(name: &str, folder: &str) -> Result<Found, String> {
    match mozaic_reactor::request(WORKSPACES, &ListPanels {}).await? {
        ListPanelsReply::Ok { value } => Ok(found(value, name, folder)),
        ListPanelsReply::Err { value } => Err(value),
    }
}

pub async fn started_terminal(name: &str, folder: &str) -> Result<String, String> {
    match looked(name, folder).await? {
        Found::Terminal(terminal) => return Ok(terminal),
        Found::Workspace => {
            return Err(format!(
                "Open a terminal in {folder} in your {} workspace, then try again",
                workspace_name(name)
            ));
        }
        Found::Nothing => {}
    }
    let template = workspace(name, folder);
    if let OpenTemplateReply::Err { value } =
        mozaic_reactor::request(WORKSPACES, &OpenTemplate { template }).await?
    {
        return Err(value);
    }
    waited_terminal(name, folder).await
}

pub async fn waited_terminal(name: &str, folder: &str) -> Result<String, String> {
    for _ in 0..STARTING_TRIES {
        mozaic_reactor::sleep(STARTING_MS).await;
        if let Found::Terminal(terminal) = looked(name, folder).await? {
            return Ok(terminal);
        }
    }
    Err(format!(
        "Opened {name}'s workspace, but its terminal hasn't started yet; try again once it has"
    ))
}

pub async fn merge(tools: Tools, name: String, id: String) {
    answer::<Merge>(&id, merged(&tools, &name).await);
}

pub async fn prompted(terminal: &str, folder: &str, text: String) -> Result<(), String> {
    let prompt = Prompt {
        text,
        cwd: folder.to_owned(),
        attachment: None,
        excerpts: Vec::new(),
    };
    match mozaic_reactor::request(terminal, &prompt).await? {
        PromptReply::Ok { .. } => Ok(()),
        PromptReply::Err { value } => Err(value),
    }
}

async fn merged(tools: &Tools, name: &str) -> Result<String, String> {
    let folder = tools.folder(name);
    let terminal = started_terminal(name, &folder).await?;
    prompted(&terminal, &folder, MERGING.replace("{name}", name)).await?;
    Ok(format!(
        "Asked your agent to merge Mozaic's {name}, in the terminal in your copy's folder"
    ))
}

pub async fn change(tools: Tools, name: String, id: String) {
    answer::<ChangeCopy>(&id, changed(&tools, &name).await);
}

async fn changed(tools: &Tools, name: &str) -> Result<String, String> {
    let folder = tools.folder(name);
    yours_at(&folder)?.ok_or_else(|| format!("{name} isn't one of your extensions"))?;
    let named = workspace_name(name);
    let workspaces = mozaic_reactor::query(WORKSPACES, &Workspaces {})?;
    match workspaces
        .into_iter()
        .find(|workspace| workspace.name == named)
    {
        Some(workspace) => {
            let opening = OpenWorkspace {
                workspace: workspace.workspace,
            };
            match mozaic_reactor::request(WORKSPACES, &opening).await? {
                OpenWorkspaceReply::Ok { .. } => {}
                OpenWorkspaceReply::Err { value } => return Err(value),
            }
        }
        None => {
            let template = workspace(name, &folder);
            if let OpenTemplateReply::Err { value } =
                mozaic_reactor::request(WORKSPACES, &OpenTemplate { template }).await?
            {
                return Err(value);
            }
        }
    }
    Ok(format!("Opened {named}, where your agent changes {name}"))
}

pub async fn change_core(tools: Tools, name: String, id: String) {
    answer::<ChangeCore>(&id, changed_in_checkout(&tools, &name).await);
}

async fn changed_in_checkout(tools: &Tools, name: &str) -> Result<String, String> {
    let settings: Settings = mozaic_reactor::settings()?;
    let home = std::env::var("HOME").unwrap_or_default();
    let checkout = checkout::core_checkout(&settings, tools.sdk(), &home, name)?
        .ok_or_else(|| {
            format!(
                "Core changes says your own copy, or Mozaic's checkout has no {name} extension to change"
            )
        })?;
    let terminal = started_terminal(name, &checkout.folder).await?;
    let prompt = checkout::changing_from_page(name, &checkout, &settings.build);
    prompted(&terminal, &checkout.folder, prompt).await?;
    Ok(format!(
        "Asked your agent to change {name} in {}, on a branch of Mozaic's checkout",
        checkout.folder
    ))
}

pub async fn fix(tools: Tools, name: String, id: String) {
    answer::<Fix>(&id, fixed(&tools, &name).await);
}

fn failure(yours: &YourExtension) -> Option<(&'static str, String)> {
    if let Some(build) = yours.last.as_ref().filter(|build| !build.succeeded) {
        return Some((
            "failed its last build",
            progress::found(build, &yours.folder).join("\n"),
        ));
    }
    let run = yours.tested.as_ref().filter(|run| !run.passed)?;
    Some(("failed its tests", run.summary.clone()))
}

async fn fixed(tools: &Tools, name: &str) -> Result<String, String> {
    let folder = tools.folder(name);
    let yours = yours_at(&folder)?.ok_or_else(|| format!("{name} isn't one of your extensions"))?;
    let (what, said) = failure(&yours).ok_or_else(|| {
        format!("{name}'s last build and tests passed, so there's nothing to fix")
    })?;
    let terminal = started_terminal(name, &folder).await?;
    let text = FIXING
        .replace("{name}", name)
        .replace("{what}", what)
        .replace("{said}", &said);
    prompted(&terminal, &folder, text).await?;
    Ok(format!(
        "Asked your agent to fix {name}, in the terminal in its folder"
    ))
}

fn workspace(name: &str, folder: &str) -> Template {
    let panel = |id: &str, kind: &str| TemplatePanel {
        id: id.to_owned(),
        kind: kind.to_owned(),
        cwd: None,
        run: None,
        path: None,
        view: None,
    };
    let guide = format!("{folder}/AGENTS.md");
    let guided = Path::new(&guide).is_file().then(|| TemplatePanel {
        path: Some(guide),
        view: Some("read".to_owned()),
        ..panel("guide", FILE)
    });
    let terminal = TemplatePanel {
        cwd: Some(folder.to_owned()),
        ..panel("terminal", TERMINAL)
    };
    Template {
        name: workspace_name(name),
        glyph: None,
        color: None,
        panels: [Some(terminal), guided].into_iter().flatten().collect(),
        groups: Vec::new(),
        places: Vec::new(),
        collapsed: Vec::new(),
        collapsed_groups: Vec::new(),
        view: None,
    }
}

#[cfg(test)]
mod tests {
    use mozaic_workspace::{ListedPanel, ListedWorkspace};

    use super::*;

    #[test]
    fn once_mozaic_ships_your_change_the_notice_says_whose_git_runs_again() {
        assert_eq!(
            shipped_notice("git"),
            (
                "Your change to git shipped".to_owned(),
                "Mozaic's git now has everything yours had, so your copy went to the Trash and Mozaic's runs again.".to_owned()
            )
        );
    }

    #[test]
    fn claude_reviews_the_change_and_offers_it_with_the_review_it_wrote() {
        let asked = offering("git", "/yours/git/.git/mozaic-review.md");
        assert!(asked.contains("read `mozaic ext diff git`"));
        assert!(asked.contains("write the review to `/yours/git/.git/mozaic-review.md`"));
        assert!(
            asked.contains("run `mozaic ext offer git --review /yours/git/.git/mozaic-review.md`")
        );
        for checked in [
            "Correctness",
            "No code comments",
            "Shared types",
            "Visible design choices",
        ] {
            assert!(asked.contains(checked), "{checked}");
        }
        assert!(!asked.contains("{"));
    }

    #[test]
    fn a_resets_workspace_closes_only_when_it_holds_what_customize_put_there() {
        let panel = |kind: &str, folder: Option<&str>, path: Option<&str>| ListedPanel {
            panel: "p".to_owned(),
            kind: kind.to_owned(),
            folder: folder.map(str::to_owned),
            running: false,
            path: path.map(str::to_owned),
            yours: false,
        };
        let copy = "/yours/git";
        assert!(made_here(
            &panel(TERMINAL, Some("/yours/git/src"), None),
            copy
        ));
        assert!(made_here(
            &panel(FILE, None, Some("/yours/git/AGENTS.md")),
            copy
        ));
        assert!(made_here(&panel(APP, None, None), copy));
        assert!(!made_here(
            &panel(TERMINAL, Some("/source/app"), None),
            copy
        ));
        assert!(!made_here(
            &panel(TERMINAL, Some("/yours/github"), None),
            copy
        ));
        assert!(!made_here(&panel("me:notes", None, None), copy));
    }

    #[test]
    fn the_status_mozaic_ext_offered_prints_reads_as_a_pull_request() {
        let printed = r#"{"url":"https://github.com/autumn-air/mozaic/pull/7","title":"Show the stash count","state":"merged","review":"changesRequested"}"#;
        let seen: PullRequest = serde_json::from_str(printed).unwrap();
        assert_eq!(seen.state, PullRequestState::Merged);
        assert_eq!(seen.title, "Show the stash count");
    }

    #[test]
    fn only_a_plain_folder_name_can_be_customized() {
        assert!(named("git"));
        assert!(named("my-thing_2"));
        assert!(!named(""));
        assert!(!named("../git"));
        assert!(!named("git; rm"));
    }

    type Listed<'a> = (&'a str, &'a str, Option<&'a str>);

    fn listed(workspaces: Vec<(&str, Vec<Listed>)>) -> AllPanels {
        AllPanels {
            you: "mozaic:workspace".to_owned(),
            workspaces: workspaces
                .into_iter()
                .map(|(name, panels)| ListedWorkspace {
                    name: name.to_owned(),
                    open: false,
                    panels: panels
                        .into_iter()
                        .map(|(panel, kind, folder)| ListedPanel {
                            panel: panel.to_owned(),
                            kind: kind.to_owned(),
                            folder: folder.map(str::to_owned),
                            running: false,
                            path: None,
                            yours: false,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn merging_goes_to_a_terminal_in_the_copys_folder_wherever_it_is() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let real = dir.display().to_string();
        let terminal = |folder| ("panel:1", TERMINAL, Some(folder));
        let elsewhere = listed(vec![("Main", vec![terminal(real.as_str())])]);
        assert!(matches!(
            found(elsewhere, "git", &format!("{real}/git")),
            Found::Nothing
        ));
        let linked = std::env::temp_dir().join("mozaic-linked-tmp");
        drop(std::fs::remove_file(&linked));
        std::os::unix::fs::symlink(&dir, &linked).unwrap();
        let through_link = linked.display().to_string();
        let here = listed(vec![("Main", vec![terminal(through_link.as_str())])]);
        assert!(matches!(found(here, "git", &real), Found::Terminal(panel) if panel == "panel:1"));
        drop(std::fs::remove_file(&linked));
        let without_one = listed(vec![(
            "Extension: git",
            vec![("app:builder", "mozaic:app", None)],
        )]);
        assert!(matches!(found(without_one, "git", &real), Found::Workspace));
    }

    #[test]
    fn an_extensions_package_is_read_from_its_wit_without_its_version() {
        assert_eq!(
            package_in("/// Your pull requests.\npackage me:pr-watch@0.1.0;\n\ninterface facts {}")
                .as_deref(),
            Some("me:pr-watch")
        );
        assert_eq!(
            package_in("package mozaic:git;").as_deref(),
            Some("mozaic:git")
        );
        assert_eq!(package_in("interface facts {}"), None);
    }

    #[test]
    fn an_extensions_workspace_has_a_terminal_in_its_folder_and_its_guide_only() {
        let folder = std::env::temp_dir().join("mozaic-guided-git");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("AGENTS.md"), "# git").unwrap();
        let folder = folder.to_str().unwrap();
        let template = workspace("git", folder);
        assert_eq!(template.name, "Extension: git");
        assert_eq!(template.panels[0].cwd.as_deref(), Some(folder));
        assert_eq!(template.panels[1].path, Some(format!("{folder}/AGENTS.md")));
        assert_eq!(template.panels.len(), 2);
        let unguided = workspace("git", "/checkout/extensions/git");
        let kinds: Vec<&str> = unguided
            .panels
            .iter()
            .map(|panel| panel.id.as_str())
            .collect();
        assert_eq!(kinds, ["terminal"]);
    }
}
