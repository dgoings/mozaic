use std::cell::RefCell;
use std::collections::HashSet;

use mozaic_agent::{Prompt, PromptReply};
use mozaic_terminal::Sessions;
use mozaic_todo::{Add, AddReply, TodoFrom};

use crate::drawing;
use crate::mozaic_agenda::{
    AcceptKind, FindSuggestion, FoundSuggestion, PACKAGE, SuggestionAccepted, SuggestionState,
    Waiting,
};

thread_local! {
    static ACCEPTING: RefCell<HashSet<String>> = RefCell::new(HashSet::new());
}

struct Holding(String);

impl Holding {
    fn take(id: &str) -> Option<Self> {
        ACCEPTING
            .with_borrow_mut(|held| held.insert(id.to_owned()))
            .then(|| Holding(id.to_owned()))
    }
}

impl Drop for Holding {
    fn drop(&mut self) {
        ACCEPTING.with_borrow_mut(|held| held.remove(&self.0));
    }
}

pub fn told(text: &str) -> String {
    format!("Your suggestion was accepted: {text}. Do it now.")
}

fn found(id: &str) -> Result<Option<FoundSuggestion>, String> {
    mozaic_reactor::query(PACKAGE, &FindSuggestion { id: id.to_owned() })
}

async fn added(text: &str) -> Result<(), String> {
    let add = Add {
        text: text.to_owned(),
        due: None,
        from: Some(TodoFrom::Suggestion),
    };
    match mozaic_reactor::request(mozaic_todo::PACKAGE, &add).await {
        Ok(AddReply::Ok { .. }) => Ok(()),
        Ok(AddReply::Err { value }) => Err(format!("Todo didn't add it: {value}")),
        Err(reason) => Err(format!("Todo didn't add it: {reason}")),
    }
}

fn session_folder(terminal: &str) -> Option<String> {
    let sessions = mozaic_reactor::query(terminal, &Sessions { count: 1 }).ok()?;
    sessions
        .into_iter()
        .last()
        .filter(|session| !session.ended)
        .map(|session| session.cwd)
}

async fn told_agent(by: Option<&str>, text: &str) -> Result<(), String> {
    const GONE: &str = "The terminal that made this suggestion is gone, so nothing was sent";
    let terminal = by.ok_or_else(|| GONE.to_owned())?;
    let cwd = session_folder(terminal).ok_or_else(|| GONE.to_owned())?;
    let prompt = Prompt {
        text: told(text),
        cwd,
        attachment: None,
        excerpts: Vec::new(),
    };
    match mozaic_reactor::request(terminal, &prompt).await {
        Ok(PromptReply::Ok { .. }) => Ok(()),
        Ok(PromptReply::Err { value }) => Err(format!("The agent didn't take it: {value}")),
        Err(reason) => Err(format!("The agent didn't take it: {reason}")),
    }
}

async fn did(waiting: &Waiting) -> Result<(), String> {
    match &waiting.suggestion.accept {
        AcceptKind::AddTodo { value } => added(value).await,
        AcceptKind::TellAgent { value } => told_agent(waiting.by.as_deref(), value).await,
    }
}

pub async fn accept(id: String, cause: String, now: u64) -> Result<(), String> {
    let waiting = match found(&id)? {
        None => return Err("no suggestion has that id".to_owned()),
        Some(FoundSuggestion {
            state: SuggestionState::Accepted,
            ..
        }) => return Ok(()),
        Some(FoundSuggestion {
            state: SuggestionState::Dismissed,
            ..
        }) => return Err("that suggestion was dismissed".to_owned()),
        Some(FoundSuggestion {
            waiting: Some(waiting),
            ..
        }) => waiting,
        Some(_) => return Err("no suggestion has that id".to_owned()),
    };
    let Some(_held) = Holding::take(&id) else {
        return Ok(());
    };
    did(&waiting).await?;
    let still_open = matches!(
        found(&id)?,
        Some(FoundSuggestion {
            state: SuggestionState::Open,
            ..
        })
    );
    if still_open {
        mozaic_reactor::emit(PACKAGE, &SuggestionAccepted { id }, Some(&cause))?;
        drawing::draw_soon(now).await;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_agent_is_told_the_suggestion_without_anyone_named() {
        assert_eq!(
            told("Book a room for the review"),
            "Your suggestion was accepted: Book a room for the review. Do it now."
        );
    }

    #[test]
    fn a_suggestion_is_held_by_one_accept_at_a_time() {
        let first = Holding::take("s1").unwrap();
        assert!(Holding::take("s1").is_none());
        assert!(Holding::take("s2").is_some());
        drop(first);
        assert!(Holding::take("s1").is_some());
    }
}
