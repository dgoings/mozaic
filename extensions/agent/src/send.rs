use std::time::Duration;

use mozaic_ui::{
    Action, Block, Form, FormField, FormInput, PickList, PickOption, Picks, SectionHeading, Sent,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::excerpt::excerpt_label;
use crate::mozaic_agent::{AgentListed, Excerpt, PACKAGE};
use crate::names::{claude_in, sent_to_title};

const PICK: &str = "pick-send-to";
const SEND: &str = "send-from-card";
const OTHERS: &str = "Other workspaces";
const NOTE: &str = "What you'd like it to do with this";
pub const NO_AGENTS: &str = "There's no other terminal to send this to.";
const TO: &str = "To";
const CONTEXT: &str = "Context";
const NOTE_LABEL: &str = "Note";

#[derive(Clone, Serialize, Deserialize)]
pub struct Earlier {
    pub turn: u32,
    pub request: String,
    pub asked: String,
}

pub fn answered_title(asked: &str, name: &str, took_ms: u64) -> String {
    format!(
        "{} · {name} answered · {}",
        sent_to_title(asked, true),
        mozaic_quote::took(Duration::from_millis(took_ms))
    )
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Sending {
    pub excerpt: Option<Excerpt>,
    pub from: Option<String>,
    pub agents: Vec<AgentListed>,
    pub picked: Option<String>,
    #[serde(default)]
    pub done: Option<String>,
}

impl Sending {
    pub fn pickable(&self) -> impl Iterator<Item = &AgentListed> {
        self.agents
            .iter()
            .filter(|agent| self.from.as_deref() != Some(agent.terminal.as_str()))
    }

    pub fn pick(&mut self, terminal: &str) {
        if self.pickable().any(|agent| agent.terminal == terminal) {
            self.picked = Some(terminal.to_owned());
        }
    }

    pub fn picked_agent(&self) -> Option<&AgentListed> {
        let picked = self.picked.as_deref()?;
        self.pickable().find(|agent| agent.terminal == picked)
    }
}

fn option(agent: &AgentListed, with_workspace: bool) -> PickOption {
    let place = if with_workspace {
        format!("{} · {}", agent.workspace_name, agent.folder)
    } else {
        agent.folder.clone()
    };
    PickOption {
        value: agent.terminal.clone(),
        label: claude_in(&agent.name),
        description: Some(format!("{} · {place}", agent.state)),
    }
}

fn list(agents: &[&AgentListed], chosen: &Option<String>, with_workspace: bool) -> Block {
    let held: Vec<String> = chosen
        .iter()
        .filter(|chosen| agents.iter().any(|agent| &agent.terminal == *chosen))
        .cloned()
        .collect();
    Block::Picks(PickList {
        label: None,
        picks: Picks {
            options: agents
                .iter()
                .map(|agent| option(agent, with_workspace))
                .collect(),
            many: false,
        },
        chosen: held,
        sent: Sent {
            request: PICK.to_owned(),
            payload: "{}".to_owned(),
        },
    })
}

fn others_heading(count: usize) -> Block {
    Block::Section(SectionHeading {
        title: OTHERS.to_owned(),
        count: Some(count.to_string()),
        folds: Some(1),
        closed: Some(true),
        sort: None,
        actions: Vec::new(),
    })
}

fn form(sending: &Sending) -> Block {
    let note = FormField {
        name: "text".to_owned(),
        label: NOTE_LABEL.to_owned(),
        input: FormInput::Lines {
            value: NOTE.to_owned(),
        },
        value: String::new(),
        segmented: None,
    };
    let context = sending.excerpt.as_ref().map(|excerpt| FormField {
        name: "context".to_owned(),
        label: CONTEXT.to_owned(),
        input: FormInput::Removable,
        value: excerpt_label(excerpt),
        segmented: None,
    });
    let label = sending.picked_agent().map_or_else(
        || "Send".to_owned(),
        |agent| format!("Send to {}", agent.name),
    );
    Block::Form(Form {
        fields: context.into_iter().chain([note]).collect(),
        buttons: vec![Action {
            label,
            request: format!("{PACKAGE}/{SEND}"),
            payload: json!({
                "to": sending.picked.clone().unwrap_or_default(),
                "excerpt": sending.excerpt,
            })
            .to_string(),
            strm: None,
            confirm: None,
        }],
        off: None,
        preview: None,
    })
}

pub fn card(sending: Option<&Sending>) -> Vec<Block> {
    let Some(sending) = sending else {
        return vec![Block::Text {
            value: "Opening…".to_owned(),
        }];
    };
    if let Some(done) = &sending.done {
        return vec![Block::Text {
            value: done.clone(),
        }];
    }
    let (here, elsewhere): (Vec<&AgentListed>, Vec<&AgentListed>) =
        sending.pickable().partition(|agent| agent.here);
    if here.is_empty() && elsewhere.is_empty() {
        return vec![Block::Text {
            value: NO_AGENTS.to_owned(),
        }];
    }
    let mut blocks = vec![Block::Text {
        value: TO.to_owned(),
    }];
    if !here.is_empty() {
        blocks.push(list(&here, &sending.picked, false));
    }
    if !elsewhere.is_empty() {
        blocks.push(others_heading(elsewhere.len()));
        blocks.push(list(&elsewhere, &sending.picked, true));
    }
    blocks.push(form(sending));
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::first_pickable;

    fn agent(terminal: &str, name: &str, workspace: &str, here: bool, state: &str) -> AgentListed {
        AgentListed {
            terminal: terminal.to_owned(),
            name: name.to_owned(),
            folder: format!("/work/{name}"),
            workspace: workspace.to_owned(),
            workspace_name: workspace.to_uppercase(),
            here,
            state: state.to_owned(),
        }
    }

    fn opened(from: Option<&str>) -> Sending {
        let agents = vec![
            agent("t:mozaic", "mozaic", "w:m", true, "Idle"),
            agent("t:explorer", "explorer", "w:m", true, "Working"),
            agent("t:bare", "bare", "w:m", true, "No session"),
            agent("t:finance", "finance-ui", "w:jis", false, "Idle"),
        ];
        Sending {
            excerpt: None,
            from: from.map(str::to_owned),
            picked: first_pickable(&agents, from),
            done: None,
            agents,
        }
    }

    #[test]
    fn the_card_lists_this_workspace_then_folds_the_others_and_leaves_out_where_it_came_from() {
        let mut sending = opened(Some("t:mozaic"));
        assert_eq!(sending.picked.as_deref(), Some("t:explorer"));
        let blocks = card(Some(&sending));
        let Block::Picks(here) = &blocks[1] else {
            panic!("no list of this workspace's agents")
        };
        let values: Vec<&str> = here
            .picks
            .options
            .iter()
            .map(|each| each.value.as_str())
            .collect();
        assert_eq!(values, ["t:explorer", "t:bare"]);
        assert_eq!(here.chosen, ["t:explorer"]);
        assert_eq!(
            here.picks.options[0].description.as_deref(),
            Some("Working · /work/explorer")
        );
        let Block::Section(heading) = &blocks[2] else {
            panic!("no fold")
        };
        assert_eq!((heading.closed, heading.folds), (Some(true), Some(1)));
        let Block::Picks(others) = &blocks[3] else {
            panic!("no list of the others")
        };
        assert_eq!(others.picks.options[0].value, "t:finance");
        assert!(others.chosen.is_empty());
        assert_eq!(
            others.picks.options[0].description.as_deref(),
            Some("Idle · W:JIS · /work/finance-ui")
        );
        let Block::Form(form) = &blocks[4] else {
            panic!("no form")
        };
        assert_eq!(form.buttons[0].label, "Send to explorer");
        sending.pick("t:mozaic");
        assert_eq!(sending.picked.as_deref(), Some("t:explorer"));
        sending.pick("t:finance");
        assert_eq!(sending.picked.as_deref(), Some("t:finance"));
        let Block::Picks(others) = &card(Some(&sending))[3] else {
            panic!("no list of the others")
        };
        assert_eq!(others.chosen, ["t:finance"]);
    }

    #[test]
    fn the_send_button_carries_the_agent_picked_and_what_was_quoted() {
        let sending = opened(None);
        let blocks = card(Some(&sending));
        let Some(Block::Form(form)) = blocks.last() else {
            panic!("no form")
        };
        let payload: serde_json::Value = serde_json::from_str(&form.buttons[0].payload).unwrap();
        assert_eq!(payload["to"], "t:mozaic");
        assert_eq!(payload["excerpt"], serde_json::Value::Null);
    }

    #[test]
    fn a_row_that_was_answered_says_who_answered_and_how_long_it_took() {
        assert_eq!(
            answered_title("explorer", "explorer", 130_000),
            "Sent to Claude in explorer · explorer answered · 2m 10s"
        );
    }

    #[test]
    fn a_card_that_sent_says_where_it_went_instead_of_offering_to_send_again() {
        let mut sending = opened(None);
        sending.done = Some("Sent to Claude in mozaic".to_owned());
        let blocks = card(Some(&sending));
        assert_eq!(blocks.len(), 1);
        let Block::Text { value } = &blocks[0] else {
            panic!("not text")
        };
        assert_eq!(value, "Sent to Claude in mozaic");
    }

    #[test]
    fn a_card_before_it_opens_says_so_and_one_with_nobody_to_send_to_says_that() {
        assert_eq!(card(None).len(), 1);
        let alone = Sending {
            excerpt: None,
            agents: vec![agent("t:mozaic", "mozaic", "w:m", true, "Idle")],
            from: Some("t:mozaic".to_owned()),
            picked: None,
            done: None,
        };
        let Block::Text { value } = &card(Some(&alone))[0] else {
            panic!("not text")
        };
        assert_eq!(value, NO_AGENTS);
    }
}
