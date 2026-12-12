use std::time::Duration;

use mozaic_ui::{Does, Entry, FoldGroup, Sent};
use mozaic_workspace::{Link, Workspace};
use serde_json::json;

use crate::mozaic_agent::{AgentListed, Excerpt, Prompted, ThreadQuestion};
use crate::names::claude_in;
use crate::turn::{TERMINAL, asked_terminal, folder_name};

pub const NO_SESSION: &str = "No session";
pub const OTHER_WORKSPACES: &str = "Other workspaces";

pub struct Terminal {
    pub folder: String,
    pub state: Option<String>,
}

pub fn listed(
    workspaces: &[Workspace],
    asker: Option<&str>,
    home: &str,
    details: impl Fn(&str) -> Option<Terminal>,
) -> Vec<AgentListed> {
    let here = |workspace: &Workspace| asker.is_some_and(|asker| holds(workspace, asker));
    let mut ordered: Vec<&Workspace> = workspaces.iter().collect();
    ordered.sort_by_key(|workspace| !here(workspace));
    ordered
        .into_iter()
        .flat_map(|workspace| {
            let together = here(workspace);
            let details = &details;
            workspace
                .panels
                .iter()
                .filter(|panel| panel.kind == TERMINAL)
                .filter_map(move |panel| {
                    let found = details(&panel.panel)?;
                    Some(AgentListed {
                        terminal: panel.panel.clone(),
                        name: folder_name(&found.folder, home),
                        folder: found.folder,
                        workspace: workspace.workspace.clone(),
                        workspace_name: workspace.name.clone(),
                        here: together,
                        state: found.state.unwrap_or_else(|| NO_SESSION.to_owned()),
                    })
                })
        })
        .collect()
}

pub fn terminal_among(workspaces: &[Workspace], panel: &str) -> Option<String> {
    workspaces
        .iter()
        .flat_map(|workspace| &workspace.panels)
        .find(|each| each.panel == panel && each.kind == TERMINAL)
        .map(|each| each.panel.clone())
}

fn holds(workspace: &Workspace, panel: &str) -> bool {
    workspace.workspace == panel || workspace.panels.iter().any(|each| each.panel == panel)
}

pub fn resolve<'a>(agents: &'a [AgentListed], to: &str) -> Result<&'a AgentListed, String> {
    let to = to.trim();
    if let Some(found) = agents.iter().find(|agent| agent.terminal == to) {
        return Ok(found);
    }
    let named: Vec<&AgentListed> = agents
        .iter()
        .filter(|agent| agent.name.eq_ignore_ascii_case(to))
        .collect();
    match named.as_slice() {
        [only] => Ok(only),
        [] => Err(format!(
            "There's no agent called {to}; agent_agents lists them: {}",
            names(agents)
        )),
        several => Err(format!(
            "{to} is more than one terminal, so say which by its id: {}",
            several
                .iter()
                .map(|agent| format!(
                    "{} in {} is {}",
                    agent.name, agent.workspace_name, agent.terminal
                ))
                .collect::<Vec<_>>()
                .join("; ")
        )),
    }
}

fn names(agents: &[AgentListed]) -> String {
    agents
        .iter()
        .map(|agent| agent.name.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn thread_chosen(
    panel: &str,
    workspace: &Workspace,
    links: &[Link],
    last_asked: Option<&str>,
    agents: &[AgentListed],
) -> Option<String> {
    let own = asked_terminal(panel, workspace, links, last_asked)?;
    let is_terminal = workspace
        .panels
        .iter()
        .any(|each| each.panel == panel && each.kind == TERMINAL);
    if is_terminal {
        return Some(own);
    }
    let linked = links
        .iter()
        .find(|link| link.panel == panel)
        .map(|link| link.terminal.as_str())
        .filter(|terminal| agents.iter().any(|agent| agent.terminal == *terminal));
    Some(linked.map_or(own, ToOwned::to_owned))
}

fn link_entry(
    panel: &str,
    agent: &AgentListed,
    chosen: &str,
    description: String,
    fold: Option<FoldGroup>,
) -> Entry {
    Entry {
        label: claude_in(&agent.name),
        description: Some(description),
        current: agent.terminal == chosen,
        does: Does::Request(Sent {
            request: "link-terminal".to_owned(),
            payload: json!({ "panel": panel, "terminal": agent.terminal }).to_string(),
        }),
        fold,
    }
}

pub fn every_agent_entries(panel: &str, chosen: &str, agents: &[AgentListed]) -> Vec<Entry> {
    let (here, elsewhere): (Vec<&AgentListed>, Vec<&AgentListed>) =
        agents.iter().partition(|agent| agent.here);
    let closed = !elsewhere.iter().any(|agent| agent.terminal == chosen);
    let fold = || FoldGroup {
        title: OTHER_WORKSPACES.to_owned(),
        closed,
    };
    here.into_iter()
        .map(|agent| {
            let place = format!("{} · {}", agent.state, agent.folder);
            link_entry(panel, agent, chosen, place, None)
        })
        .chain(elsewhere.into_iter().map(|agent| {
            let place = format!(
                "{} · {} · {}",
                agent.workspace_name, agent.state, agent.folder
            );
            link_entry(panel, agent, chosen, place, Some(fold()))
        }))
        .collect()
}

pub fn first_pickable(agents: &[AgentListed], from: Option<&str>) -> Option<String> {
    agents
        .iter()
        .find(|agent| from != Some(agent.terminal.as_str()))
        .map(|agent| agent.terminal.clone())
}

pub fn sendable(text: &str, excerpts: &[Excerpt]) -> Result<(), String> {
    if text.trim().is_empty() && excerpts.is_empty() {
        return Err("Write a note, or keep what you picked, to send".to_owned());
    }
    Ok(())
}

pub const MESSAGES_PER_TURN: u32 = 10;

pub fn counted(previous: Option<(u32, u32)>, turn: u32) -> Result<(u32, u32), String> {
    let sent = match previous {
        Some((counted_turn, sent)) if counted_turn == turn => sent,
        _ => 0,
    };
    if sent >= MESSAGES_PER_TURN {
        return Err(format!(
            "You've sent {MESSAGES_PER_TURN} messages to other agents in this turn, which is the most. Finish the turn, and send more in the next."
        ));
    }
    Ok((turn, sent + 1))
}

pub fn sent_note(to: &AgentListed, decision: Prompted, reply: bool) -> String {
    let went = match decision {
        Prompted::Queued => format!(
            "Queued for {}: it reads your message when its turn ends.",
            claude_in(&to.name)
        ),
        Prompted::Started | Prompted::Steered => format!("Sent to {}.", claude_in(&to.name)),
    };
    if reply {
        format!("{went} Its answer comes to you when its turn ends.")
    } else {
        went
    }
}

pub fn answer_body(texts: &[String], stopped: bool) -> String {
    let said = texts
        .iter()
        .map(|text| text.trim())
        .rfind(|text| !text.is_empty());
    match (said, stopped) {
        (Some(said), false) => said.to_owned(),
        (Some(said), true) => {
            format!("It was stopped before it finished. What it had said:\n{said}")
        }
        (None, false) => "It finished without saying anything.".to_owned(),
        (None, true) => "It was stopped before it said anything.".to_owned(),
    }
}

pub fn preface(from: &str, folder: &str, reply: bool) -> String {
    let wants = if reply {
        " They asked for your answer, so what you say last in this turn goes back to them."
    } else {
        ""
    };
    format!(
        "{} ({folder}) sent you this message, not the person you work for.{wants}",
        claude_in(from)
    )
}

const THREAD_NOTE: &str = "This is a comment in a thread Mozaic keeps on those words. What you say last in this turn goes into the thread as your reply, so answer there.";

pub fn thread_preface() -> String {
    THREAD_NOTE.to_owned()
}

pub fn thread_prompt(question: &ThreadQuestion) -> String {
    let said = if question.reply {
        "replied in a thread"
    } else {
        "started a thread"
    };
    format!(
        "{} {said} on {}: “{}”\n\n{}",
        question.author,
        question.place,
        question.quote.trim(),
        question.text.trim()
    )
}

pub fn answer_text(from: &str, took: Duration, said: &str) -> String {
    format!(
        "{} answered your message ({}):\n{}",
        claude_in(from),
        mozaic_quote::took(took),
        said.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use mozaic_workspace::Panel;

    fn terminal_panel(panel: &str) -> Panel {
        Panel {
            panel: panel.to_owned(),
            kind: TERMINAL.to_owned(),
        }
    }

    fn workspace(id: &str, name: &str, terminals: &[&str]) -> Workspace {
        Workspace {
            workspace: id.to_owned(),
            name: name.to_owned(),
            glyph: String::new(),
            color: String::new(),
            panels: terminals.iter().map(|each| terminal_panel(each)).collect(),
            groups: Vec::new(),
            folders: Vec::new(),
        }
    }

    fn found(terminal: &str) -> Option<Terminal> {
        let (folder, state) = match terminal {
            "t:explorer" => ("/tmp/mozaic-wt-explorer", Some("Working")),
            "t:mozaic" => ("/Users/a/source/mozaic", Some("Idle")),
            "t:bare" => ("/tmp/bare", None),
            "t:finance" => ("/Users/a/source/finance-ui", Some("Idle")),
            _ => return None,
        };
        Some(Terminal {
            folder: folder.to_owned(),
            state: state.map(str::to_owned),
        })
    }

    fn world() -> Vec<Workspace> {
        vec![
            workspace("w:jis", "JIS", &["t:finance"]),
            workspace(
                "w:mozaic",
                "Mozaic",
                &["t:mozaic", "t:explorer", "t:bare", "t:gone"],
            ),
        ]
    }

    fn question(reply: bool) -> ThreadQuestion {
        ThreadQuestion {
            thread: "t1".to_owned(),
            strm: "thread:mozaic:file|/a.rs".to_owned(),
            author: "Autumn".to_owned(),
            place: "src/a.rs:4".to_owned(),
            quote: " resolve_path ".to_owned(),
            text: "Why this order?".to_owned(),
            reply,
        }
    }

    #[test]
    fn a_thread_turn_tells_claude_its_last_message_is_the_reply() {
        assert!(thread_preface().contains("What you say last in this turn goes into the thread"));
    }

    #[test]
    fn a_thread_question_says_who_said_what_on_which_words() {
        assert_eq!(
            thread_prompt(&question(false)),
            "Autumn started a thread on src/a.rs:4: “resolve_path”\n\nWhy this order?"
        );
        assert!(thread_prompt(&question(true)).starts_with("Autumn replied in a thread on"));
    }

    #[test]
    fn the_askers_workspace_comes_first_and_a_terminal_with_no_claude_is_no_session() {
        let agents = listed(&world(), Some("t:mozaic"), "/Users/a", found);
        let order: Vec<&str> = agents.iter().map(|agent| agent.terminal.as_str()).collect();
        assert_eq!(order, ["t:mozaic", "t:explorer", "t:bare", "t:finance"]);
        assert!(agents[..3].iter().all(|agent| agent.here));
        assert!(!agents[3].here);
        assert_eq!(agents[1].name, "mozaic-wt-explorer");
        assert_eq!(agents[1].state, "Working");
        assert_eq!(agents[2].state, NO_SESSION);
    }

    #[test]
    fn only_a_terminal_panel_is_where_a_selection_came_from() {
        let workspaces = world();
        assert_eq!(
            terminal_among(&workspaces, "t:mozaic").as_deref(),
            Some("t:mozaic")
        );
        assert_eq!(terminal_among(&workspaces, "w:mozaic"), None);
        assert_eq!(terminal_among(&workspaces, "file:1"), None);
    }

    #[test]
    fn a_terminal_is_found_by_its_id_or_its_name_and_a_shared_name_asks_which() {
        let agents = listed(&world(), None, "/Users/a", found);
        assert_eq!(resolve(&agents, "t:bare").unwrap().terminal, "t:bare");
        assert_eq!(
            resolve(&agents, "FINANCE-UI").unwrap().terminal,
            "t:finance"
        );
        let missing = resolve(&agents, "nowhere").unwrap_err();
        assert!(missing.contains("agent_agents"), "{missing}");
        let mut twins = agents.clone();
        twins[0].name = "bare".to_owned();
        let asked = resolve(&twins, "bare").unwrap_err();
        assert!(
            asked.contains("t:bare") && asked.contains(&twins[0].terminal),
            "{asked}"
        );
    }

    #[test]
    fn a_card_with_no_note_and_nothing_quoted_has_nothing_to_send() {
        assert!(sendable("  ", &[]).is_err());
        assert!(sendable("fix it", &[]).is_ok());
    }

    fn listed_agent(name: &str) -> AgentListed {
        AgentListed {
            terminal: format!("t:{name}"),
            name: name.to_owned(),
            folder: format!("/work/{name}"),
            workspace: "w".to_owned(),
            workspace_name: "W".to_owned(),
            here: true,
            state: "Idle".to_owned(),
        }
    }

    fn agent_in(terminal: &str, workspace: &str, here: bool, state: &str) -> AgentListed {
        AgentListed {
            terminal: terminal.to_owned(),
            name: terminal.trim_start_matches("terminal:").to_owned(),
            folder: format!("/work/{terminal}"),
            workspace: workspace.to_owned(),
            workspace_name: workspace.to_uppercase(),
            here,
            state: state.to_owned(),
        }
    }

    #[test]
    fn every_agent_is_listed_with_its_state_and_folder_and_other_workspaces_fold_shut() {
        let agents = [
            agent_in("terminal:api", "a", true, "Idle"),
            agent_in("terminal:docs", "b", false, "Working"),
            agent_in("terminal:ops", "c", false, "No session"),
        ];
        let entries = every_agent_entries("file:plan", "terminal:api", &agents);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].label, "Claude in api");
        assert_eq!(
            entries[0].description.as_deref(),
            Some("Idle · /work/terminal:api")
        );
        assert!(entries[0].current);
        assert!(entries[0].fold.is_none());
        let fold = entries[1].fold.as_ref().unwrap();
        assert_eq!(
            (fold.title.as_str(), fold.closed),
            ("Other workspaces", true)
        );
        assert_eq!(
            entries[1].description.as_deref(),
            Some("B · Working · /work/terminal:docs")
        );
        assert_eq!(
            entries[2].fold.as_ref().map(|each| each.title.as_str()),
            Some("Other workspaces")
        );
        assert!(!entries[1].current);
    }

    #[test]
    fn the_fold_is_open_when_the_chosen_agent_is_in_it() {
        let agents = [
            agent_in("terminal:api", "a", true, "Idle"),
            agent_in("terminal:docs", "b", false, "Idle"),
        ];
        let entries = every_agent_entries("file:plan", "terminal:docs", &agents);
        assert!(entries[1].current);
        assert!(!entries[1].fold.as_ref().unwrap().closed);
    }

    #[test]
    fn picking_an_agent_links_the_panel_to_its_terminal() {
        let agents = [agent_in("terminal:docs", "b", false, "Idle")];
        let entries = every_agent_entries("file:plan", "terminal:docs", &agents);
        let Does::Request(sent) = &entries[0].does else {
            panic!("not a request")
        };
        assert_eq!(sent.request, "link-terminal");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&sent.payload).unwrap(),
            json!({"panel": "file:plan", "terminal": "terminal:docs"})
        );
    }

    fn workspace_a() -> Workspace {
        let panel = |panel: &str, kind: &str| mozaic_workspace::Panel {
            panel: panel.to_owned(),
            kind: kind.to_owned(),
        };
        Workspace {
            workspace: "workspace:a".to_owned(),
            name: "A".to_owned(),
            glyph: "◆".to_owned(),
            color: "peach".to_owned(),
            panels: vec![
                panel("terminal:api", TERMINAL),
                panel("file:plan", "mozaic:file"),
            ],
            groups: Vec::new(),
            folders: Vec::new(),
        }
    }

    #[test]
    fn a_thread_goes_to_the_terminal_in_another_workspace_its_panel_was_linked_to() {
        let agents = [
            agent_in("terminal:api", "a", true, "Idle"),
            agent_in("terminal:docs", "b", false, "Idle"),
        ];
        let link = Link {
            panel: "file:plan".to_owned(),
            terminal: "terminal:docs".to_owned(),
        };
        let chosen = thread_chosen("file:plan", &workspace_a(), &[link], None, &agents);
        assert_eq!(chosen.as_deref(), Some("terminal:docs"));
        let unlinked = thread_chosen("file:plan", &workspace_a(), &[], None, &agents);
        assert_eq!(unlinked.as_deref(), Some("terminal:api"));
    }

    #[test]
    fn a_link_to_a_terminal_that_is_gone_is_ignored_and_a_terminal_goes_to_itself() {
        let agents = [agent_in("terminal:api", "a", true, "Idle")];
        let gone = Link {
            panel: "file:plan".to_owned(),
            terminal: "terminal:docs".to_owned(),
        };
        let chosen = thread_chosen("file:plan", &workspace_a(), &[gone], None, &agents);
        assert_eq!(chosen.as_deref(), Some("terminal:api"));
        let own = Link {
            panel: "terminal:api".to_owned(),
            terminal: "terminal:docs".to_owned(),
        };
        let itself = thread_chosen("terminal:api", &workspace_a(), &[own], None, &agents);
        assert_eq!(itself.as_deref(), Some("terminal:api"));
    }

    #[test]
    fn a_turn_sends_ten_messages_and_the_eleventh_is_refused_until_the_next_turn() {
        let mut counted_so_far = None;
        for sent in 1..=MESSAGES_PER_TURN {
            counted_so_far = Some(counted(counted_so_far, 4).unwrap());
            assert_eq!(counted_so_far, Some((4, sent)));
        }
        let refused = counted(counted_so_far, 4).unwrap_err();
        assert!(refused.contains("10 messages"), "{refused}");
        assert_eq!(counted(counted_so_far, 5).unwrap(), (5, 1));
        assert_eq!(counted(None, 1).unwrap(), (1, 1));
    }

    #[test]
    fn the_sender_is_told_whether_it_went_or_waits_and_that_an_answer_is_coming() {
        let to = listed_agent("explorer");
        assert_eq!(
            sent_note(&to, Prompted::Started, false),
            "Sent to Claude in explorer."
        );
        assert_eq!(
            sent_note(&to, Prompted::Queued, true),
            "Queued for Claude in explorer: it reads your message when its turn ends. Its answer comes to you when its turn ends."
        );
    }

    #[test]
    fn an_answer_is_what_the_other_said_last_or_says_it_said_nothing_or_was_stopped() {
        let said = vec![
            "First.".to_owned(),
            " ".to_owned(),
            "Last one.\n".to_owned(),
            String::new(),
        ];
        assert_eq!(answer_body(&said, false), "Last one.");
        assert!(answer_body(&said, true).starts_with("It was stopped before it finished."));
        assert_eq!(
            answer_body(&[], false),
            "It finished without saying anything."
        );
        assert_eq!(
            answer_body(&[], true),
            "It was stopped before it said anything."
        );
    }

    #[test]
    fn a_message_names_who_sent_it_and_an_answer_names_who_gave_it() {
        assert!(
            preface("mozaic", "~/source/mozaic", true)
                .contains("Claude in mozaic (~/source/mozaic)")
        );
        assert!(preface("mozaic", "~/x", true).contains("goes back to them"));
        assert!(!preface("mozaic", "~/x", false).contains("goes back"));
        assert_eq!(
            answer_text("explorer", Duration::from_secs(130), "Keyed by folder.\n"),
            "Claude in explorer answered your message (2m 10s):\nKeyed by folder."
        );
    }
}
