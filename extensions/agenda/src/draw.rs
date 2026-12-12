use mozaic_ui::{
    Action, Badge, Banner, Block, Card, EmptyState, Grouping, ListEntry, Listing, Row,
    SectionHeading, TimelineEvent, Tone,
};

use crate::limits::GAP_MS;
use crate::mozaic_agenda::{AgendaEvent, PACKAGE, Waiting};
use crate::source;
use crate::time::{clock_text, day_start, long_date};

pub const KIND: &str = "agenda-page";
const NOTHING_TODAY: &str = "Nothing scheduled today";
const NOTHING_DETAIL: &str =
    "Your agent reads your calendar with its own tools and sets the day here.";
const EMPTY_ICON: &str = "flag";
const OPEN_STRETCH: &str = "Open, no meetings";
const SUGGESTED: &str = "Suggested by agent";
const WAKE_MIN_MS: i64 = 1_000;
const WAKE_MAX_MS: i64 = 60 * 60 * 1_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Notice {
    pub title: String,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    pub now: i64,
    pub offset: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stands {
    AllDay,
    Past,
    Now,
    Next,
    Later,
}

fn start_of(event: &AgendaEvent) -> i64 {
    i64::try_from(event.starts.0).unwrap_or(i64::MAX)
}

fn end_of(event: &AgendaEvent) -> i64 {
    i64::try_from(event.ends.0).unwrap_or(i64::MAX)
}

fn stands(events: &[AgendaEvent], now: i64) -> Vec<Stands> {
    let next = events
        .iter()
        .position(|event| !event.all_day && start_of(event) > now);
    events
        .iter()
        .enumerate()
        .map(|(index, event)| {
            if event.all_day {
                Stands::AllDay
            } else if end_of(event) <= now {
                Stands::Past
            } else if start_of(event) <= now {
                Stands::Now
            } else if Some(index) == next {
                Stands::Next
            } else {
                Stands::Later
            }
        })
        .collect()
}

pub fn next_boundary(moment: Moment, today: i64, events: &[AgendaEvent]) -> i64 {
    let midnight = day_start(today + 1, moment.offset);
    events
        .iter()
        .filter(|event| !event.all_day)
        .flat_map(|event| [start_of(event), end_of(event)])
        .filter(|boundary| *boundary > moment.now)
        .fold(midnight, i64::min)
}

pub fn wake_in_ms(now: i64, boundary: i64) -> u32 {
    let wait = (boundary - now + WAKE_MIN_MS).clamp(WAKE_MIN_MS, WAKE_MAX_MS);
    u32::try_from(wait).unwrap_or(u32::MAX)
}

fn badge(text: &str, tone: Option<Tone>) -> Badge {
    Badge {
        text: text.to_owned(),
        tone,
        color: None,
    }
}

fn times(event: &AgendaEvent, offset: i32) -> String {
    if event.all_day {
        return "All day".to_owned();
    }
    let (start, end) = (start_of(event), end_of(event));
    if end == start {
        return clock_text(start, offset);
    }
    format!(
        "{} – {}",
        clock_text(start, offset),
        clock_text(end, offset)
    )
}

fn card(event: &AgendaEvent, stands: Stands, offset: i32) -> Vec<Block> {
    let mut badges = Vec::new();
    if let Some(place) = &event.location {
        badges.push(badge(place, None));
    }
    if source::from_file(&event.id) {
        badges.push(badge("Calendar file", None));
    }
    if source::repeats(&event.id) {
        badges.push(badge("Repeats", None));
    }
    match stands {
        Stands::Next => badges.push(badge("Next", Some(Tone::Info))),
        Stands::Now => badges.push(badge("Now", Some(Tone::Ok))),
        Stands::Past => badges.push(badge("Past", Some(Tone::Idle))),
        Stands::AllDay | Stands::Later => {}
    }
    let mut inside = Vec::new();
    if let Some(notes) = &event.notes {
        inside.push(Block::Text {
            value: notes.clone(),
        });
    }
    if let Some(prep) = &event.prep {
        inside.push(Block::Text {
            value: format!("Prep: {prep}"),
        });
    }
    if let Some(link) = &event.link {
        inside.push(Block::Markdown {
            value: format!("[Open the link]({link})"),
        });
    }
    let mut blocks = vec![Block::Card(Card {
        holds: u32::try_from(inside.len()).unwrap_or(u32::MAX),
        person: None,
        title: Some(format!("{} · {}", times(event, offset), event.title)),
        path: None,
        said: None,
        badges,
        label: None,
        color: None,
        actions: Vec::new(),
        rail: true,
    })];
    blocks.extend(inside);
    blocks
}

fn open_stretch(from: i64, to: i64, offset: i32) -> Block {
    Block::Event(TimelineEvent {
        tone: Some(Tone::Idle),
        person: None,
        text: OPEN_STRETCH.to_owned(),
        when: Some(format!(
            "{} – {}",
            clock_text(from, offset),
            clock_text(to, offset)
        )),
    })
}

fn timeline(moment: Moment, events: &[AgendaEvent]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut busy_until: Option<i64> = None;
    for (event, stands) in events.iter().zip(stands(events, moment.now)) {
        if !event.all_day {
            if let Some(until) = busy_until
                && start_of(event) - until >= GAP_MS
            {
                blocks.push(open_stretch(until, start_of(event), moment.offset));
            }
            busy_until = Some(busy_until.map_or(end_of(event), |until| until.max(end_of(event))));
        }
        blocks.extend(card(event, stands, moment.offset));
    }
    blocks
}

fn button(label: &str, request: &str, id: &str) -> Action {
    Action {
        label: label.to_owned(),
        request: format!("{PACKAGE}/{request}"),
        payload: serde_json::json!({ "id": id }).to_string(),
        strm: None,
        confirm: None,
    }
}

fn suggestion(waiting: &Waiting) -> ListEntry {
    let suggestion = &waiting.suggestion;
    ListEntry {
        row: Row {
            tone: None,
            label: suggestion.text.clone(),
            detail: suggestion.why.clone(),
            panel: None,
            at: None,
        },
        actions: vec![
            button("Accept", "accept", &suggestion.id),
            button("Dismiss", "dismiss", &suggestion.id),
        ],
        key: Some(suggestion.id.clone()),
        glyph: None,
        color: None,
        current: false,
        open: None,
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: None,
        controls: Vec::new(),
        badges: Vec::new(),
        edge: None,
        tags: Vec::new(),
        group: None,
        mark: None,
    }
}

fn suggestions(waiting: &[Waiting]) -> Vec<Block> {
    if waiting.is_empty() {
        return Vec::new();
    }
    vec![
        Block::Section(SectionHeading {
            title: SUGGESTED.to_owned(),
            count: Some(waiting.len().to_string()),
            folds: None,
            closed: None,
            sort: None,
            actions: Vec::new(),
        }),
        Block::Listing(Listing {
            entries: waiting.iter().map(suggestion).collect(),
            grouping: Grouping::AsGiven,
            fold_in_front: false,
            empty: None,
            reorder: None,
            stacked: Some(true),
        }),
    ]
}

fn notice(notice: &Notice) -> Block {
    Block::Banner(Banner {
        tone: Tone::Warn,
        title: notice.title.clone(),
        detail: Some(notice.detail.clone()),
        output: None,
        primary: None,
        actions: Vec::new(),
    })
}

pub fn page(
    moment: Moment,
    today: i64,
    events: &[AgendaEvent],
    waiting: &[Waiting],
    notices: &[Notice],
) -> Vec<Block> {
    let mut blocks: Vec<Block> = notices.iter().map(notice).collect();
    if events.is_empty() {
        blocks.push(Block::Empty(EmptyState {
            icon: Some(EMPTY_ICON.to_owned()),
            title: NOTHING_TODAY.to_owned(),
            detail: Some(NOTHING_DETAIL.to_owned()),
            action: None,
        }));
    } else {
        blocks.push(Block::Section(SectionHeading {
            title: "Today".to_owned(),
            count: Some(long_date(today)),
            folds: None,
            closed: None,
            sort: None,
            actions: Vec::new(),
        }));
        blocks.extend(timeline(moment, events));
    }
    blocks.extend(suggestions(waiting));
    blocks
}

#[cfg(test)]
mod tests {
    use mozaic_wit_json::U64;
    use serde_json::{Value, json};

    use super::*;
    use crate::mozaic_agenda::{AcceptKind, Suggestion};
    use crate::time::parse_date;

    const OFFSET: i32 = -300;

    fn today() -> i64 {
        parse_date("2026-12-08").unwrap()
    }

    fn at(hour: i64, minute: i64) -> i64 {
        day_start(today(), OFFSET) + (hour * 60 + minute) * 60_000
    }

    fn event(id: &str, from: (i64, i64), to: (i64, i64)) -> AgendaEvent {
        AgendaEvent {
            id: id.to_owned(),
            title: format!("Event {id}"),
            starts: U64(u64::try_from(at(from.0, from.1)).unwrap()),
            ends: U64(u64::try_from(at(to.0, to.1)).unwrap()),
            all_day: false,
            location: None,
            notes: None,
            link: None,
            prep: None,
        }
    }

    fn moment(hour: i64, minute: i64) -> Moment {
        Moment {
            now: at(hour, minute),
            offset: OFFSET,
        }
    }

    fn drawn(moment: Moment, events: &[AgendaEvent], waiting: &[Waiting]) -> Vec<Value> {
        page(moment, today(), events, waiting, &[])
            .iter()
            .map(|block| serde_json::to_value(block).unwrap())
            .collect()
    }

    fn marks(blocks: &[Value]) -> Vec<(String, Vec<String>)> {
        blocks
            .iter()
            .filter(|block| block["_tag"] == "card")
            .map(|block| {
                let badges = block["badges"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|badge| badge["text"].as_str().unwrap().to_owned())
                    .collect();
                let title = block["title"].as_str().unwrap();
                (title.split(" · ").nth(1).unwrap().to_owned(), badges)
            })
            .collect()
    }

    fn day() -> Vec<AgendaEvent> {
        vec![
            event("past", (8, 0), (8, 30)),
            event("now", (9, 0), (10, 0)),
            event("next", (10, 30), (11, 0)),
            event("later", (15, 0), (16, 0)),
        ]
    }

    #[test]
    fn past_now_next_and_later_events_are_marked_and_times_are_local() {
        let blocks = drawn(moment(9, 30), &day(), &[]);
        assert_eq!(blocks[0]["title"], "Today");
        assert_eq!(blocks[0]["count"], "Tuesday 8 December 2026");
        assert_eq!(
            marks(&blocks),
            [
                ("Event past".to_owned(), vec!["Past".to_owned()]),
                ("Event now".to_owned(), vec!["Now".to_owned()]),
                ("Event next".to_owned(), vec!["Next".to_owned()]),
                ("Event later".to_owned(), Vec::new()),
            ]
        );
        let first = &blocks[1];
        assert_eq!(first["title"], "08:00 – 08:30 · Event past");
        assert_eq!(first["rail"], true);
        let before = drawn(moment(7, 0), &day(), &[]);
        assert_eq!(marks(&before)[0].1, ["Next"]);
        let after = drawn(moment(17, 0), &day(), &[]);
        assert!(marks(&after).iter().all(|(_, badges)| badges == &["Past"]));
        assert_ne!(blocks, drawn(moment(10, 30), &day(), &[]));
        assert_eq!(blocks, drawn(moment(9, 31), &day(), &[]));
    }

    #[test]
    fn a_gap_of_an_hour_or_more_is_called_out_and_a_shorter_one_is_not() {
        let blocks = drawn(moment(7, 0), &day(), &[]);
        let gaps: Vec<&Value> = blocks
            .iter()
            .filter(|block| block["_tag"] == "event")
            .collect();
        assert_eq!(gaps.len(), 1);
        assert_eq!(gaps[0]["text"], "Open, no meetings");
        assert_eq!(gaps[0]["when"], "11:00 – 15:00");
        let exactly_an_hour = [event("a", (8, 0), (8, 30)), event("b", (9, 30), (10, 0))];
        let blocks = drawn(moment(7, 0), &exactly_an_hour, &[]);
        assert_eq!(blocks[2]["when"], "08:30 – 09:30");
        let overlapping = [
            event("a", (9, 0), (12, 0)),
            event("b", (10, 0), (11, 0)),
            event("c", (12, 30), (13, 0)),
        ];
        let blocks = drawn(moment(7, 0), &overlapping, &[]);
        assert_eq!(
            blocks
                .iter()
                .filter(|block| block["_tag"] == "event")
                .count(),
            0
        );
    }

    #[test]
    fn all_day_events_lead_unmarked_and_notes_prep_location_and_link_sit_inside() {
        let mut all_day = event("trip", (0, 0), (24, 0));
        all_day.all_day = true;
        let mut detailed = event("review", (10, 0), (10, 45));
        detailed.location = Some("Room 4".to_owned());
        detailed.notes = Some("Bring the numbers".to_owned());
        detailed.prep = Some("Read the draft".to_owned());
        detailed.link = Some("https://meet.example.com/x".to_owned());
        let blocks = drawn(moment(9, 0), &[all_day, detailed], &[]);
        assert_eq!(blocks[1]["title"], "All day · Event trip");
        assert_eq!(blocks[1]["badges"], json!([]));
        assert_eq!(blocks[1]["holds"], 0);
        assert_eq!(blocks[2]["holds"], 3);
        assert_eq!(blocks[2]["badges"][0]["text"], "Room 4");
        assert_eq!(blocks[2]["badges"][1]["text"], "Next");
        assert_eq!(
            blocks[3],
            json!({ "_tag": "text", "value": "Bring the numbers" })
        );
        assert_eq!(blocks[4]["value"], "Prep: Read the draft");
        assert_eq!(
            blocks[5]["value"],
            "[Open the link](https://meet.example.com/x)"
        );
        assert_eq!(blocks.len(), 6);
    }

    #[test]
    fn an_empty_day_says_so_and_suggestions_list_with_accept_and_dismiss() {
        let waiting = vec![Waiting {
            suggestion: Suggestion {
                id: "s1".to_owned(),
                text: "Book a room".to_owned(),
                why: Some("Review has no room".to_owned()),
                accept: AcceptKind::AddTodo {
                    value: "Book a room".to_owned(),
                },
            },
            by: Some("terminal:a".to_owned()),
            at: U64(0),
        }];
        let blocks = drawn(moment(9, 0), &[], &waiting);
        assert_eq!(blocks[0]["_tag"], "empty");
        assert_eq!(blocks[1]["title"], "Suggested by agent");
        assert_eq!(blocks[1]["count"], "1");
        let rows = &blocks[2]["entries"];
        assert_eq!(rows[0]["row"]["label"], "Book a room");
        assert_eq!(rows[0]["row"]["detail"], "Review has no room");
        assert_eq!(rows[0]["actions"][0]["label"], "Accept");
        assert_eq!(rows[0]["actions"][0]["request"], "mozaic:agenda/accept");
        assert_eq!(rows[0]["actions"][0]["payload"], "{\"id\":\"s1\"}");
        assert_eq!(rows[0]["actions"][1]["label"], "Dismiss");
        assert_eq!(blocks[2]["stacked"], true);
        assert_eq!(
            drawn(moment(9, 0), &day(), &[])
                .iter()
                .filter(|block| block["_tag"] == "listing")
                .count(),
            0
        );
    }

    #[test]
    fn the_next_boundary_is_the_next_start_or_end_else_local_midnight_and_the_wait_is_bounded() {
        let events = day();
        let boundary = |hour, minute| next_boundary(moment(hour, minute), today(), &events);
        assert_eq!(boundary(7, 0), at(8, 0));
        assert_eq!(boundary(8, 0), at(8, 30));
        assert_eq!(boundary(9, 30), at(10, 0));
        assert_eq!(boundary(16, 0), day_start(today() + 1, OFFSET));
        assert_eq!(
            next_boundary(moment(9, 0), today(), &[]),
            day_start(today() + 1, OFFSET)
        );
        let mut all_day = event("trip", (0, 0), (24, 0));
        all_day.all_day = true;
        assert_eq!(
            next_boundary(moment(9, 0), today(), &[all_day]),
            day_start(today() + 1, OFFSET)
        );
        assert_eq!(wake_in_ms(at(9, 0), at(9, 0) + 200), 1_000 + 200);
        assert_eq!(wake_in_ms(at(9, 0), at(9, 0) - 5_000), 1_000);
        assert_eq!(wake_in_ms(at(9, 0), at(9, 30)), 30 * 60_000 + 1_000);
        assert_eq!(wake_in_ms(at(9, 0), at(17, 0)), 3_600_000);
    }
}
