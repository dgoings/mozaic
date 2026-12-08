use mozaic_agent::{AgentWanted, AgentWantedReply, Prompt, PromptReply};
use mozaic_workspace::{
    AllPanels, ListPanels, ListPanelsReply, OpenTemplate, OpenTemplateReply, Template,
    TemplatePanel,
};

const WORKSPACES: &str = mozaic_workspace::PACKAGE;
const TERMINAL: &str = mozaic_terminal::PACKAGE;
const WORKSPACE_NAME: &str = "Daily";
const STARTING_TRIES: u32 = 40;
const STARTING_MS: u32 = 250;
pub const RANKING: &str = "Rank my open todos. Read them with the todos tool, then call the rank tool once with every open todo in the order I should do them, giving one short reason for each. Then call the digest tool once with a digest of at most five lines saying what matters today. Change nothing else: don't add, complete, or remove any todo.";

enum Found {
    Terminal(String),
    Workspace,
    Nothing,
}

fn same_folder(one: &str, other: &str) -> bool {
    let real = |folder: &str| std::fs::canonicalize(folder).ok();
    one == other || real(one).is_some_and(|real_one| Some(real_one) == real(other))
}

fn found(listed: AllPanels, folder: &str) -> Found {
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
            .any(|workspace| workspace.name == WORKSPACE_NAME) =>
        {
            Found::Workspace
        }
        None => Found::Nothing,
    }
}

async fn looked(folder: &str) -> Result<Found, String> {
    match mozaic_reactor::request(WORKSPACES, &ListPanels {}).await? {
        ListPanelsReply::Ok { value } => Ok(found(value, folder)),
        ListPanelsReply::Err { value } => Err(value),
    }
}

fn template(folder: &str) -> Template {
    let terminal = TemplatePanel {
        id: "terminal".to_owned(),
        kind: TERMINAL.to_owned(),
        cwd: Some(folder.to_owned()),
        run: None,
        path: None,
        view: None,
    };
    Template {
        name: WORKSPACE_NAME.to_owned(),
        glyph: None,
        color: None,
        panels: vec![terminal],
        groups: Vec::new(),
        places: Vec::new(),
        collapsed: Vec::new(),
        collapsed_groups: Vec::new(),
        view: None,
    }
}

async fn waited_terminal(folder: &str) -> Result<String, String> {
    for _ in 0..STARTING_TRIES {
        mozaic_reactor::sleep(STARTING_MS).await;
        if let Found::Terminal(terminal) = looked(folder).await? {
            return Ok(terminal);
        }
    }
    Err(format!(
        "Opened your {WORKSPACE_NAME} workspace, but its terminal hasn't started yet; try again once it has"
    ))
}

async fn started_terminal(folder: &str) -> Result<String, String> {
    match looked(folder).await? {
        Found::Terminal(terminal) => return Ok(terminal),
        Found::Workspace => {
            return Err(format!(
                "Open a terminal in {folder} in your {WORKSPACE_NAME} workspace, then try again"
            ));
        }
        Found::Nothing => {}
    }
    let opening = OpenTemplate {
        template: template(folder),
    };
    if let OpenTemplateReply::Err { value } = mozaic_reactor::request(WORKSPACES, &opening).await? {
        return Err(value);
    }
    waited_terminal(folder).await
}

pub async fn ask(folder: &str) -> Result<String, String> {
    let terminal = started_terminal(folder).await?;
    let wanted = AgentWanted {
        cwd: folder.to_owned(),
    };
    if let AgentWantedReply::Err { value } = mozaic_reactor::request(&terminal, &wanted).await? {
        return Err(value);
    }
    let prompt = Prompt {
        text: RANKING.to_owned(),
        cwd: folder.to_owned(),
        attachment: None,
        excerpts: Vec::new(),
    };
    match mozaic_reactor::request(&terminal, &prompt).await? {
        PromptReply::Ok { .. } => Ok(format!(
            "Asked the agent in {folder} to rank your todos and write the digest"
        )),
        PromptReply::Err { value } => Err(value),
    }
}

#[cfg(test)]
mod tests {
    use mozaic_workspace::{ListedPanel, ListedWorkspace};

    use super::*;

    fn panel(kind: &str, folder: Option<&str>) -> ListedPanel {
        ListedPanel {
            panel: format!("panel:{kind}"),
            kind: kind.to_owned(),
            folder: folder.map(str::to_owned),
            running: false,
            path: None,
            yours: false,
        }
    }

    fn listed(workspaces: Vec<(&str, Vec<ListedPanel>)>) -> AllPanels {
        AllPanels {
            you: String::new(),
            workspaces: workspaces
                .into_iter()
                .map(|(name, panels)| ListedWorkspace {
                    name: name.to_owned(),
                    open: true,
                    panels,
                })
                .collect(),
        }
    }

    #[test]
    fn a_terminal_in_the_folder_is_used_a_daily_without_one_is_told_and_otherwise_daily_opens() {
        let here = panel(TERMINAL, Some("/home/you"));
        let elsewhere = panel(TERMINAL, Some("/home/other"));
        assert!(matches!(
            found(listed(vec![("Work", vec![elsewhere, here])]), "/home/you"),
            Found::Terminal(terminal) if terminal == "panel:mozaic:terminal"
        ));
        let daily = listed(vec![("Daily", vec![panel(TERMINAL, Some("/home/other"))])]);
        assert!(matches!(found(daily, "/home/you"), Found::Workspace));
        assert!(matches!(found(listed(vec![]), "/home/you"), Found::Nothing));
    }

    #[test]
    fn the_daily_workspace_opens_one_terminal_in_the_folder() {
        let template = template("/home/you");
        assert_eq!(template.name, "Daily");
        assert_eq!(template.panels.len(), 1);
        assert_eq!(template.panels[0].cwd.as_deref(), Some("/home/you"));
        assert!(RANKING.contains("at most five lines"));
    }
}
