#[allow(dead_code)]
mod mozaic_agenda {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use mozaic_agenda::{
    Accept, AcceptKind, AgendaDrawn, AgendaEvent, Day, DaySet, DaySource, Dismiss, PACKAGE, Panel,
    SetDay, Suggest, SuggestionAccepted, SuggestionMade,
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

fn calendar(today: &Today, title: &str, tomorrow: &str) -> String {
    let compact = |date: &str| date.replace('-', "");
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VEVENT\r\nUID:a\r\nDTSTART:{0}T100000\r\nDTEND:{0}T103000\r\nSUMMARY:{1}\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:z\r\nDTSTART;TZID=America/New_York:{0}T120000\r\nDTEND;TZID=America/New_York:{0}T123000\r\nSUMMARY:Boston\r\nEND:VEVENT\r\nBEGIN:VEVENT\r\nUID:b\r\nDTSTART;VALUE=DATE:{2}\r\nSUMMARY:Offsite\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        compact(&today.date),
        title,
        compact(tomorrow)
    )
}

fn tomorrow_of(today: &Today) -> String {
    let mut parts = today
        .date
        .split('-')
        .map(|part| part.parse::<i64>().unwrap());
    let (year, month, day) = (
        parts.next().unwrap(),
        parts.next().unwrap(),
        parts.next().unwrap(),
    );
    let days = [
        31,
        if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) {
            29
        } else {
            28
        },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let (month, day, year) = if day < days[(month - 1) as usize] {
        (month, day + 1, year)
    } else if month < 12 {
        (month + 1, 1, year)
    } else {
        (1, 1, year + 1)
    };
    format!("{year:04}-{month:02}-{day:02}")
}

fn from_file(set: &DaySet, path: &str) -> bool {
    matches!(&set.from, DaySource::File { value } if value == path)
}

fn file_sets(rig: &Rig, path: &str) -> Vec<DaySet> {
    rig.facts::<DaySet>(PACKAGE)
        .into_iter()
        .filter(|set| from_file(set, path))
        .collect()
}

fn page_says(rig: &Rig, text: &str) -> AgendaDrawn {
    rig.wait_for::<AgendaDrawn>(PACKAGE, |drawn| rig.read(&drawn.blocks.hash).contains(text))
}

fn settings_for(path: &str, fuel: Option<u64>) -> String {
    let mut settings = format!("[extensions.\"mozaic:agenda\"]\nics-files = [{path:?}]\n");
    if let Some(fuel) = fuel {
        settings.push_str(&format!("[folds.\"mozaic:agenda\"]\ncall-fuel = {fuel}\n"));
    }
    settings
}

#[test]
#[ignore = "loads the built agenda extension, which the real tier builds"]
fn a_named_calendar_file_fills_its_days_and_an_unchanged_save_records_nothing() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("work.ics");
    let named = path.display().to_string();
    let today = today_of(&real_date());
    let tomorrow = tomorrow_of(&today);
    std::fs::write(&path, calendar(&today, "Standup", &tomorrow)).unwrap();
    let rig = Rig::with_settings(&["extensions/agenda"], &settings_for(&named, None));
    answer_dates(&rig, 1);

    let first = rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.date == today.date
    });
    assert!(first.events.iter().any(|event| event.title == "Standup"));
    let boston = first
        .events
        .iter()
        .find(|event| event.title.starts_with("Boston"))
        .unwrap_or_else(|| {
            panic!(
                "{:?}",
                first
                    .events
                    .iter()
                    .map(|event| &event.title)
                    .collect::<Vec<_>>()
            )
        });
    assert!(!boston.all_day, "the zone database was not read");
    assert_eq!(first.by, None);
    rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.date == tomorrow
    });
    page_says(&rig, "Calendar file");
    assert_eq!(file_sets(&rig, &named).len(), 2);

    std::fs::write(&path, calendar(&today, "Standup", &tomorrow)).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(2500));
    assert_eq!(file_sets(&rig, &named).len(), 2);

    std::fs::write(&path, calendar(&today, "Planning", &tomorrow)).unwrap();
    rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.events.iter().any(|event| event.title == "Planning")
    });
    assert_eq!(file_sets(&rig, &named).len(), 3);

    let agent = vec![meeting(&today, "m", "Agent meeting", (14, 0), (15, 0))];
    assert_eq!(set_day(&rig, &today, agent), WitResult::Ok { value: 1 });
    let both = match rig.request(
        A,
        &Day {
            date: today.date.clone(),
        },
    ) {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("{value}"),
    };
    assert_eq!(both.len(), 3);
    assert_eq!(
        set_day(&rig, &today, Vec::new()),
        WitResult::Ok { value: 0 }
    );
    let left = match rig.request(
        A,
        &Day {
            date: today.date.clone(),
        },
    ) {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("{value}"),
    };
    assert_eq!(left.len(), 2);
    assert!(left.iter().any(|event| event.title == "Planning"));

    let big = "BEGIN:VCALENDAR\r\n".to_owned() + &"X-FILLER:0123456789\r\n".repeat(280_000);
    std::fs::write(&path, big).unwrap();
    page_says(&rig, "over 5 MB");
    rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.date == today.date && set.events.is_empty()
    });
    std::fs::write(&path, calendar(&today, "Back again", &tomorrow)).unwrap();
    rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.events.iter().any(|event| event.title == "Back again")
    });

    let gone = DaySet {
        date: today.date.clone(),
        events: vec![meeting(
            &today,
            "ics:old",
            "Old file event",
            (9, 0),
            (9, 30),
        )],
        from: DaySource::File {
            value: "/removed/old.ics".to_owned(),
        },
        by: None,
    };
    rig.log(PACKAGE, &gone);
    assert_eq!(
        set_day(&rig, &today, Vec::new()),
        WitResult::Ok { value: 0 }
    );
    rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, "/removed/old.ics") && set.events.is_empty()
    });
}

#[test]
#[ignore = "loads the built agenda extension, which the real tier builds"]
fn a_calendar_near_the_size_cap_is_read_in_slices_and_the_reactor_keeps_answering() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("big.ics");
    let named = path.display().to_string();
    let today = today_of(&real_date());
    let compact = today.date.replace('-', "");
    let mut text = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\n");
    let mut number = 0;
    while text.len() < 4_900_000 {
        let (year, month, day) = (2019 + number % 6, number % 12 + 1, number % 27 + 1);
        let recurring = if number % 40 == 0 {
            "RRULE:FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR\r\n"
        } else {
            ""
        };
        let start = if number % 25 == 0 {
            format!("{compact}T09{:02}00", number % 60)
        } else {
            format!("{year}{month:02}{day:02}T100000Z")
        };
        text.push_str(&format!(
            "BEGIN:VEVENT\r\nUID:event-{number}@example.com\r\nDTSTART:{start}\r\nDTEND:{start}\r\n{recurring}SUMMARY:Event {number}\r\nLOCATION:Somewhere {number}\r\nDESCRIPTION:{}\r\nEND:VEVENT\r\n",
            "Lorem ipsum dolor sit amet. ".repeat(8)
        ));
        number += 1;
    }
    text.push_str("END:VCALENDAR\r\n");
    assert!(text.len() < 5 << 20);
    std::fs::write(&path, &text).unwrap();
    let rig = Rig::with_settings(&["extensions/agenda"], &settings_for(&named, Some(FUEL)));
    answer_dates(&rig, 1);
    let set = rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.date == today.date
    });
    assert!(set.events.len() > 5);
    assert!(
        rig.facts::<DaySet>(PACKAGE)
            .iter()
            .all(|set| set.events.len() <= 60)
    );

    let folded = " aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\r\n"
        .repeat(70_000);
    let long = format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:long\r\nDTSTART:{compact}T120000\r\nDESCRIPTION:start\r\n{folded}SUMMARY:Long one\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    );
    std::fs::write(&path, long).unwrap();
    rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.events.iter().any(|event| event.title == "Long one")
    });

    let one_line = format!(
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nUID:wide\r\nDTSTART:{compact}T130000\r\nDESCRIPTION:{}\r\nSUMMARY:Wide one\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n",
        "z".repeat(4_900_000)
    );
    std::fs::write(&path, one_line).unwrap();
    rig.wait_for::<DaySet>(PACKAGE, |set| {
        from_file(set, &named) && set.events.iter().any(|event| event.title == "Wide one")
    });
    assert_eq!(
        set_day(&rig, &today, Vec::new()),
        WitResult::Ok { value: 0 }
    );
}

const FUEL: u64 = 25_000_000;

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
