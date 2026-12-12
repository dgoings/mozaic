use mozaic_ui::{Block, Does, Entry, Item};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::me_bookmarks::{Bookmarked, Fold, SectionReply, Upcasters};

const KEPT: usize = 50;

#[derive(Default, Serialize, Deserialize)]
pub struct Marks {
    marks: Vec<Bookmarked>,
}

fn copying(mark: &Bookmarked) -> Block {
    Block::Menu(Item {
        text: mark.command.clone(),
        detail: Some(mark.folder.clone()),
        tone: None,
        menu: vec![Entry {
            label: "Copy".to_owned(),
            description: None,
            current: false,
            does: Does::Copy {
                value: mark.command.clone(),
            },
            fold: None,
        }],
        more: None,
        placing: None,
    })
}

impl Fold for Marks {
    fn bookmarked(&mut self, event: Event<Bookmarked>) -> Result<(), String> {
        let mark = event.payload;
        self.marks.retain(|kept| kept.command != mark.command);
        self.marks.insert(0, mark);
        self.marks.truncate(KEPT);
        Ok(())
    }

    fn section(&self) -> SectionReply {
        let mut blocks = vec![Block::Heading {
            value: "Bookmarks".to_owned(),
        }];
        if self.marks.is_empty() {
            blocks.push(Block::Text {
                value: "Open a command's ⋮ menu in any terminal and pick Bookmark this command."
                    .to_owned(),
            });
        }
        blocks.extend(self.marks.iter().map(copying));
        blocks
    }
}

impl Upcasters for Marks {}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn bookmarks_list_newest_first_once_each_and_copy_their_command() {
        let mut folded = mozaic_fold::folded!(Marks, crate::me_bookmarks);
        for command in ["cargo test", "git log --oneline", "cargo test"] {
            folded.fold(
                "bookmarked",
                json!({"command": command, "folder": "/source/app"}),
            );
        }
        let section = folded.ask("section", json!({}));
        assert_eq!(section.as_array().unwrap().len(), 3);
        assert_eq!(section[1]["text"], "cargo test");
        assert_eq!(
            section[1]["menu"][0]["does"],
            json!({"_tag": "copy", "value": "cargo test"})
        );
        assert_eq!(section[2]["text"], "git log --oneline");
    }
}
