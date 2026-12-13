use mozaic_test::Rig;
use mozaic_threads::{ReplyThread, ResolveThread, StartThread, ThreadStarted, Threads};
use mozaic_ui::Selection;
use mozaic_wit_json::WitResult;

fn selection(text: &str) -> Selection {
    Selection {
        panel: "file:1".to_owned(),
        path: Some("/a.rs".to_owned()),
        first_line: Some(4),
        last_line: Some(4),
        text: text.to_owned(),
        url: None,
        title: None,
        entry: None,
        about: Some("mozaic:file".to_owned()),
        key: Some("mozaic:file|/a.rs".to_owned()),
        picture: None,
    }
}

const STREAM: &str = "thread:mozaic:file|/a.rs";

#[test]
#[ignore = "loads the built threads extension, which the real tier builds"]
fn a_thread_starts_on_what_the_panel_shows_and_collects_replies() {
    let rig = Rig::new(&["extensions/threads"]);
    let started = rig.request(
        "file:1",
        &StartThread {
            selection: selection("resolve_path"),
            text: "Why this order?".to_owned(),
        },
    );
    assert!(matches!(started, WitResult::Ok { .. }));
    let fact: ThreadStarted = rig.wait_for(STREAM, |_| true);
    assert_eq!(fact.quote, "resolve_path");
    assert_eq!(fact.line, Some(4));
    assert_eq!(fact.author, "You");
    let threads = rig.query(STREAM, &Threads {});
    assert_eq!(threads.len(), 1);
    let id = threads[0].id.clone();
    let replied = rig.request(
        STREAM,
        &ReplyThread {
            thread: id.clone(),
            text: "Thanks".to_owned(),
        },
    );
    assert!(matches!(replied, WitResult::Ok { .. }));
    rig.request(STREAM, &ResolveThread { thread: id });
    let threads = rig.query(STREAM, &Threads {});
    assert_eq!(threads[0].comments.len(), 2);
    assert!(threads[0].resolved);
}

#[test]
#[ignore = "loads the built threads extension, which the real tier builds"]
fn nothing_to_quote_or_no_words_is_refused() {
    let rig = Rig::new(&["extensions/threads"]);
    let mut bare = selection("");
    bare.title = None;
    let refused = rig.request(
        "file:1",
        &StartThread {
            selection: bare,
            text: "Hello".to_owned(),
        },
    );
    assert!(matches!(refused, WitResult::Err { .. }));
    let empty = rig.request(
        "file:1",
        &StartThread {
            selection: selection("x"),
            text: "  ".to_owned(),
        },
    );
    assert!(matches!(empty, WitResult::Err { .. }));
}
