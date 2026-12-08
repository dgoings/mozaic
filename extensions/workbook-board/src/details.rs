use mozaic_ui::{Badge, Block, BylinePart, Card, Headline};

use crate::tasks::Shown;

pub const MOST_DESCRIPTION: usize = 20_000;
pub const MOST_COMMENT: usize = 5_000;
pub const MOST_COMMENTS: usize = 30;

fn cut(text: &str, longest: usize) -> String {
    if text.chars().count() <= longest {
        return text.to_owned();
    }
    let kept: String = text.chars().take(longest - 1).collect();
    format!("{}…", kept.trim_end())
}

fn badge(text: &str) -> Badge {
    Badge {
        text: text.to_owned(),
        tone: None,
        color: None,
    }
}

fn card(person: Option<&str>, title: Option<&str>, said: Option<&str>) -> Block {
    Block::Card(Card {
        holds: 1,
        person: person.map(str::to_owned),
        title: title.map(str::to_owned),
        path: None,
        said: said.map(str::to_owned),
        badges: Vec::new(),
        label: None,
        color: None,
        actions: Vec::new(),
        rail: false,
    })
}

fn headline(shown: &Shown) -> Block {
    let priority = shown
        .priority
        .as_deref()
        .filter(|priority| !priority.is_empty())
        .map(|priority| BylinePart::Text {
            value: format!("{priority} priority"),
        });
    let labels = shown
        .labels
        .iter()
        .map(|label| BylinePart::Badge(badge(label)));
    Block::Headline(Headline {
        title: shown.title.clone(),
        number: None,
        crumb: None,
        icon: None,
        state: (!shown.status.is_empty()).then(|| badge(&shown.status)),
        byline: priority.into_iter().chain(labels).collect(),
        primary: None,
        actions: Vec::new(),
        menu: Vec::new(),
        band: false,
    })
}

pub fn blocks(shown: &Shown) -> Vec<Block> {
    let mut blocks = vec![headline(shown)];
    if shown.description.trim().is_empty() {
        blocks.push(Block::Text {
            value: "No description.".to_owned(),
        });
    } else {
        blocks.push(card(None, Some("Description"), None));
        blocks.push(Block::Markdown {
            value: cut(&shown.description, MOST_DESCRIPTION),
        });
    }
    let count = shown.comment_count();
    if count > 0 {
        blocks.push(Block::Heading {
            value: format!("Comments ({count})"),
        });
    }
    let skipped = count.saturating_sub(MOST_COMMENTS);
    for (author, body, written) in shown.comments().skip(skipped) {
        let person = (!author.is_empty()).then_some(author);
        let said = written.get(..10).filter(|_| written.is_char_boundary(10));
        blocks.push(card(person, person.is_none().then_some("Comment"), said));
        blocks.push(Block::Markdown {
            value: cut(body, MOST_COMMENT),
        });
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tasks::{Answered, shown};

    const SHOWN: &str = r#"{"format":"workbook.result","version":1,"command":"show","data":{
        "id":"EX-1","title":"Write the parser","status":"in-progress","priority":"high",
        "description":"Read **the JSON**.","labels":["board"],
        "comments":[{"id":"c1","author":"ada@example.com","body":"First thought.","createdAt":"2026-12-08T09:30:00Z"},
                    {"id":"c2","author":"","body":"Second."}]}}"#;

    fn read(text: &str) -> Shown {
        match shown(text.as_bytes()) {
            Ok(Answered::Read(shown)) => shown,
            other => panic!("the task reads: {other:?}"),
        }
    }

    #[test]
    fn a_task_draws_as_a_headline_its_description_and_each_comment() {
        let blocks = blocks(&read(SHOWN));
        let [
            Block::Headline(headline),
            Block::Card(description),
            Block::Markdown { value: text },
            Block::Heading { value: heading },
            Block::Card(first),
            Block::Markdown { value: first_body },
            Block::Card(second),
            Block::Markdown { value: second_body },
        ] = blocks.as_slice()
        else {
            panic!("the blocks: {blocks:?}");
        };
        assert_eq!(headline.title, "Write the parser");
        assert_eq!(
            headline.state.as_ref().map(|state| state.text.as_str()),
            Some("in-progress")
        );
        assert!(
            matches!(&headline.byline[0], BylinePart::Text { value } if value == "high priority")
        );
        assert_eq!(description.title.as_deref(), Some("Description"));
        assert_eq!(text, "Read **the JSON**.");
        assert_eq!(heading, "Comments (2)");
        assert_eq!(first.person.as_deref(), Some("ada@example.com"));
        assert_eq!(first.said.as_deref(), Some("2026-12-08"));
        assert_eq!(first_body, "First thought.");
        assert_eq!(second.person, None);
        assert_eq!(second.title.as_deref(), Some("Comment"));
        assert_eq!(second_body, "Second.");
    }

    #[test]
    fn a_long_description_and_a_long_thread_are_cut_to_what_a_pop_up_holds() {
        let mut shown = read(SHOWN);
        shown.description = "d".repeat(MOST_DESCRIPTION + 500);
        let blocks = blocks(&shown);
        let Block::Markdown { value } = &blocks[2] else {
            panic!("the description: {blocks:?}");
        };
        assert_eq!(value.chars().count(), MOST_DESCRIPTION);
        assert!(value.ends_with('…'));
        let thread: Vec<String> = (0..MOST_COMMENTS + 4)
            .map(|at| format!(r#"{{"author":"a","body":"{at}"}}"#))
            .collect();
        let text = format!(
            r#"{{"format":"workbook.result","data":{{"title":"t","status":"s","comments":[{}]}}}}"#,
            thread.join(",")
        );
        let blocks = blocks_of(&text);
        assert_eq!(blocks.len(), 2 + 1 + MOST_COMMENTS * 2);
        assert!(matches!(&blocks[4], Block::Markdown { value } if value == "4"));
    }

    fn blocks_of(text: &str) -> Vec<Block> {
        blocks(&read(text))
    }
}
