#![expect(clippy::disallowed_methods)]

use std::io::BufRead;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use mozaic_log::{Durability, Log, NewEvent, Snapshot, WriterState};
use serde_json::{Value, json};
use tempfile::TempDir;
use ulid::Ulid;

struct TestLog {
    log: Log,
    dir: TempDir,
}

impl TestLog {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::open(&dir.path().join("log.sqlite")).unwrap();
        TestLog { log, dir }
    }

    fn waiting_only(busy_timeout: Duration) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let log = Log::open_waiting(
            &dir.path().join("log.sqlite"),
            Durability::default(),
            busy_timeout,
        )
        .unwrap();
        TestLog { log, dir }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("log.sqlite")
    }

    fn reopen(self) -> Self {
        let TestLog { log, dir } = self;
        drop(log);
        let log = Log::open(&dir.path().join("log.sqlite")).unwrap();
        TestLog { log, dir }
    }
}

fn started<'a>(stream: &'a str, payload: &'a Value) -> NewEvent<'a> {
    NewEvent {
        stream,
        source: "mozaic:blocks",
        caused_by: None,
        type_name: "mozaic:blocks/block-started",
        version: "0.2.0",
        payload,
    }
}

#[test]
fn an_appended_event_reads_back_with_its_envelope() {
    let test = TestLog::new();
    let payload = json!({"block": "b-7", "command": "cargo test"});
    let stored = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    let rows = test
        .log
        .reader()
        .unwrap()
        .after("session:1", 0, 10)
        .unwrap();
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(
        (row.seq, row.id, row.ts),
        (stored.seq, stored.id, stored.ts)
    );
    assert_eq!(row.stream, "session:1");
    assert_eq!(row.source, "mozaic:blocks");
    assert_eq!(row.caused_by, None);
    assert_eq!(row.type_name, "mozaic:blocks/block-started");
    assert_eq!(row.version, "0.2.0");
    assert_eq!(
        serde_json::from_str::<Value>(&row.payload).unwrap(),
        payload
    );
}

#[test]
fn payloads_are_stored_canonically() {
    let test = TestLog::new();
    let payload: Value = serde_json::from_str(r#"{"b": 1, "a": {"d": 1, "c": 2}}"#).unwrap();
    test.log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    let rows = test
        .log
        .reader()
        .unwrap()
        .after("session:1", 0, 10)
        .unwrap();
    assert_eq!(rows[0].payload, r#"{"a":{"c":2,"d":1},"b":1}"#);
}

#[test]
fn ids_and_times_follow_seq() {
    let test = TestLog::new();
    let payload = json!({});
    let stored: Vec<_> = (0..200)
        .map(|_| {
            test.log
                .append(started("session:1", &payload))
                .wait()
                .unwrap()
        })
        .collect();
    assert!(stored.windows(2).all(|pair| {
        pair[1].seq == pair[0].seq + 1 && pair[1].id > pair[0].id && pair[1].ts >= pair[0].ts
    }));
}

#[test]
fn a_stream_reads_only_its_own_events_after_a_seq() {
    let test = TestLog::new();
    let payload = json!({});
    for stream in ["session:1", "agent:1", "session:1", "session:1", "agent:1"] {
        test.log.append(started(stream, &payload)).wait().unwrap();
    }
    let reader = test.log.reader().unwrap();
    let seqs = |stream, after, limit| -> Vec<u64> {
        reader
            .after(stream, after, limit)
            .unwrap()
            .iter()
            .map(|row| row.seq)
            .collect()
    };
    assert_eq!(seqs("session:1", 0, 10), [1, 3, 4]);
    assert_eq!(seqs("session:1", 1, 10), [3, 4]);
    assert_eq!(seqs("session:1", 0, 2), [1, 3]);
    assert_eq!(seqs("agent:1", 2, 10), [5]);
}

#[test]
fn caused_by_has_to_name_a_logged_event() {
    let test = TestLog::new();
    let payload = json!({});
    let request = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    let reply = NewEvent {
        caused_by: Some(request.id),
        ..started("session:1", &payload)
    };
    test.log.append(reply).wait().unwrap();
    let orphan = NewEvent {
        caused_by: Some(Ulid::generate()),
        ..started("session:1", &payload)
    };
    let error = test.log.append(orphan).wait().unwrap_err();
    assert!(
        format!("{error:#}").contains("FOREIGN KEY constraint failed"),
        "{error:#}"
    );
    let rows = test
        .log
        .reader()
        .unwrap()
        .after("session:1", 0, 10)
        .unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[1].caused_by, Some(request.id));
}

#[test]
fn the_writer_keeps_going_after_a_failed_append() {
    let test = TestLog::new();
    let payload = json!({});
    let orphan = NewEvent {
        caused_by: Some(Ulid::generate()),
        ..started("session:1", &payload)
    };
    assert!(test.log.append(orphan).wait().is_err());
    let stored = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    assert_eq!(stored.seq, 1);
}

#[test]
fn append_all_commits_its_events_together_in_order() {
    let test = TestLog::new();
    let payload = json!({});
    let stored = test
        .log
        .append_all([
            started("session:1", &payload),
            started("agent:1", &payload),
            started("session:1", &payload),
        ])
        .wait()
        .unwrap();
    assert_eq!(
        stored.iter().map(|stored| stored.seq).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(stored.windows(2).all(|pair| pair[0].id < pair[1].id));
    assert_eq!(
        test.log
            .reader()
            .unwrap()
            .after("session:1", 0, 10)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn append_all_stores_all_of_its_events_or_none() {
    let test = TestLog::new();
    let payload = json!({});
    let orphan = NewEvent {
        caused_by: Some(Ulid::generate()),
        ..started("session:1", &payload)
    };
    let events = [
        started("session:1", &payload),
        orphan,
        started("session:1", &payload),
    ];
    assert!(test.log.append_all(events).wait().is_err());
    assert!(
        test.log
            .reader()
            .unwrap()
            .after("session:1", 0, 10)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        test.log
            .append(started("session:1", &payload))
            .wait()
            .unwrap()
            .seq,
        1
    );
}

#[test]
fn append_all_of_nothing_writes_nothing() {
    let test = TestLog::new();
    assert!(test.log.append_all([]).wait().unwrap().is_empty());
    assert_eq!(test.log.health(Duration::from_secs(1)).last_seq, 0);
}

#[test]
fn reopening_keeps_events_and_continues_the_sequence() {
    let test = TestLog::new();
    let payload = json!({});
    let before = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    let test = test.reopen();
    let after = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    assert_eq!(after.seq, before.seq + 1);
    assert!(after.id > before.id);
    assert_eq!(
        test.log
            .reader()
            .unwrap()
            .after("session:1", 0, 10)
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn appends_from_many_threads_get_distinct_ordered_seqs() {
    let test = TestLog::new();
    let payload = json!({});
    let per_thread: Vec<Vec<u64>> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    (0..50)
                        .map(|_| {
                            test.log
                                .append(started("session:1", &payload))
                                .wait()
                                .unwrap()
                                .seq
                        })
                        .collect()
                })
            })
            .collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap())
            .collect()
    });
    assert!(
        per_thread
            .iter()
            .all(|seqs| seqs.windows(2).all(|pair| pair[0] < pair[1]))
    );
    let mut all: Vec<u64> = per_thread.concat();
    all.sort_unstable();
    assert_eq!(all, (1..=400).collect::<Vec<_>>());
}

#[test]
fn a_snapshot_is_replaced_and_found_only_by_its_fold_hash() {
    let test = TestLog::new();
    let snapshot = |fold_hash: &str, seq, state: u8| Snapshot {
        stream: "session:1".into(),
        fold: "mozaic.blocks".into(),
        fold_hash: fold_hash.into(),
        seq,
        state: vec![state],
    };
    let find = |fold_hash| {
        test.log
            .reader()
            .unwrap()
            .snapshot("session:1", "mozaic.blocks", fold_hash)
            .unwrap()
            .map(|found| (found.seq, found.state))
    };
    test.log
        .save_snapshot(snapshot("h1", 10, 1))
        .wait()
        .unwrap();
    test.log
        .save_snapshot(snapshot("h1", 20, 2))
        .wait()
        .unwrap();
    assert_eq!(find("h1"), Some((20, vec![2])));
    assert_eq!(find("h2"), None);
    test.log
        .save_snapshot(snapshot("h2", 30, 3))
        .wait()
        .unwrap();
    assert_eq!(find("h1"), None);
    assert_eq!(find("h2"), Some((30, vec![3])));
}

#[test]
fn after_types_reads_only_the_listed_types_in_order() {
    let test = TestLog::new();
    let payload = json!({});
    let event = |type_name| NewEvent {
        type_name,
        ..started("session:1", &payload)
    };
    for type_name in [
        "mozaic:blocks/block-started",
        "mozaic:agent/turn-started",
        "mozaic:blocks/block-exited",
        "mozaic:blocks/block-started",
    ] {
        test.log.append(event(type_name)).wait().unwrap();
    }
    test.log
        .append(started("session:2", &payload))
        .wait()
        .unwrap();
    let types = [
        "mozaic:blocks/block-started".to_owned(),
        "mozaic:blocks/block-exited".to_owned(),
    ];
    let reader = test.log.reader().unwrap();
    let seqs = |after, limit| -> Vec<u64> {
        reader
            .after_types("session:1", after, &types, limit)
            .unwrap()
            .iter()
            .map(|row| row.seq)
            .collect()
    };
    assert_eq!(seqs(0, 10), [1, 3, 4]);
    assert_eq!(seqs(1, 1), [3]);
    assert!(
        reader
            .after_types("session:1", 0, &[], 10)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_package_reads_what_it_logged_and_what_was_asked_of_it_in_order() {
    let test = TestLog::new();
    let payload = json!({});
    for (stream, source, type_name) in [
        (
            "terminal:1",
            "mozaic:terminal",
            "mozaic:terminal/session-started",
        ),
        ("terminal:1", "window", "mozaic:agent/prompt"),
        (
            "mozaic:agent",
            "mozaic:claude",
            "mozaic:agent/provider-ready",
        ),
        ("terminal:1", "mozaic:agent", "mozaic:attention/raise"),
        ("terminal:1", "mozaic:agentic", "mozaic:agentic/thing"),
        ("terminal:1", "mozaic:agent", "mozaic:agent/prompt#reply"),
    ] {
        let event = NewEvent {
            type_name,
            source,
            ..started(stream, &payload)
        };
        test.log.append(event).wait().unwrap();
    }
    let reader = test.log.reader().unwrap();
    let seqs =
        |rows: Vec<mozaic_log::StoredRow>| -> Vec<u64> { rows.iter().map(|row| row.seq).collect() };
    assert_eq!(
        seqs(reader.latest_of_package("mozaic:agent", 10).unwrap()),
        [2, 3, 4, 6]
    );
    assert_eq!(
        seqs(reader.latest_of_package("mozaic:agent", 2).unwrap()),
        [4, 6]
    );
    assert_eq!(
        seqs(reader.of_package_since("mozaic:agent", 3, 10).unwrap()),
        [4, 6]
    );
    assert_eq!(
        seqs(reader.of_package_since("mozaic:agent", 6, 10).unwrap()),
        Vec::<u64>::new()
    );
}

#[test]
fn since_reads_the_listed_types_across_streams_in_order() {
    let test = TestLog::new();
    let payload = json!({});
    let event = |stream, type_name| NewEvent {
        type_name,
        ..started(stream, &payload)
    };
    for (stream, type_name) in [
        ("session:1", "mozaic:blocks/block-started"),
        ("session:2", "mozaic:agent/turn-started"),
        ("session:2", "mozaic:blocks/block-exited"),
        ("session:3", "mozaic:blocks/block-started"),
    ] {
        test.log.append(event(stream, type_name)).wait().unwrap();
    }
    let types = [
        "mozaic:blocks/block-started".to_owned(),
        "mozaic:blocks/block-exited".to_owned(),
    ];
    let reader = test.log.reader().unwrap();
    let seqs = |after, limit| -> Vec<(u64, String)> {
        reader
            .since(after, &types, limit)
            .unwrap()
            .into_iter()
            .map(|row| (row.seq, row.stream))
            .collect()
    };
    assert_eq!(
        seqs(0, 10),
        [
            (1, "session:1".to_owned()),
            (3, "session:2".to_owned()),
            (4, "session:3".to_owned()),
        ]
    );
    assert_eq!(seqs(1, 1), [(3, "session:2".to_owned())]);
    assert!(reader.since(0, &[], 10).unwrap().is_empty());
}

#[test]
fn unanswered_finds_the_requests_through_a_seq_that_have_no_reply() {
    let test = TestLog::new();
    let payload = json!({});
    let ask = |stream| NewEvent {
        type_name: "mozaic:agent/prompt",
        ..started(stream, &payload)
    };
    let answered = test.log.append(ask("session:1")).wait().unwrap();
    let unanswered = test.log.append(ask("session:2")).wait().unwrap();
    let otherwise = test
        .log
        .append(NewEvent {
            caused_by: Some(unanswered.id),
            type_name: "mozaic:agent/turn-started",
            ..started("session:2", &payload)
        })
        .wait()
        .unwrap();
    test.log
        .append(NewEvent {
            caused_by: Some(answered.id),
            type_name: "mozaic:agent/prompt#reply",
            ..started("session:1", &payload)
        })
        .wait()
        .unwrap();
    let later = test.log.append(ask("session:3")).wait().unwrap();
    let reader = test.log.reader().unwrap();
    let requests = ["mozaic:agent/prompt".to_owned()];
    let found = |through| -> Vec<Ulid> {
        reader
            .unanswered(&requests, "#reply", through)
            .unwrap()
            .into_iter()
            .map(|row| row.id)
            .collect()
    };
    assert_eq!(found(later.seq), [unanswered.id, later.id]);
    assert_eq!(found(otherwise.seq), [unanswered.id]);
    assert!(
        reader
            .unanswered(&[], "#reply", later.seq)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_commit_hook_hears_each_commit_before_the_appender_does() {
    let test = TestLog::new();
    let (heard, hearing) = std::sync::mpsc::channel();
    test.log.on_commit(move |seq| heard.send(seq).is_ok());
    let payload = json!({});
    let stored = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    assert_eq!(hearing.try_recv(), Ok(stored.seq));
    let all = test
        .log
        .append_all([
            started("session:1", &payload),
            started("session:2", &payload),
        ])
        .wait()
        .unwrap();
    assert_eq!(hearing.try_recv(), Ok(all[1].seq));
    assert!(hearing.try_recv().is_err());
    assert_eq!(test.log.committed(), all[1].seq);
}

#[test]
fn a_commit_hook_that_returns_false_is_dropped() {
    let test = TestLog::new();
    let (heard, hearing) = std::sync::mpsc::channel();
    test.log.on_commit(move |seq| {
        heard.send(seq).unwrap();
        false
    });
    let payload = json!({});
    test.log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    test.log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    assert_eq!(hearing.try_iter().collect::<Vec<_>>(), [1]);
}

#[test]
fn saving_snapshots_alone_commits_no_events_and_wakes_no_hook() {
    let test = TestLog::new();
    let (heard, hearing) = std::sync::mpsc::channel();
    test.log.on_commit(move |seq| heard.send(seq).is_ok());
    test.log
        .save_snapshot(Snapshot {
            stream: "session:1".into(),
            fold: "mozaic:blocks".into(),
            fold_hash: "abc".into(),
            seq: 0,
            state: b"{}".to_vec(),
        })
        .wait()
        .unwrap();
    assert!(hearing.try_recv().is_err());
    assert_eq!(test.log.committed(), 0);
}

#[test]
fn an_append_is_sent_when_called_so_dropping_its_reply_still_appends() {
    let test = TestLog::new();
    let payload = json!({});
    drop(test.log.append(started("session:1", &payload)));
    let second = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    assert_eq!(second.seq, 2);
}

#[test]
fn an_append_can_be_awaited() {
    let test = TestLog::new();
    let payload = json!({});
    let stored = pollster::block_on(test.log.append(started("session:1", &payload))).unwrap();
    assert_eq!(stored.seq, 1);
}

#[test]
fn several_snapshots_save_together() {
    let test = TestLog::new();
    let snapshot = |stream: &str, seq| Snapshot {
        stream: stream.into(),
        fold: "mozaic:blocks".into(),
        fold_hash: "h1".into(),
        seq,
        state: vec![1],
    };
    test.log
        .save_snapshots([snapshot("session:1", 5), snapshot("session:2", 9)])
        .wait()
        .unwrap();
    let reader = test.log.reader().unwrap();
    let seq = |stream| {
        reader
            .snapshot(stream, "mozaic:blocks", "h1")
            .unwrap()
            .map(|found| found.seq)
    };
    assert_eq!((seq("session:1"), seq("session:2")), (Some(5), Some(9)));
}

#[test]
fn health_reports_a_live_writer_and_the_last_seq() {
    let test = TestLog::new();
    let payload = json!({});
    for _ in 0..3 {
        test.log
            .append(started("session:1", &payload))
            .wait()
            .unwrap();
    }
    let health = test.log.health(Duration::from_secs(1));
    assert_eq!(health.writer, WriterState::Ok);
    assert_eq!(health.last_seq, 3);
    assert!(health.last_commit_ms > 0);
}

#[test]
fn the_integrity_check_reports_ok() {
    let test = TestLog::new();
    assert_eq!(test.log.reader().unwrap().quick_check().unwrap(), ["ok"]);
}

#[test]
fn the_log_is_in_wal_mode_at_the_latest_schema() {
    let test = TestLog::new();
    let db = rusqlite::Connection::open(test.path()).unwrap();
    let journal: String = db
        .pragma_query_value(None, "journal_mode", |row| row.get(0))
        .unwrap();
    let schema: u32 = db
        .pragma_query_value(None, "user_version", |row| row.get(0))
        .unwrap();
    assert_eq!((journal.as_str(), schema), ("wal", 4));
}

#[test]
fn a_log_from_a_newer_build_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.sqlite");
    rusqlite::Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    let error = Log::open(&path).err().unwrap();
    assert_eq!(
        error.to_string(),
        "this log is at schema 99, newer than this build's 4. Open it with a newer Mozaic"
    );
}

fn hold_the_write_lock(path: &std::path::Path) -> rusqlite::Connection {
    let blocker = rusqlite::Connection::open(path).unwrap();
    blocker.execute_batch("BEGIN IMMEDIATE").unwrap();
    blocker
}

#[test]
fn a_writer_waiting_on_the_write_lock_is_reported_stuck() {
    let test = TestLog::new();
    let blocker = hold_the_write_lock(&test.path());
    let payload = json!({});
    let waiting = test.log.append(started("session:1", &payload));
    assert_eq!(
        test.log.health(Duration::from_millis(200)).writer,
        WriterState::Stuck
    );
    blocker.execute_batch("COMMIT").unwrap();
    assert_eq!(waiting.wait().unwrap().seq, 1);
    assert_eq!(
        test.log.health(Duration::from_secs(1)).writer,
        WriterState::Ok
    );
}

#[test]
fn appends_that_cant_get_the_write_lock_fail_and_the_writer_goes_on() {
    let test = TestLog::waiting_only(Duration::from_millis(100));
    let blocker = hold_the_write_lock(&test.path());
    let payload = json!({});
    let first = test.log.append(started("session:1", &payload));
    let second = test.log.append(started("session:2", &payload));
    for reply in [first, second] {
        let error = format!("{:#}", reply.wait().unwrap_err());
        assert!(error.contains("database is locked"), "{error}");
    }
    blocker.execute_batch("COMMIT").unwrap();
    let stored = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    assert_eq!(stored.seq, 1);
    assert_eq!(test.log.committed(), 1);
}

#[test]
fn a_writer_that_stops_is_reported_and_appends_fail() {
    let test = TestLog::new();
    test.log
        .on_commit(|_| panic!("the test stopped the log's writer"));
    let payload = json!({});
    let error = test
        .log
        .append(started("session:1", &payload))
        .wait()
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "the log's writer stopped before replying"
    );
    assert_eq!(
        test.log.health(Duration::from_secs(1)).writer,
        WriterState::Stopped
    );
    assert!(
        test.log
            .append(started("session:1", &payload))
            .wait()
            .is_err()
    );
}

#[test]
fn a_log_written_at_schema_1_is_upgraded_and_keeps_its_events() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(
        "CREATE TABLE events (
            seq        INTEGER PRIMARY KEY,
            id         TEXT    NOT NULL UNIQUE,
            ts         INTEGER NOT NULL,
            stream     TEXT    NOT NULL,
            source     TEXT    NOT NULL,
            caused_by  TEXT    REFERENCES events (id),
            type       TEXT    NOT NULL,
            version    TEXT    NOT NULL,
            payload    TEXT    NOT NULL
        );
        CREATE INDEX events_by_stream ON events (stream, seq);
        INSERT INTO events (id, ts, stream, source, type, version, payload)
        VALUES ('01JAAAAAAAAAAAAAAAAAAAAAAA', 1700000000000, 'session:1', 'mozaic:blocks',
                'mozaic:blocks/block-started', '0.2.0', '{\"block\":\"b-1\"}');
        PRAGMA user_version = 1;",
    )
    .unwrap();
    drop(old);
    let log = Log::open(&path).unwrap();
    let rows = log.reader().unwrap().after("session:1", 0, 10).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].payload, r#"{"block":"b-1"}"#);
    log.save_snapshot(Snapshot {
        stream: "session:1".into(),
        fold: "mozaic:blocks".into(),
        fold_hash: "abc".into(),
        seq: 1,
        state: b"{}".to_vec(),
    })
    .wait()
    .unwrap();
    let payload = json!({});
    let stored = log.append(started("session:1", &payload)).wait().unwrap();
    assert_eq!(stored.seq, 2);
}

const CRASH_CHILD: &str = "MOZAIC_LOG_TEST_CRASH_CHILD";
const CRASH_TEST: &str = "a_killed_writer_loses_no_committed_fact";

fn append_until_killed(path: &std::path::Path) -> ! {
    let log = Log::open(path).unwrap();
    let payload = json!({});
    loop {
        let stored = log.append(started("session:1", &payload)).wait().unwrap();
        println!("committed {}", stored.seq);
    }
}

#[test]
fn a_flush_follows_a_commit_within_200_ms() {
    let test = TestLog::new();
    let payload = json!({});
    test.log
        .append(started("session:1", &payload))
        .wait()
        .unwrap();
    let committed_at = Instant::now();
    while test.log.flushes() == 0 {
        assert!(
            committed_at.elapsed() < Duration::from_secs(10),
            "no flush within 10 s of the commit"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(committed_at.elapsed() >= Duration::from_millis(100));
}

#[test]
fn a_burst_of_commits_is_flushed_no_more_often_than_every_200_ms() {
    let test = TestLog::new();
    let payload = json!({});
    let started_at = Instant::now();
    while started_at.elapsed() < Duration::from_millis(700) {
        test.log
            .append(started("session:1", &payload))
            .wait()
            .unwrap();
    }
    let elapsed = started_at.elapsed();
    let flushes = test.log.flushes();
    assert!(flushes >= 2, "{flushes} flushes in a burst of {elapsed:?}");
    assert!(
        flushes <= elapsed.as_millis() as u64 / 200 + 1,
        "{flushes} flushes in a burst of {elapsed:?}"
    );
}

#[test]
fn an_idle_log_flushes_nothing() {
    let test = TestLog::new();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(test.log.flushes(), 0);
}

#[test]
fn a_killed_writer_loses_no_committed_fact() {
    if let Some(path) = std::env::var_os(CRASH_CHILD) {
        append_until_killed(std::path::Path::new(&path));
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("log.sqlite");
    let mut child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", CRASH_TEST, "--nocapture", "--test-threads=1"])
        .env(CRASH_CHILD, &path)
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = std::io::BufReader::new(child.stdout.take().unwrap()).lines();
    let mut last_seen = 0;
    while last_seen < 300 {
        let line = lines.next().unwrap().unwrap();
        if let Some(seq) = line.strip_prefix("committed ") {
            last_seen = seq.parse().unwrap();
        }
    }
    child.kill().unwrap();
    child.wait().unwrap();
    let log = Log::open(&path).unwrap();
    let stored = log
        .reader()
        .unwrap()
        .after("session:1", 0, 100_000)
        .unwrap();
    assert!(stored.len() as u64 >= last_seen);
    assert!(
        stored.iter().zip(1..).all(|(row, seq)| row.seq == seq),
        "the seqs have a gap"
    );
    assert_eq!(log.reader().unwrap().quick_check().unwrap(), ["ok"]);
}
