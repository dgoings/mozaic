use mozaic_common::ContentRef;
use mozaic_ui::{Action, Block, Filter, FilterChip, Stored};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::mozaic_memory::{DrawnReply, Fold, MemoriesDrawn, PACKAGE, PanelReply, Upcasters};

#[derive(Default, Serialize, Deserialize)]
pub struct Shelf {
    blocks: Option<ContentRef>,
}

fn chip(label: &str, tag: &str) -> FilterChip {
    FilterChip {
        label: label.to_owned(),
        tag: tag.to_owned(),
        tone: None,
    }
}

fn open_folder() -> Block {
    Block::Action(Action {
        label: "Open folder".to_owned(),
        request: format!("{PACKAGE}/open-folder"),
        payload: "{}".to_owned(),
        strm: None,
        confirm: None,
    })
}

impl Fold for Shelf {
    fn memories_drawn(&mut self, event: Event<MemoriesDrawn>) -> Result<(), String> {
        self.blocks = Some(event.payload.blocks);
        Ok(())
    }

    fn panel(&self) -> PanelReply {
        let Some(blocks) = &self.blocks else {
            return vec![
                Block::Text {
                    value: "No memories yet. Your agents add them with the remember tool, and each one is a Markdown file in your memory folder.".to_owned(),
                },
                open_folder(),
            ];
        };
        vec![
            Block::Filter(Filter {
                placeholder: "Filter memories".to_owned(),
                chips: vec![chip("General", "general"), chip("Projects", "project")],
            }),
            Block::Stored(Stored {
                content: blocks.hash.clone(),
            }),
            open_folder(),
        ]
    }

    fn drawn(&self) -> DrawnReply {
        self.blocks.clone()
    }
}

impl Upcasters for Shelf {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_app_shows_the_list_last_drawn_under_a_filter() {
        let mut folded = mozaic_fold::folded!(Shelf, crate::mozaic_memory);
        assert_eq!(folded.ask("panel", json!({}))[0]["_tag"], "text");
        assert_eq!(folded.ask("drawn", json!({})), json!(null));
        folded.fold(
            "memories-drawn",
            json!({ "blocks": { "hash": "b1", "bytes": "10" } }),
        );
        folded.fold(
            "memories-drawn",
            json!({ "blocks": { "hash": "b2", "bytes": "12" } }),
        );
        let panel = folded.ask("panel", json!({}));
        assert_eq!(panel[0]["_tag"], "filter");
        assert_eq!(panel[1], json!({ "_tag": "stored", "content": "b2" }));
        assert_eq!(panel[2]["request"], "mozaic:memory/open-folder");
        assert_eq!(folded.ask("drawn", json!({}))["hash"], "b2");
    }
}
