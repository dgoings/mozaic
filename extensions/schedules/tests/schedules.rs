#[allow(dead_code)]
mod mozaic_schedules {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use mozaic_schedules::{
    Armed, CatchUp, DailyRule, PACKAGE, Remove, Rule, ScheduleFired, ScheduleSet, Schedules,
    SchedulesArmed, Set,
};
use mozaic_test::Rig;
use mozaic_wit_json::WitResult;

const A: &str = "terminal:a";

fn real_offset() -> (String, i64) {
    let output = Command::new("/bin/date").arg("+%z").output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap().trim().to_owned();
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let minutes = text[1..3].parse::<i64>().unwrap() * 60 + text[3..5].parse::<i64>().unwrap();
    (text, sign * minutes)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
}

fn answer_zone(rig: &Rig) {
    let process = rig.spawned();
    assert_eq!(process.program, "/bin/date");
    assert_eq!(process.args, ["+%z"]);
    process.send_line(&real_offset().0);
    process.exit(Some(0));
}

fn id_of(reply: WitResult<String, String>) -> String {
    match reply {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("setting: {value}"),
    }
}

fn next_minute() -> String {
    let (_, offset) = real_offset();
    let now = now_ms();
    let spare = if now.rem_euclid(60_000) >= 57_000 {
        2
    } else {
        1
    };
    let minute = (now + offset * 60_000).div_euclid(60_000).rem_euclid(1_440) + spare;
    format!("{:02}:{:02}", (minute / 60) % 24, minute % 60)
}

fn set(name: &str, time: &str) -> Set {
    Set {
        id: None,
        name: name.to_owned(),
        rule: Rule::Daily(DailyRule {
            time: time.to_owned(),
            days: Vec::new(),
        }),
        catch_up: None,
    }
}

fn nothing_spawned(rig: &Rig) {
    assert!(
        rig.spawned_within(Duration::from_millis(1_500)).is_none(),
        "a process was started"
    );
}

#[test]
#[ignore = "loads the built schedules extension, which the real tier builds"]
fn with_no_schedules_nothing_runs_and_a_schedule_due_next_minute_fires_once() {
    let rig = Rig::new(&["extensions/schedules"]);
    nothing_spawned(&rig);
    assert!(rig.query(PACKAGE, &Schedules {}).is_empty());

    let time = next_minute();
    let id = id_of(rig.request(A, &set("Standup", &time)));
    answer_zone(&rig);
    let armed = rig.wait_for::<SchedulesArmed>(PACKAGE, |armed| !armed.next.is_empty());
    assert_eq!(armed.next[0].id, id);
    assert_eq!(i64::from(armed.offset_minutes), real_offset().1);

    assert_eq!(
        rig.request(A, &set("Standup", &time)),
        WitResult::Ok { value: id.clone() }
    );
    assert_eq!(rig.facts::<ScheduleSet>(PACKAGE).len(), 1);

    let fired = loop {
        if let Some(process) = rig.spawned_within(Duration::from_secs(1)) {
            assert_eq!(process.program, "/bin/date");
            process.send_line(&real_offset().0);
            process.exit(Some(0));
        }
        let fired = rig.facts::<ScheduleFired>(PACKAGE);
        if !fired.is_empty() {
            break fired;
        }
    };
    assert_eq!(fired.len(), 1);
    assert_eq!(fired[0].id, id);
    assert!(!fired[0].fire.late);
    assert!(fired[0].fire.at.0 >= fired[0].fire.due.0);

    let listed = rig.query(PACKAGE, &Schedules {});
    assert_eq!(listed[0].last.as_ref().unwrap().due, fired[0].fire.due);

    assert_eq!(
        rig.request(A, &Remove { id: id.clone() }),
        WitResult::Ok { value: () }
    );
    assert!(rig.query(PACKAGE, &Schedules {}).is_empty());
    assert!(matches!(
        rig.request(A, &Remove { id }),
        WitResult::Err { .. }
    ));
    let armed = rig.query(PACKAGE, &Armed {}).unwrap();
    assert!(armed.next.is_empty());
    while let Some(process) = rig.spawned_within(Duration::from_millis(1_500)) {
        process.send_line(&real_offset().0);
        process.exit(Some(0));
    }
    nothing_spawned(&rig);
    assert_eq!(rig.facts::<ScheduleFired>(PACKAGE).len(), 1);
}

#[test]
#[ignore = "loads the built schedules extension, which the real tier builds"]
fn a_schedule_is_refused_when_its_rule_is_wrong_or_twenty_are_set_and_replacing_keeps_the_id() {
    let rig = Rig::new(&["extensions/schedules"]);
    let bad = Set {
        rule: Rule::Every { value: 1 },
        ..set("Quick", "07:00")
    };
    assert!(matches!(rig.request(A, &bad), WitResult::Err { .. }));
    assert!(matches!(
        rig.request(A, &set("Bad time", "7am")),
        WitResult::Err { .. }
    ));
    let first = id_of(rig.request(A, &set("Morning", "07:00")));
    answer_zone(&rig);
    let replaced = Set {
        id: Some(first.clone()),
        catch_up: Some(CatchUp::Skip),
        ..set("Morning", "08:00")
    };
    assert_eq!(rig.request(A, &replaced), WitResult::Ok { value: first });
    answer_zone(&rig);
    let listed = rig.query(PACKAGE, &Schedules {});
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].schedule.catch_up, CatchUp::Skip);
    for number in 1..20 {
        id_of(rig.request(A, &set(&format!("Schedule {number}"), "09:00")));
    }
    assert!(matches!(
        rig.request(A, &set("One too many", "09:00")),
        WitResult::Err { value } if value.contains("20")
    ));
    assert_eq!(rig.query(PACKAGE, &Schedules {}).len(), 20);
}
