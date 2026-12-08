use std::collections::HashMap;

use mozaic_ui::{Block, OpenedPanels, Sent, Step};
use serde::{Deserialize, Serialize};
use serde_json::json;

const KEPT: usize = 200;
const CLAUDE: &str = "Claude";
const CLEAR: &str = "clear-opened";
const STYLE: &str = "opened-notice";

#[derive(Clone, Serialize, Deserialize)]
struct Landed {
    panel: String,
    turn: u32,
    tool: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Opened {
    landed: Vec<Landed>,
    unseen: Vec<String>,
}

#[derive(Default)]
pub struct Notes {
    tools: HashMap<String, Vec<String>>,
    unseen: Vec<String>,
    anchor: Option<String>,
    here: bool,
    agent: Option<String>,
}

pub fn by(agent: Option<&str>, block: Block) -> Block {
    match block {
        Block::Opened(opened) => Block::Opened(OpenedPanels {
            agent_name: agent.map(ToOwned::to_owned),
            ..opened
        }),
        other => other,
    }
}

fn notice(panels: Vec<String>, floating: bool) -> Block {
    let payload = json!({ "panels": panels }).to_string();
    Block::Opened(OpenedPanels {
        panels,
        style: Some(STYLE.to_owned()),
        floating,
        seen: Sent {
            request: CLEAR.to_owned(),
            payload,
        },
        agent_name: None,
    })
}

impl Opened {
    pub fn land(&mut self, panel: String, turn: u32, tool: Option<String>) {
        if !self.unseen.contains(&panel) {
            self.unseen.push(panel.clone());
        }
        self.landed.retain(|landed| landed.panel != panel);
        self.landed.push(Landed { panel, turn, tool });
        let extra = self.landed.len().saturating_sub(KEPT);
        self.landed.drain(..extra);
    }

    pub fn seen(&mut self) {
        self.unseen.clear();
    }

    pub fn looked_at(&mut self, panels: &[String]) {
        self.unseen.retain(|panel| !panels.contains(panel));
    }

    pub fn notes(&self, turn: u32) -> Notes {
        let mut notes = Notes::default();
        for landed in self.landed.iter().filter(|landed| landed.turn == turn) {
            if let Some(tool) = &landed.tool {
                notes
                    .tools
                    .entry(tool.clone())
                    .or_default()
                    .push(landed.panel.clone());
            }
        }
        let live: Vec<&Landed> = self
            .landed
            .iter()
            .filter(|landed| self.unseen.contains(&landed.panel))
            .collect();
        notes.here = live.iter().any(|landed| landed.turn == turn);
        notes.anchor = live
            .iter()
            .rev()
            .find(|landed| landed.turn == turn)
            .and_then(|landed| landed.tool.clone());
        notes.unseen = self.unseen.clone();
        notes
    }

    pub fn floating(&self) -> Option<Block> {
        (!self.unseen.is_empty()).then(|| notice(self.unseen.clone(), true))
    }
}

impl Notes {
    pub fn mark(&self, steps: &mut [Step]) {
        for step in steps {
            step.opened = self.tools.get(&step.id).cloned();
            step.agent_name = step.opened.as_ref().and(self.agent.clone());
        }
    }

    pub fn agent(&self) -> &str {
        self.agent.as_deref().unwrap_or(CLAUDE)
    }

    pub fn by(self, agent: Option<String>) -> Self {
        Self { agent, ..self }
    }

    pub fn anchored(&self, holds: impl Fn(&str) -> bool) -> Option<Block> {
        let anchor = self.anchor.as_deref()?;
        holds(anchor).then(|| by(self.agent.as_deref(), notice(self.unseen.clone(), false)))
    }

    pub fn trailing(&self) -> Option<Block> {
        (self.here && self.anchor.is_none())
            .then(|| by(self.agent.as_deref(), notice(self.unseen.clone(), false)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panels(block: Block) -> (Vec<String>, bool) {
        let Block::Opened(opened) = block else {
            panic!("expected an opened notice, got {block:?}")
        };
        (opened.panels, opened.floating)
    }

    #[test]
    fn a_panel_lands_on_the_tool_that_opened_it_and_its_notice_stays_until_seen() {
        let mut opened = Opened::default();
        opened.land("panel:a".to_owned(), 1, Some("web_show".to_owned()));
        opened.land("panel:b".to_owned(), 1, Some("web_show_2".to_owned()));
        let notes = opened.notes(1);
        assert_eq!(notes.tools["web_show"], vec!["panel:a"]);
        assert!(notes.anchored(|id| id == "other").is_none());
        let line = notes
            .anchored(|id| ["x", "web_show_2"].contains(&id))
            .map(panels);
        assert_eq!(
            line,
            Some((vec!["panel:a".to_owned(), "panel:b".to_owned()], false))
        );
        assert_eq!(
            opened.floating().map(panels).map(|(_, float)| float),
            Some(true)
        );
        opened.seen();
        assert!(opened.floating().is_none());
        assert!(opened.notes(1).anchored(|id| id == "web_show_2").is_none());
        assert_eq!(opened.notes(1).tools["web_show"], vec!["panel:a"]);
    }

    #[test]
    fn a_notice_belongs_to_the_turn_that_opened_the_panel_and_one_with_no_tool_trails() {
        let mut opened = Opened::default();
        opened.land("panel:a".to_owned(), 2, None);
        assert!(opened.notes(1).trailing().is_none());
        assert!(opened.notes(2).trailing().is_some());
        assert!(opened.notes(2).anchored(|id| id == "web_show").is_none());
    }

    #[test]
    fn opening_a_panel_again_moves_it_and_the_history_is_capped() {
        let mut opened = Opened::default();
        for at in 0..(KEPT + 5) {
            opened.land(format!("panel:{at}"), 1, None);
        }
        assert_eq!(opened.landed.len(), KEPT);
        opened.land("panel:204".to_owned(), 1, None);
        assert_eq!(opened.landed.len(), KEPT);
        assert_eq!(opened.unseen.len(), KEPT + 5);
    }
}
