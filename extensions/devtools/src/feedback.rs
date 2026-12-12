use std::path::Path;

use mozaic_catalog::{Extension, Installed};
use mozaic_quote::fenced;
use mozaic_reactor::{Process, Showing};
use mozaic_terminal::{CommandOutput, CommandOutputReply};
use mozaic_ui::{Here, Selection};
use mozaic_wit_json::U64;
use mozaic_workspace::{ListPanels, ListPanelsReply, Workspace, Workspaces};

use crate::checkout;
use crate::customizing::{self, Making, Tools, Watching};
use crate::mozaic_devtools::{
    ChangeWithClaude, ClaudeTerminal, FeedbackAbout, FeedbackOpened, FeedbackSent, PreviewFeedback,
    SendFeedback, Settings,
};
use crate::names::{WINDOW, folder_name, in_browser, in_workspace, issue_number, subject};

const CATALOG: &str = mozaic_catalog::PACKAGE;
const TERMINAL: &str = mozaic_terminal::PACKAGE;
const WORKSPACES: &str = mozaic_workspace::PACKAGE;
const PANEL: &str = "feedback";
const FROM_A_COMMAND: &str = "From a command in the terminal:";
const CHANGING: &str = "I'd like a change to Mozaic's {name} extension, and {sent}:\n\n{text}\n\nMake it in {copy}: change what's needed, run `mozaic test`, and commit with a message that says what changed. Mozaic rebuilds and loads the copy each time a file changes, so tell me how to try it. Ask me when you can't tell what I mean.";
const THIS_COPY: &str = "this copy of {name}";
const COPY_AT: &str = "my copy of {name} at `{folder}`, working in that folder";
const NOT_RUNNING: &str =
    "Claude isn't running in that terminal anymore: pick another, or its workspace";

fn name_of(extension: &Extension) -> String {
    folder_name(&extension.folder)
}

pub fn names(installed: &[Extension]) -> Vec<String> {
    let mut names: Vec<String> = installed.iter().map(name_of).collect();
    names.sort();
    names.dedup();
    names
}

fn front(here: Option<&Here>) -> Option<&mozaic_ui::NearbyPanel> {
    here?.panels.iter().find(|panel| panel.front)
}

pub fn about_kind(kind: Option<&str>, installed: &[Extension]) -> String {
    kind.map(|kind| kind.split('/').next().unwrap_or(kind))
        .and_then(|package| installed.iter().find(|extension| extension.pkg == package))
        .map_or_else(|| WINDOW.to_owned(), name_of)
}

pub fn about_here(here: Option<&Here>, installed: &[Extension]) -> String {
    about_kind(front(here).map(|panel| panel.kind.as_str()), installed)
}

fn installed() -> Result<Vec<Extension>, String> {
    mozaic_reactor::query(CATALOG, &Installed {})
}

fn terminal_name(cwd: &str, home: &str) -> String {
    if !home.is_empty() && cwd == home {
        return "~".to_owned();
    }
    folder_name(cwd)
}

pub struct Running {
    pub terminal: ClaudeTerminal,
    pub cwd: String,
}

pub fn running_claudes(
    workspaces: &[Workspace],
    claude_cwd: impl Fn(&str) -> Option<String>,
    home: &str,
) -> Vec<Running> {
    let mut running: Vec<Running> = Vec::new();
    for workspace in workspaces {
        for panel in workspace
            .panels
            .iter()
            .filter(|panel| panel.kind == TERMINAL)
        {
            if running
                .iter()
                .any(|each| each.terminal.terminal == panel.panel)
            {
                continue;
            }
            let Some(cwd) = claude_cwd(&panel.panel) else {
                continue;
            };
            running.push(Running {
                terminal: ClaudeTerminal {
                    terminal: panel.panel.clone(),
                    name: terminal_name(&cwd, home),
                    workspace: workspace.name.clone(),
                },
                cwd,
            });
        }
    }
    running
}

fn claude_cwd(terminal: &str) -> Option<String> {
    mozaic_reactor::query(terminal, &mozaic_agent::CurrentSession {})
        .ok()
        .flatten()
        .filter(|session| session.ended.is_none())?;
    mozaic_reactor::query(terminal, &mozaic_terminal::CurrentSession {})
        .ok()
        .flatten()
        .map(|session| session.cwd)
}

fn home() -> String {
    std::env::var("HOME").unwrap_or_default()
}

fn claudes() -> Vec<Running> {
    let workspaces = mozaic_reactor::query(WORKSPACES, &Workspaces {}).unwrap_or_default();
    running_claudes(&workspaces, claude_cwd, &home())
}

fn running_in(terminal: &str) -> Result<Running, String> {
    claudes()
        .into_iter()
        .find(|running| running.terminal.terminal == terminal)
        .ok_or_else(|| NOT_RUNNING.to_owned())
}

fn show(about: &str, context: Option<&str>, beside: Option<String>) -> Result<(), String> {
    let showing = Showing {
        key: Some(PANEL.to_owned()),
        beside,
        line: None,
    };
    let args = serde_json::json!({ "about": about, "context": context });
    mozaic_reactor::show_panel(Some(PANEL), &args, showing)
}

pub fn open(here: Option<&Here>) -> Result<(), String> {
    show(&about_here(here, &installed()?), None, None)
}

pub fn start(
    stream: &str,
    id: &str,
    about: Option<String>,
    here: Option<&Here>,
    context: Option<String>,
) -> Result<(), String> {
    let installed = installed()?;
    let opened = FeedbackOpened {
        about: about.unwrap_or_else(|| about_here(here, &installed)),
        extensions: names(&installed),
        context: context.filter(|context| !context.trim().is_empty()),
        terminals: claudes()
            .into_iter()
            .map(|running| running.terminal)
            .collect(),
    };
    mozaic_reactor::emit(stream, &opened, Some(id))
}

pub enum Context {
    Quoted(Option<String>),
    Command(U64),
}

pub fn context_of(selection: &Selection) -> Context {
    let command = selection
        .entry
        .as_deref()
        .filter(|_| selection.about.as_deref() == Some(TERMINAL))
        .and_then(|entry| entry.parse().ok());
    match command {
        Some(command) => Context::Command(U64(command)),
        None => Context::Quoted(mozaic_quote::quoted(selection)),
    }
}

pub fn from_command(output: &str) -> String {
    format!("{FROM_A_COMMAND}\n{}", fenced(output))
}

async fn command_output(panel: &str, command: U64) -> Result<String, String> {
    let asked = CommandOutput {
        command: Some(command),
    };
    match mozaic_reactor::request(panel, &asked).await? {
        CommandOutputReply::Ok { value } => Ok(value),
        CommandOutputReply::Err { value } => Err(value),
    }
}

async fn kind_of(panel: &str) -> Option<String> {
    let ListPanelsReply::Ok { value } = mozaic_reactor::request(WORKSPACES, &ListPanels {})
        .await
        .ok()?
    else {
        return None;
    };
    value
        .workspaces
        .into_iter()
        .flat_map(|workspace| workspace.panels)
        .find(|listed| listed.panel == panel)
        .map(|listed| listed.kind)
}

async fn shown_about(selection: Selection) -> Result<String, String> {
    let context = match context_of(&selection) {
        Context::Quoted(quoted) => quoted,
        Context::Command(command) => match command_output(&selection.panel, command).await {
            Ok(output) => Some(from_command(&output)),
            Err(reason) => {
                eprintln!("couldn't read the command's output: {reason}");
                mozaic_quote::quoted(&selection)
            }
        },
    };
    let kind = match selection.about {
        Some(about) => Some(about),
        None => kind_of(&selection.panel).await,
    };
    show(
        &about_kind(kind.as_deref(), &installed()?),
        context.as_deref(),
        Some(selection.panel),
    )?;
    Ok(String::new())
}

pub async fn about(id: String, payload: FeedbackAbout) {
    customizing::answer::<FeedbackAbout>(&id, shown_about(payload.selection).await);
}

fn given(context: Option<&str>) -> Option<&str> {
    context.filter(|context| !context.trim().is_empty())
}

pub fn issue_text(text: &str, context: Option<&str>) -> String {
    match given(context) {
        Some(context) => format!("{}\n\n---\n\n{context}", text.trim_end()),
        None => text.to_owned(),
    }
}

fn asked(text: &str, context: Option<&str>) -> String {
    match given(context) {
        Some(context) => format!("{}\n\n{context}", quoted(text)),
        None => quoted(text),
    }
}

pub fn title(text: &str) -> String {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
        .to_owned()
}

pub fn sent_as(url: &str) -> String {
    if in_browser(url) {
        "I'm sending it as an issue from my browser".to_owned()
    } else {
        format!("I sent it as {url}")
    }
}

pub fn changing(name: &str, url: &str, asked: &str, folder: Option<&str>) -> String {
    let copy = match folder {
        Some(folder) => COPY_AT.replace("{folder}", folder),
        None => THIS_COPY.to_owned(),
    };
    CHANGING
        .replace("{copy}", &copy)
        .replace("{name}", name)
        .replace("{sent}", &sent_as(url))
        .replace("{text}", asked)
}

pub fn answered(
    name: &str,
    url: &str,
    picked: Option<&ClaudeTerminal>,
    in_checkout: Option<&str>,
) -> String {
    let said = if in_browser(url) {
        "Opened the issue in your browser".to_owned()
    } else {
        format!("Sent as #{}", issue_number(url))
    };
    let who = picked.map_or_else(
        || "Claude".to_owned(),
        |terminal| format!("Claude in {}", in_workspace(terminal)),
    );
    let place = match (in_checkout, picked) {
        (Some(folder), _) => format!("in {folder}, on a branch of Mozaic's checkout"),
        (None, Some(_)) => "in your copy".to_owned(),
        (None, None) => format!("in the Extension: {name} workspace"),
    };
    format!(
        "{said}, and asked {who} to change {} {place}",
        subject(name)
    )
}

pub fn quoted(text: &str) -> String {
    let lines: Vec<String> = text
        .trim()
        .lines()
        .map(|line| format!("> {line}").trim_end().to_owned())
        .collect();
    lines.join("\n")
}

fn issue_args<'a>(text: &'a str, about: &'a str) -> Vec<&'a str> {
    vec!["feedback", text, "--about", about]
}

pub async fn preview(tools: Tools, id: String, payload: PreviewFeedback) {
    let PreviewFeedback {
        text,
        about,
        context,
        ..
    } = payload;
    let issue = issue_text(&text, context.as_deref());
    let mut args = issue_args(&issue, &about);
    args.push("--preview");
    let output = Process::run(&tools.cli(&args)).await;
    let said = output.text();
    let result = if output.succeeded() {
        Ok(said.trim_end().to_owned())
    } else {
        Err(output.tail(1))
    };
    customizing::answer::<PreviewFeedback>(&id, result);
}

async fn sent(tools: &Tools, text: &str, about: &str, changing: bool) -> Result<String, String> {
    let mut args = issue_args(text, about);
    if changing {
        args.push("--changing");
    }
    let output = Process::run(&customizing::upstream(tools.cli(&args))?).await;
    let said = output.tail(1);
    if output.succeeded() {
        Ok(said)
    } else {
        Err(said)
    }
}

pub async fn send(tools: Tools, stream: String, id: String, payload: SendFeedback) {
    let SendFeedback {
        text,
        about,
        context,
        ..
    } = payload;
    let result = async {
        let url = sent(
            &tools,
            &issue_text(&text, context.as_deref()),
            &about,
            false,
        )
        .await?;
        let sent = FeedbackSent {
            url: url.clone(),
            title: title(&text),
            changing: None,
            terminal: None,
            picked: None,
            in_checkout: None,
        };
        mozaic_reactor::emit(&stream, &sent, Some(&id))?;
        Ok(url)
    }
    .await;
    customizing::answer::<SendFeedback>(&id, result);
}

pub async fn change(
    tools: Tools,
    stream: String,
    id: String,
    watching: Watching,
    payload: ChangeWithClaude,
) {
    let result = changed(&tools, &stream, &id, &watching, payload).await;
    customizing::answer::<ChangeWithClaude>(&id, result);
}

async fn changed(
    tools: &Tools,
    stream: &str,
    id: &str,
    watching: &Watching,
    payload: ChangeWithClaude,
) -> Result<String, String> {
    let ChangeWithClaude {
        text,
        about: name,
        context,
        terminal,
    } = payload;
    if title(&text).is_empty() {
        return Err("Say what you'd like first".to_owned());
    }
    let picked = match terminal.as_deref().filter(|terminal| !terminal.is_empty()) {
        Some(terminal) => Some(running_in(terminal)?),
        None => None,
    };
    let settings: Settings = mozaic_reactor::settings()?;
    let checkout = if name == WINDOW {
        Some(checkout::window_checkout(&settings, tools.sdk(), &home())?)
    } else {
        checkout::core_checkout(&settings, tools.sdk(), &home(), &name)?
    };
    let folder = checkout
        .as_ref()
        .map_or_else(|| tools.folder(&name), |checkout| checkout.folder.clone());
    let making = checkout.is_none() && !Path::new(&folder).join(".git").is_dir();
    if making {
        customizing::made(tools, &name, id, watching, Making::Copy).await?;
    }
    let (terminal, cwd) = match &picked {
        Some(running) => (running.terminal.terminal.clone(), running.cwd.clone()),
        None if making => (
            customizing::waited_terminal(&name, &folder).await?,
            folder.clone(),
        ),
        None => (
            customizing::started_terminal(&name, &folder).await?,
            folder.clone(),
        ),
    };
    let issue = issue_text(&text, context.as_deref());
    let url = sent(tools, &issue, &name, checkout.is_none()).await?;
    let sent = FeedbackSent {
        url: url.clone(),
        title: title(&text),
        changing: Some(name.clone()),
        terminal: Some(terminal.clone()),
        picked: picked.as_ref().map(|running| running.terminal.clone()),
        in_checkout: checkout.as_ref().map(|checkout| checkout.folder.clone()),
    };
    mozaic_reactor::emit(stream, &sent, Some(id))?;
    let asked = asked(&text, context.as_deref());
    let prompt = match &checkout {
        Some(checkout) => checkout::changing(&name, &url, &asked, checkout, &settings.build),
        None => changing(
            &name,
            &url,
            &asked,
            picked.is_some().then_some(folder.as_str()),
        ),
    };
    customizing::prompted(&terminal, &cwd, prompt).await?;
    Ok(answered(
        &name,
        &url,
        picked.as_ref().map(|running| &running.terminal),
        sent.in_checkout.as_deref(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mozaic_ui::NearbyPanel;

    fn extension(pkg: &str, folder: &str) -> Extension {
        serde_json::from_value(serde_json::json!({
            "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
            "replacesShipped": false, "folder": folder, "reactor": true, "facts": [],
            "requests": [], "queries": [], "hears": [], "settings": false, "apps": [],
            "scratches": [], "tools": [], "uses": []
        }))
        .unwrap()
    }

    fn here(kind: &str) -> Here {
        Here {
            workspace: None,
            panels: vec![
                NearbyPanel {
                    panel: "p1".to_owned(),
                    kind: "mozaic:file".to_owned(),
                    title: "notes.md".to_owned(),
                    folder: None,
                    front: false,
                },
                NearbyPanel {
                    panel: "p2".to_owned(),
                    kind: kind.to_owned(),
                    title: "home".to_owned(),
                    folder: None,
                    front: true,
                },
            ],
            chosen: None,
            home: "/Users/me".to_owned(),
            folders: None,
        }
    }

    #[test]
    fn feedback_is_about_the_extension_of_the_panel_in_front_or_else_the_window() {
        let installed = [
            extension("mozaic:terminal", "/sdk/target/extensions/terminal"),
            extension("mozaic:git", "/Users/me/.config/mozaic/extensions/git"),
            extension("mozaic:devtools", "/sdk/target/extensions/devtools"),
        ];
        assert_eq!(
            about_here(Some(&here("mozaic:terminal")), &installed),
            "terminal"
        );
        assert_eq!(
            about_here(Some(&here("mozaic:devtools/feedback")), &installed),
            "devtools"
        );
        assert_eq!(about_here(Some(&here("me:gone")), &installed), "window");
        assert_eq!(about_here(None, &installed), "window");
        assert_eq!(names(&installed), ["devtools", "git", "terminal"]);
    }

    fn selection(text: &str) -> Selection {
        Selection {
            panel: "terminal:1".to_owned(),
            path: None,
            first_line: None,
            last_line: None,
            text: text.to_owned(),
            url: None,
            title: None,
            entry: None,
            about: None,
            key: None,
            picture: None,
        }
    }

    fn quoted_as(selection: &Selection) -> Option<String> {
        match context_of(selection) {
            Context::Quoted(quoted) => quoted,
            Context::Command(command) => panic!("asks the terminal for command {}", command.0),
        }
    }

    #[test]
    fn what_you_right_clicked_is_quoted_as_claude_gets_it() {
        assert_eq!(
            quoted_as(&selection("hello")).as_deref(),
            Some("From the text I selected:\n```\nhello\n```")
        );
        let turn = Selection {
            entry: Some("4".to_owned()),
            title: Some("why does it fail?".to_owned()),
            about: Some("mozaic:agent".to_owned()),
            key: None,
            ..selection("")
        };
        assert_eq!(
            quoted_as(&turn).as_deref(),
            Some("I'm looking at “why does it fail?”.")
        );
        let bare = Selection {
            about: Some("mozaic:git".to_owned()),
            key: None,
            ..selection("")
        };
        assert_eq!(quoted_as(&bare), None);
    }

    #[test]
    fn a_command_block_is_quoted_from_the_terminals_output() {
        let command = Selection {
            entry: Some("17".to_owned()),
            title: Some("npm test".to_owned()),
            about: Some("mozaic:terminal".to_owned()),
            key: None,
            ..selection("")
        };
        assert!(matches!(context_of(&command), Context::Command(U64(17))));
        assert_eq!(
            from_command("$ npm test\nexit 1 after 2.1s, 4 lines\n\nnope"),
            "From a command in the terminal:\n```\n$ npm test\nexit 1 after 2.1s, 4 lines\n\nnope\n```"
        );
    }

    #[test]
    fn what_you_right_clicked_is_about_the_extension_that_drew_it() {
        let installed = [
            extension("mozaic:terminal", "/sdk/target/extensions/terminal"),
            extension("mozaic:web", "/sdk/target/extensions/web"),
        ];
        assert_eq!(about_kind(Some("mozaic:web"), &installed), "web");
        assert_eq!(
            about_kind(Some("mozaic:terminal/x"), &installed),
            "terminal"
        );
        assert_eq!(about_kind(Some("me:gone"), &installed), "window");
        assert_eq!(about_kind(None, &installed), "window");
    }

    #[test]
    fn the_context_goes_in_the_issue_below_a_rule_and_after_the_note_for_claude() {
        let context = "From `/repo/app.rs`, line 9:\n```\nx\n```";
        assert_eq!(
            issue_text("It crashes\n", Some(context)),
            format!("It crashes\n\n---\n\n{context}")
        );
        assert_eq!(issue_text("It crashes", Some(" ")), "It crashes");
        assert_eq!(issue_text("It crashes", None), "It crashes");
        assert_eq!(
            asked("It crashes", Some(context)),
            format!("> It crashes\n\n{context}")
        );
        assert_eq!(asked("It crashes", Some("")), "> It crashes");
    }

    fn workspace(name: &str, panels: &[(&str, &str)]) -> Workspace {
        Workspace {
            workspace: format!("workspace:{name}"),
            name: name.to_owned(),
            glyph: String::new(),
            color: String::new(),
            panels: panels
                .iter()
                .map(|(panel, kind)| mozaic_workspace::Panel {
                    panel: (*panel).to_owned(),
                    kind: (*kind).to_owned(),
                })
                .collect(),
            groups: Vec::new(),
            folders: Vec::new(),
        }
    }

    #[test]
    fn change_it_with_claude_offers_each_terminal_claude_is_running_in_once() {
        let workspaces = [
            workspace(
                "Main",
                &[
                    ("terminal:1", TERMINAL),
                    ("file:1", "mozaic:file"),
                    ("terminal:2", TERMINAL),
                ],
            ),
            workspace(
                "Notes",
                &[("terminal:3", TERMINAL), ("terminal:1", TERMINAL)],
            ),
        ];
        let claude_cwd = |terminal: &str| match terminal {
            "terminal:2" => None,
            "terminal:3" => Some("/Users/me".to_owned()),
            _ => Some("/Users/me/source/mozaic".to_owned()),
        };
        let running = running_claudes(&workspaces, claude_cwd, "/Users/me");
        let listed: Vec<(&str, &str, &str, &str)> = running
            .iter()
            .map(|each| {
                (
                    each.terminal.terminal.as_str(),
                    each.terminal.name.as_str(),
                    each.terminal.workspace.as_str(),
                    each.cwd.as_str(),
                )
            })
            .collect();
        assert_eq!(
            listed,
            [
                ("terminal:1", "mozaic", "Main", "/Users/me/source/mozaic"),
                ("terminal:3", "~", "Notes", "/Users/me"),
            ]
        );
    }

    #[test]
    fn claude_changes_this_copy_or_the_one_at_its_folder_when_you_picked_another_terminal() {
        let url = "https://github.com/autumn-air/mozaic/issues/42";
        assert_eq!(
            changing("git", url, "> Show ahead counts", None),
            "I'd like a change to Mozaic's git extension, and I sent it as https://github.com/autumn-air/mozaic/issues/42:\n\n> Show ahead counts\n\nMake it in this copy of git: change what's needed, run `mozaic test`, and commit with a message that says what changed. Mozaic rebuilds and loads the copy each time a file changes, so tell me how to try it. Ask me when you can't tell what I mean."
        );
        let elsewhere = changing(
            "git",
            url,
            "> Show ahead counts",
            Some("/Users/me/.config/mozaic/extensions/git"),
        );
        assert!(elsewhere.contains(
            "Make it in my copy of git at `/Users/me/.config/mozaic/extensions/git`, working in that folder: change what's needed, run `mozaic test`"
        ));
        assert!(!elsewhere.contains("this copy"));
    }

    #[test]
    fn an_issue_filed_in_the_browser_has_no_number_for_claude_to_name() {
        let url =
            "https://github.com/autumn-air/mozaic/issues/new?labels=feedback&title=Show&body=x";
        assert!(
            changing("git", url, "> Show ahead counts", None)
                .starts_with("I'd like a change to Mozaic's git extension, and I'm sending it as an issue from my browser:\n\n> Show ahead counts")
        );
        assert_eq!(
            answered("git", url, None, None),
            "Opened the issue in your browser, and asked Claude to change git in the Extension: git workspace"
        );
    }

    #[test]
    fn change_it_with_claude_says_where_claude_is_working() {
        let url = "https://github.com/autumn-air/mozaic/issues/42";
        assert_eq!(
            answered("git", url, None, None),
            "Sent as #42, and asked Claude to change git in the Extension: git workspace"
        );
        let picked = ClaudeTerminal {
            terminal: "terminal:3".to_owned(),
            name: "mozaic".to_owned(),
            workspace: "Worktree".to_owned(),
        };
        assert_eq!(
            answered("git", url, Some(&picked), None),
            "Sent as #42, and asked Claude in mozaic in the Worktree workspace to change git in your copy"
        );
        let folder = "/Users/me/source/mozaic/extensions/git";
        assert_eq!(
            answered("git", url, None, Some(folder)),
            "Sent as #42, and asked Claude to change git in /Users/me/source/mozaic/extensions/git, on a branch of Mozaic's checkout"
        );
        assert_eq!(
            answered("git", url, Some(&picked), Some(folder)),
            "Sent as #42, and asked Claude in mozaic in the Worktree workspace to change git in /Users/me/source/mozaic/extensions/git, on a branch of Mozaic's checkout"
        );
    }

    #[test]
    fn claude_gets_what_you_wrote_quoted() {
        assert_eq!(
            quoted("\nShow ahead counts\n\nPlease\n"),
            "> Show ahead counts\n>\n> Please"
        );
        assert_eq!(title("\n  Show ahead counts \nmore"), "Show ahead counts");
    }
}
