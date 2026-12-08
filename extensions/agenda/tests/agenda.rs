#[allow(dead_code)]
mod mozaic_agenda {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use mozaic_agenda::{
    Accept, AcceptKind, AgendaDrawn, AgendaEvent, Day, DaySet, Dismiss, PACKAGE, Panel, SetDay,
    Suggest, SuggestionAccepted, SuggestionMade,
};
use mozaic_terminal::{SessionEnded, SessionReason, SessionStarted};
use mozaic_test::Rig;
use mozaic_todo::{TodoAdded, TodoFrom, TodoList, Todos};
use mozaic_ui::Block;
use mozaic_wit_json::{U64, WitResult};

const FORMAT: &str = "+%Y-%m-%d %H:%M:%S %z";
const A: &str = "terminal:a";

struct Today {
    date: String,
    start: u64,
}

fn real_date() -> String {
    let output = Command::new("/bin/date").arg(FORMAT).output().unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn today_of(text: &str) -> Today {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut parts = text.split_whitespace();
    let date = parts.next().unwrap().to_owned();
    let into_day: u64 = parts
        .next()
        .unwrap()
        .split(':')
        .zip([3600, 60, 1])
        .map(|(field, unit)| field.parse::<u64>().unwrap() * unit)
        .sum();
    Today {
        date,
        start: now - now % 1000 - into_day * 1000,
    }
}

fn answer_dates(rig: &Rig, count: usize) -> Today {
    let text = real_date();
    for _ in 0..count {
        let date = rig.spawned();
        assert_eq!(date.program, "/bin/date");
        date.send_line(&text);
        date.exit(Some(0));
    }
    today_of(&text)
}

fn meeting(today: &Today, id: &str, title: &str, from: (u64, u64), to: (u64, u64)) -> AgendaEvent {
    let at = |(hour, minute): (u64, u64)| today.start + (hour * 60 + minute) * 60_000;
    AgendaEvent {
        id: id.to_owned(),
        title: title.to_owned(),
        starts: U64(at(from)),
        ends: U64(at(to)),
        all_day: false,
        location: Some("Room 4".to_owned()),
        notes: None,
        link: None,
        prep: None,
    }
}

fn set_day(rig: &Rig, today: &Today, events: Vec<AgendaEvent>) -> WitResult<u32, String> {
    let set = SetDay {
        date: today.date.clone(),
        events,
    };
    rig.request(A, &set)
}

fn suggest(rig: &Rig, text: &str, accept: AcceptKind) -> WitResult<String, String> {
    let suggest = Suggest {
        text: text.to_owned(),
        why: Some("It follows from your day".to_owned()),
        accept,
    };
    rig.request(A, &suggest)
}

fn add_todo(text: &str) -> AcceptKind {
    AcceptKind::AddTodo {
        value: text.to_owned(),
    }
}

fn id_of(reply: WitResult<String, String>) -> String {
    match reply {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("suggesting: {value}"),
    }
}

fn open_todos(rig: &Rig) -> Vec<String> {
    let list: TodoList = rig.query(mozaic_todo::PACKAGE, &Todos {});
    list.open.into_iter().map(|todo| todo.text).collect()
}

#[test]
#[ignore = "loads the built agenda extension, which the real tier builds"]
fn a_day_is_set_drawn_and_replaced_and_an_accepted_todo_suggestion_adds_one_todo_once() {
    let rig = Rig::new(&["extensions/agenda", "extensions/todo"]);
    let today = answer_dates(&rig, 2);

    let day = vec![
        meeting(&today, "r", "Design review", (10, 0), (10, 45)),
        meeting(&today, "l", "Lunch", (12, 0), (13, 0)),
    ];
    assert_eq!(
        set_day(&rig, &today, day.clone()),
        WitResult::Ok { value: 2 }
    );
    assert_eq!(
        set_day(&rig, &today, day.clone()),
        WitResult::Ok { value: 2 }
    );
    let sets = rig.facts::<DaySet>(PACKAGE);
    assert_eq!(sets.len(), 1);
    assert_eq!(sets[0].by.as_deref(), Some(A));
    let drawn = rig.wait_for::<AgendaDrawn>(PACKAGE, |drawn| {
        drawn.date == today.date && rig.read(&drawn.blocks.hash).contains("Lunch")
    });
    assert!(rig.read(&drawn.blocks.hash).contains("Design review"));
    let panel = rig.query(PACKAGE, &Panel {});
    assert!(matches!(&panel[0], Block::Stored(stored) if stored.content == drawn.blocks.hash));
    assert_eq!(rig.facts::<AgendaDrawn>(PACKAGE).len(), 2);

    let other = vec![meeting(&today, "r", "Design review", (10, 0), (10, 45))];
    assert_eq!(set_day(&rig, &today, other), WitResult::Ok { value: 1 });
    assert_eq!(rig.facts::<DaySet>(PACKAGE).len(), 2);
    let read = match rig.request(
        A,
        &Day {
            date: today.date.clone(),
        },
    ) {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("reading the day: {value}"),
    };
    assert_eq!(read.len(), 1);

    let too_many: Vec<AgendaEvent> = (0..61)
        .map(|number| meeting(&today, &number.to_string(), "x", (9, 0), (9, 30)))
        .collect();
    assert!(matches!(
        set_day(&rig, &today, too_many),
        WitResult::Err { value } if value.contains("at most 60")
    ));
    let backwards = vec![meeting(&today, "r", "x", (11, 0), (10, 0))];
    assert!(matches!(
        set_day(&rig, &today, backwards),
        WitResult::Err { .. }
    ));
    assert_eq!(rig.facts::<DaySet>(PACKAGE).len(), 2);

    let book = id_of(suggest(
        &rig,
        "Book a room",
        add_todo("Book a room for the review"),
    ));
    assert_eq!(
        id_of(suggest(
            &rig,
            "Book a room",
            add_todo("Book a room for the review")
        )),
        book
    );
    assert_eq!(rig.facts::<SuggestionMade>(PACKAGE).len(), 1);
    assert_eq!(
        rig.request(PACKAGE, &Accept { id: book.clone() }),
        WitResult::Ok { value: () }
    );
    assert_eq!(
        rig.request(PACKAGE, &Accept { id: book.clone() }),
        WitResult::Ok { value: () }
    );
    assert_eq!(
        rig.request(PACKAGE, &Dismiss { id: book.clone() }),
        WitResult::Ok { value: () }
    );
    assert_eq!(open_todos(&rig), ["Book a room for the review"]);
    let added = rig.facts::<TodoAdded>(mozaic_todo::PACKAGE);
    assert_eq!(added.len(), 1);
    assert_eq!(added[0].todo.from, TodoFrom::Suggestion);
    assert_eq!(rig.facts::<SuggestionAccepted>(PACKAGE).len(), 1);

    let skipped = id_of(suggest(
        &rig,
        "Reply to the invite",
        add_todo("Reply to the invite"),
    ));
    assert_eq!(
        rig.request(
            PACKAGE,
            &Dismiss {
                id: skipped.clone()
            }
        ),
        WitResult::Ok { value: () }
    );
    assert!(matches!(
        rig.request(PACKAGE, &Accept { id: skipped }),
        WitResult::Err { .. }
    ));
    assert_eq!(open_todos(&rig), ["Book a room for the review"]);
    assert_eq!(rig.facts::<SuggestionAccepted>(PACKAGE).len(), 1);

    for number in 0..20 {
        let text = format!("Suggestion {number}");
        id_of(suggest(&rig, &text, add_todo(&text)));
    }
    assert!(matches!(
        suggest(&rig, "One too many", add_todo("One too many")),
        WitResult::Err { value } if value.contains("20 suggestions")
    ));
}

#[test]
#[ignore = "loads the built agenda extension, which the real tier builds"]
fn telling_an_agent_whose_terminal_is_gone_sends_nothing_and_records_nothing() {
    let rig = Rig::new(&["extensions/agenda", "extensions/terminal"]);
    answer_dates(&rig, 1);
    let tell = AcceptKind::TellAgent {
        value: "Prepare the agenda for the review".to_owned(),
    };
    let from_ended = id_of(rig.request(
        "terminal:ended",
        &Suggest {
            text: "Prepare the agenda".to_owned(),
            why: None,
            accept: tell.clone(),
        },
    ));
    rig.log(
        "terminal:ended",
        &SessionStarted {
            shell: "/bin/zsh".into(),
            cwd: "/tmp".into(),
            reason: SessionReason::Started,
        },
    );
    rig.log("terminal:ended", &SessionEnded { exit_code: Some(0) });
    let from_unknown = id_of(rig.request(
        "terminal:never",
        &Suggest {
            text: "Prepare something else".to_owned(),
            why: None,
            accept: tell,
        },
    ));
    for id in [from_ended, from_unknown] {
        assert!(matches!(
            rig.request(PACKAGE, &Accept { id }),
            WitResult::Err { value } if value.contains("is gone")
        ));
    }
    assert!(rig.facts::<SuggestionAccepted>(PACKAGE).is_empty());
}

#[test]
fn no_log_line_names_an_event_or_what_an_agent_sent() {
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut lines = 0;
    for entry in std::fs::read_dir(source).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        for statement in text.split("eprintln!(").skip(1) {
            let statement = statement.split(");").next().unwrap();
            lines += 1;
            for private in [
                "title",
                "notes",
                "location",
                "link",
                "prep",
                "text",
                "why",
                "value",
                "events",
                "suggestion",
            ] {
                assert!(
                    !statement.contains(private),
                    "a log line mentions {private}: {statement}"
                );
            }
        }
    }
    assert!(lines > 0);
}
