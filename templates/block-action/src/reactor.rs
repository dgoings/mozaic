use mozaic_reactor::Restarted;
use mozaic_terminal::FindBlock;
use mozaic_ui::{Does, Entry, Sent};
use mozaic_wit_json::{Answer, Event, U64};

use crate::me_bookmarks::{
    Bookmark, BookmarkMenu, BookmarkMenuReply, BookmarkReply, Bookmarked, PACKAGE, Reactor,
};

const STREAM: &str = PACKAGE;

#[derive(Default)]
pub struct Marker;

fn menu(id: String) -> Vec<Entry> {
    vec![Entry {
        label: "Bookmark this command".to_owned(),
        description: None,
        current: false,
        does: Does::Request(Sent {
            request: "bookmark".to_owned(),
            payload: serde_json::json!({ "id": id }).to_string(),
        }),
        fold: None,
    }]
}

fn found(terminal: &str, id: &str) -> Result<Bookmarked, String> {
    let block = id
        .parse()
        .map_err(|_| format!("`{id}` isn't a command id"))?;
    let block = mozaic_reactor::query(terminal, &FindBlock { block: U64(block) })?
        .ok_or_else(|| "that command is gone from this terminal".to_owned())?;
    Ok(Bookmarked {
        command: block.command,
        folder: block.cwd,
    })
}

impl Restarted for Marker {}

impl Reactor for Marker {
    fn bookmark_menu(
        &mut self,
        event: Event<BookmarkMenu>,
    ) -> Result<Answer<BookmarkMenuReply>, String> {
        Ok(Answer::Now(BookmarkMenuReply::Ok {
            value: menu(event.payload.id),
        }))
    }

    fn bookmark(&mut self, event: Event<Bookmark>) -> Result<Answer<BookmarkReply>, String> {
        let mark = match found(&event.stream, &event.payload.id) {
            Ok(mark) => mark,
            Err(value) => return Ok(Answer::Now(BookmarkReply::Err { value })),
        };
        mozaic_reactor::emit(STREAM, &mark, Some(&event.id))?;
        Ok(Answer::Now(BookmarkReply::Ok { value: () }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_offers_to_bookmark_the_command_it_opened_on() {
        let entries = menu("41".to_owned());
        assert_eq!(entries[0].label, "Bookmark this command");
        assert!(matches!(
            &entries[0].does,
            Does::Request(sent) if sent.request == "bookmark" && sent.payload == r#"{"id":"41"}"#
        ));
    }
}
