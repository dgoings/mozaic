use mozaic_ui::{Block, Row, Tone};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::me_jot::{Fold, Noted, NotesReply, SectionReply, Upcasters};

const KEPT: usize = 50;

#[derive(Default, Serialize, Deserialize)]
pub struct Notebook {
    notes: Vec<String>,
}

impl Fold for Notebook {
    fn noted(&mut self, event: Event<Noted>) -> Result<(), String> {
        self.notes.insert(0, event.payload.text);
        self.notes.truncate(KEPT);
        Ok(())
    }

    fn notes(&self) -> NotesReply {
        self.notes.clone()
    }

    fn section(&self) -> SectionReply {
        let mut blocks = vec![Block::Heading {
            value: "Jot".to_owned(),
        }];
        if self.notes.is_empty() {
            blocks.push(Block::Text {
                value: "Ask Claude to jot something down, and it shows here.".to_owned(),
            });
        }
        blocks.extend(self.notes.iter().map(|note| {
            Block::Row(Row {
                tone: Some(Tone::Info),
                label: note.clone(),
                detail: None,
                panel: None,
                at: None,
            })
        }));
        blocks
    }
}

impl Upcasters for Notebook {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn notes_read_back_newest_first() {
        let mut folded = mozaic_fold::folded!(Notebook, crate::me_jot);
        for text in ["Kept the old API for one release", "Pinned node to 24"] {
            folded.fold("noted", json!({ "text": text }));
        }
        assert_eq!(
            folded.ask("notes", json!({})),
            json!(["Pinned node to 24", "Kept the old API for one release"])
        );
        assert_eq!(
            folded.ask("section", json!({}))[1]["label"],
            "Pinned node to 24"
        );
    }
}
