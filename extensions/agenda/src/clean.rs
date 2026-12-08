use std::collections::HashSet;

use mozaic_wit_json::U64;

use crate::limits::{
    DAYS_AROUND, MOST_EVENTS, MOST_ID, MOST_LINK, MOST_LOCATION, MOST_NOTES, MOST_PREP,
    MOST_SUGGESTION, MOST_TELL, MOST_TITLE, MOST_TODO, MOST_WHY,
};
use crate::mozaic_agenda::{AcceptKind, AgendaEvent};
use crate::time::{DAY_MS, day_start};

const SHIFT_SLACK_MS: i64 = 60 * 60 * 1000;
const NO_TITLE: &str = "(no title)";

fn cut(text: String, most: usize) -> String {
    if text.chars().count() <= most {
        return text;
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

pub fn line(text: &str, most: usize) -> String {
    let joined = text.split_whitespace().collect::<Vec<_>>().join(" ");
    cut(
        joined.chars().filter(|char| !char.is_control()).collect(),
        most,
    )
}

fn paragraphs(text: &str, most: usize) -> String {
    let lines: Vec<String> = text
        .lines()
        .map(|line| {
            line.split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .filter(|char| !char.is_control())
                .collect()
        })
        .collect();
    cut(lines.join("\n").trim().to_owned(), most)
}

fn optional(text: Option<String>, clean: impl Fn(&str) -> String) -> Option<String> {
    text.map(|text| clean(&text))
        .filter(|text| !text.is_empty())
}

fn address(text: &str) -> Result<String, String> {
    let text = text.trim();
    let web = text.starts_with("http://") || text.starts_with("https://");
    let plain = !text
        .chars()
        .any(|char| char.is_whitespace() || char.is_control() || "()<>\"\\".contains(char));
    if !web || !plain || text.chars().count() > MOST_LINK {
        return Err(format!(
            "a link is an http or https address of at most {MOST_LINK} characters, with no spaces or brackets"
        ));
    }
    Ok(text.to_owned())
}

fn event(
    number: usize,
    start: i64,
    end: i64,
    slack: i64,
    given: AgendaEvent,
) -> Result<AgendaEvent, String> {
    let id = line(&given.id, MOST_ID);
    if id.is_empty() {
        return Err(format!("event {number} needs an id"));
    }
    let (Ok(starts), Ok(ends)) = (i64::try_from(given.starts.0), i64::try_from(given.ends.0))
    else {
        return Err(format!(
            "event {number}: starts and ends are milliseconds since 1970"
        ));
    };
    if ends < starts {
        return Err(format!("event {number} ends before it starts"));
    }
    if starts < start - slack || starts >= end + slack || ends > end + slack {
        return Err(format!(
            "event {number} isn't on that day in this computer's time zone; its starts and ends are milliseconds since 1970 and the day runs from {} to {}",
            start,
            end - 1
        ));
    }
    let link = match optional(given.link, |link| link.trim().to_owned()) {
        Some(link) => Some(address(&link).map_err(|reason| format!("event {number}: {reason}"))?),
        None => None,
    };
    let title = line(&given.title, MOST_TITLE);
    Ok(AgendaEvent {
        id,
        title: if title.is_empty() {
            NO_TITLE.to_owned()
        } else {
            title
        },
        starts: U64(given.starts.0),
        ends: U64(given.ends.0),
        all_day: given.all_day,
        location: optional(given.location, |text| line(text, MOST_LOCATION)),
        notes: optional(given.notes, |text| paragraphs(text, MOST_NOTES)),
        link,
        prep: optional(given.prep, |text| paragraphs(text, MOST_PREP)),
    })
}

pub fn events(
    date: i64,
    today: i64,
    offset_minutes: i32,
    given: Vec<AgendaEvent>,
) -> Result<Vec<AgendaEvent>, String> {
    if (date - today).abs() > DAYS_AROUND {
        return Err(format!("set a day within {DAYS_AROUND} days of today"));
    }
    if given.len() > MOST_EVENTS {
        return Err(format!(
            "a day has at most {MOST_EVENTS} events and this one has {}; leave out the least important",
            given.len()
        ));
    }
    let start = day_start(date, offset_minutes);
    let end = start + DAY_MS;
    let slack = if date == today { 0 } else { SHIFT_SLACK_MS };
    let mut seen = HashSet::new();
    let mut cleaned = Vec::with_capacity(given.len());
    for (index, one) in given.into_iter().enumerate() {
        let cleaned_one = event(index + 1, start, end, slack, one)?;
        if !seen.insert(cleaned_one.id.clone()) {
            return Err(format!(
                "event {} has an id another event of this day has; ids name events within a day",
                index + 1
            ));
        }
        cleaned.push(cleaned_one);
    }
    cleaned.sort_by(|one, other| {
        (!one.all_day, one.starts.0, one.ends.0, &one.id).cmp(&(
            !other.all_day,
            other.starts.0,
            other.ends.0,
            &other.id,
        ))
    });
    Ok(cleaned)
}

pub struct Suggested {
    pub text: String,
    pub why: Option<String>,
    pub accept: AcceptKind,
}

pub fn suggestion(
    text: &str,
    why: Option<String>,
    accept: AcceptKind,
) -> Result<Suggested, String> {
    let text = line(text, MOST_SUGGESTION);
    if text.is_empty() {
        return Err("a suggestion needs some text".to_owned());
    }
    let accept = match accept {
        AcceptKind::AddTodo { value } => AcceptKind::AddTodo {
            value: counted(&value, MOST_TODO, "the todo")?,
        },
        AcceptKind::TellAgent { value } => AcceptKind::TellAgent {
            value: counted(&value, MOST_TELL, "what to tell you")?,
        },
    };
    Ok(Suggested {
        text,
        why: optional(why, |why| line(why, MOST_WHY)),
        accept,
    })
}

fn counted(text: &str, most: usize, what: &str) -> Result<String, String> {
    let one_line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one_line.is_empty() {
        return Err(format!("{what} needs some text"));
    }
    if one_line.chars().count() > most {
        return Err(format!("{what} is at most {most} characters"));
    }
    Ok(one_line)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::parse_date;

    const TODAY: &str = "2026-12-08";

    fn at(hour: i64, minute: i64) -> u64 {
        let start = day_start(parse_date(TODAY).unwrap(), -300);
        u64::try_from(start + (hour * 60 + minute) * 60_000).unwrap()
    }

    fn meeting(id: &str, from: (i64, i64), to: (i64, i64)) -> AgendaEvent {
        AgendaEvent {
            id: id.to_owned(),
            title: "Design review".to_owned(),
            starts: U64(at(from.0, from.1)),
            ends: U64(at(to.0, to.1)),
            all_day: false,
            location: None,
            notes: None,
            link: None,
            prep: None,
        }
    }

    fn checked(given: Vec<AgendaEvent>) -> Result<Vec<AgendaEvent>, String> {
        let today = parse_date(TODAY).unwrap();
        events(today, today, -300, given)
    }

    #[test]
    fn events_come_back_earliest_first_with_all_day_ones_leading_and_fields_cut() {
        let mut long = meeting("b", (13, 0), (14, 0));
        long.title = format!("  {}  ", "x".repeat(400));
        long.notes = Some(format!("one\n\n  two {}", "y".repeat(900)));
        long.location = Some("  ".to_owned());
        let all_day = AgendaEvent {
            all_day: true,
            ..meeting("c", (0, 0), (24, 0))
        };
        let cleaned = checked(vec![long, meeting("a", (9, 30), (10, 0)), all_day]).unwrap();
        let ids: Vec<&str> = cleaned.iter().map(|event| event.id.as_str()).collect();
        assert_eq!(ids, ["c", "a", "b"]);
        assert_eq!(cleaned[2].title.chars().count(), MOST_TITLE);
        assert!(cleaned[2].title.ends_with('…'));
        assert_eq!(cleaned[2].location, None);
        let notes = cleaned[2].notes.as_deref().unwrap();
        assert!(notes.starts_with("one\n\ntwo y"));
        assert_eq!(notes.chars().count(), MOST_NOTES);
    }

    #[test]
    fn a_day_is_refused_plainly_for_too_many_events_bad_times_other_days_and_repeated_ids() {
        let many: Vec<AgendaEvent> = (0..61)
            .map(|number| meeting(&number.to_string(), (9, 0), (9, 30)))
            .collect();
        assert!(checked(many).unwrap_err().contains("at most 60"));
        let sixty: Vec<AgendaEvent> = (0..60)
            .map(|number| meeting(&number.to_string(), (9, 0), (9, 30)))
            .collect();
        assert_eq!(checked(sixty).unwrap().len(), 60);
        assert!(
            checked(vec![meeting("a", (10, 0), (9, 0))])
                .unwrap_err()
                .contains("ends before it starts")
        );
        let tomorrow = AgendaEvent {
            starts: U64(at(24, 30)),
            ends: U64(at(25, 0)),
            ..meeting("a", (9, 0), (9, 30))
        };
        assert!(
            checked(vec![tomorrow])
                .unwrap_err()
                .contains("isn't on that day")
        );
        let yesterday = AgendaEvent {
            starts: U64(at(0, 0) - 60_000),
            ..meeting("a", (9, 0), (9, 30))
        };
        assert!(checked(vec![yesterday]).is_err());
        assert!(
            checked(vec![
                meeting("a", (9, 0), (9, 30)),
                meeting("a", (11, 0), (11, 30))
            ])
            .unwrap_err()
            .contains("an id another event")
        );
        let today = parse_date(TODAY).unwrap();
        assert!(events(today + 40, today, -300, Vec::new()).is_err());
        assert!(!format!("{:?}", checked(vec![meeting("a", (10, 0), (9, 0))])).contains("Design"));
    }

    #[test]
    fn a_link_is_a_plain_web_address_and_suggestions_are_one_line_within_their_limits() {
        let mut linked = meeting("a", (9, 0), (9, 30));
        linked.link = Some("https://meet.example.com/abc?x=1".to_owned());
        assert_eq!(
            checked(vec![linked.clone()]).unwrap()[0].link.as_deref(),
            Some("https://meet.example.com/abc?x=1")
        );
        for bad in ["javascript:alert(1)", "https://a b", "https://x/(y)"] {
            linked.link = Some(bad.to_owned());
            assert!(checked(vec![linked.clone()]).is_err(), "{bad}");
        }
        let todo = |text: &str| AcceptKind::AddTodo {
            value: text.to_owned(),
        };
        let made = suggestion(
            "  Book\nthe room ",
            Some(" ".to_owned()),
            todo("Book  the room"),
        )
        .unwrap();
        assert_eq!(made.text, "Book the room");
        assert_eq!(made.why, None);
        assert_eq!(made.accept, todo("Book the room"));
        assert!(suggestion(" ", None, todo("x")).is_err());
        assert!(suggestion("x", None, todo(&"y".repeat(301))).is_err());
        assert!(suggestion("x", None, todo(" ")).is_err());
        let tell = AcceptKind::TellAgent {
            value: "z".repeat(501),
        };
        assert!(suggestion("x", None, tell).is_err());
    }
}
