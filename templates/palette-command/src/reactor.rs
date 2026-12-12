use mozaic_reactor::Restarted;
use mozaic_ui::{Does, Entry};
use mozaic_wit_json::{Answer, Event};

use crate::me_snippet_jar::{
    PACKAGE, Reactor, SaveSnippet, SaveSnippetReply, SnippetMenu, SnippetMenuReply, SnippetSaved,
    Snippets,
};

const STREAM: &str = PACKAGE;

#[derive(Default)]
pub struct Keeper;

fn copying(text: String) -> Entry {
    Entry {
        label: text.lines().next().unwrap_or_default().to_owned(),
        description: Some("Copy".to_owned()),
        current: false,
        does: Does::Copy { value: text },
        fold: None,
    }
}

impl Restarted for Keeper {}

impl Reactor for Keeper {
    fn save_snippet(
        &mut self,
        event: Event<SaveSnippet>,
    ) -> Result<Answer<SaveSnippetReply>, String> {
        let text = event.payload.text.trim().to_owned();
        if text.is_empty() {
            let value = "a snippet needs some text".to_owned();
            return Ok(Answer::Now(SaveSnippetReply::Err { value }));
        }
        mozaic_reactor::emit(STREAM, &SnippetSaved { text }, Some(&event.id))?;
        Ok(Answer::Now(SaveSnippetReply::Ok { value: () }))
    }

    fn snippet_menu(
        &mut self,
        _event: Event<SnippetMenu>,
    ) -> Result<Answer<SnippetMenuReply>, String> {
        let snippets = mozaic_reactor::query(STREAM, &Snippets {})?;
        Ok(Answer::Now(SnippetMenuReply::Ok {
            value: snippets.into_iter().map(copying).collect(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snippet_is_listed_by_its_first_line_and_copies_all_of_it() {
        let entry = copying("git log --oneline\nthen pick one".to_owned());
        assert_eq!(entry.label, "git log --oneline");
        assert!(
            matches!(entry.does, Does::Copy { value } if value == "git log --oneline\nthen pick one")
        );
    }
}
