use std::time::Duration;

use mozaic_ui::Selection;

pub enum Place<'a> {
    Selected,
    File {
        path: &'a str,
        first_line: Option<u32>,
        last_line: Option<u32>,
    },
    Page {
        url: &'a str,
        title: Option<&'a str>,
    },
    Block {
        title: &'a str,
    },
    Named(&'a str),
}

impl<'a> Place<'a> {
    pub fn of(selection: &'a Selection) -> Option<Self> {
        let title = selection.title.as_deref().filter(|title| !title.is_empty());
        match (&selection.path, &selection.url, &selection.entry) {
            (Some(path), _, _) => Some(Place::File {
                path,
                first_line: selection.first_line,
                last_line: selection.last_line,
            }),
            (None, Some(url), _) => Some(Place::Page { url, title }),
            (None, None, None) if !selection.text.is_empty() => Some(Place::Selected),
            (None, None, _) => title.map(|title| Place::Block { title }),
        }
    }
}

pub fn fenced(text: &str) -> String {
    let fence = "`".repeat(longest_backticks(text).max(2) + 1);
    format!("{fence}\n{text}\n{fence}")
}

fn longest_backticks(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

pub fn named(place: &Place) -> String {
    match *place {
        Place::Selected => "the text I selected".to_owned(),
        Place::File {
            path,
            first_line: Some(first),
            last_line: Some(last),
        } if first != last => format!("`{path}`, lines {first}–{last}"),
        Place::File {
            path,
            first_line: Some(line),
            ..
        }
        | Place::File {
            path,
            last_line: Some(line),
            ..
        } => format!("`{path}`, line {line}"),
        Place::File { path, .. } => format!("`{path}`"),
        Place::Page {
            url,
            title: Some(title),
        } if !title.is_empty() => format!("{title} ({url})"),
        Place::Page { url, .. } => url.to_owned(),
        Place::Block { title } => format!("“{title}”"),
        Place::Named(name) => name.to_owned(),
    }
}

pub fn excerpt(place: &Place, text: Option<Result<&str, &str>>) -> String {
    let place = named(place);
    match text {
        None => format!("I'm looking at {place}."),
        Some(Ok(text)) => format!("From {place}:\n{}", fenced(text)),
        Some(Err(reason)) => {
            format!("I'm looking at {place}, but its text couldn't be read: {reason}.")
        }
    }
}

pub fn quoted(selection: &Selection) -> Option<String> {
    let text = (!selection.text.is_empty()).then_some(Ok(selection.text.as_str()));
    Place::of(selection).map(|place| excerpt(&place, text))
}

pub fn command(command: &str, cwd: &str, exit_code: Option<i32>) -> String {
    let exit = exit_code.map_or_else(|| "no exit code".to_owned(), |code| format!("exit {code}"));
    format!("`{command}` in {cwd} ({exit})")
}

pub fn took(took: Duration) -> String {
    let seconds = took.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds}s"),
        (0, minutes, seconds) => format!("{minutes}m {seconds:02}s"),
        (hours, minutes, _) => format!("{hours}h {minutes:02}m"),
    }
}

pub fn finished(command: &str, folder: &str, exit_code: Option<i32>, took: Duration) -> String {
    let after = self::took(took);
    match exit_code {
        Some(code) => format!("`{command}` in {folder} finished: exit {code} after {after}"),
        None => format!("`{command}` in {folder} finished after {after}"),
    }
}

pub fn ran(
    command: &str,
    cwd: &str,
    exit_code: Option<i32>,
    output: Result<&str, &str>,
    cut: u32,
) -> String {
    let ran = format!("I ran {}.", self::command(command, cwd, exit_code));
    match output {
        Ok("") => format!("{ran} It printed nothing."),
        Ok(output) => {
            let cut = match cut {
                0 => String::new(),
                1 => ", with 1 line cut".to_owned(),
                cut => format!(", with {cut} lines cut"),
            };
            format!("{ran} Its output{cut}:\n{}", fenced(output))
        }
        Err(reason) => format!("{ran} Its output couldn't be read: {reason}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "/repo/src/app.rs";

    fn file(first_line: Option<u32>, last_line: Option<u32>) -> Place<'static> {
        Place::File {
            path: APP,
            first_line,
            last_line,
        }
    }

    fn selection(text: &str) -> Selection {
        Selection {
            panel: "terminal:1".to_owned(),
            path: None,
            first_line: None,
            last_line: None,
            text: text.to_owned(),
            url: None,
            title: None,
            entry: None,
            about: None,
            key: None,
            picture: None,
        }
    }

    #[test]
    fn a_selection_says_where_it_is_from_in_a_fence_its_text_cant_close() {
        assert_eq!(
            excerpt(&file(Some(3), Some(5)), Some(Ok("fn load() {\n```\n}"))),
            "From `/repo/src/app.rs`, lines 3–5:\n````\nfn load() {\n```\n}\n````"
        );
        assert_eq!(
            excerpt(&file(Some(9), Some(9)), Some(Ok("x"))),
            "From `/repo/src/app.rs`, line 9:\n```\nx\n```"
        );
        assert_eq!(
            excerpt(&Place::Selected, Some(Ok("hello"))),
            "From the text I selected:\n```\nhello\n```"
        );
        assert_eq!(
            excerpt(&file(None, None), None),
            "I'm looking at `/repo/src/app.rs`."
        );
        assert_eq!(
            excerpt(&file(None, None), Some(Err("content `gone` is gone"))),
            "I'm looking at `/repo/src/app.rs`, but its text couldn't be read: content `gone` is gone."
        );
    }

    #[test]
    fn a_page_is_named_by_its_title_and_address_or_its_address_alone() {
        let docs = Place::Page {
            url: "http://localhost:4201/docs",
            title: Some("Docs"),
        };
        assert_eq!(
            excerpt(&docs, None),
            "I'm looking at Docs (http://localhost:4201/docs)."
        );
        let untitled = Place::Page {
            url: "http://localhost:4201/",
            title: None,
        };
        assert_eq!(
            excerpt(&untitled, Some(Ok("Sign in"))),
            "From http://localhost:4201/:\n```\nSign in\n```"
        );
    }

    #[test]
    fn a_block_is_named_by_its_title_and_anything_else_as_its_caller_names_it() {
        assert_eq!(
            excerpt(&Place::Block { title: "npm test" }, None),
            "I'm looking at “npm test”."
        );
        assert_eq!(
            excerpt(&Place::Named("Claude's reply"), Some(Ok("Yes."))),
            "From Claude's reply:\n```\nYes.\n```"
        );
    }

    #[test]
    fn what_you_right_clicked_is_quoted_from_where_it_is() {
        let lines = Selection {
            path: Some("/repo/app.rs".to_owned()),
            first_line: Some(3),
            last_line: Some(5),
            ..selection("fn load()")
        };
        assert_eq!(
            quoted(&lines).as_deref(),
            Some("From `/repo/app.rs`, lines 3–5:\n```\nfn load()\n```")
        );
        let file = Selection {
            path: Some("/repo/app.rs".to_owned()),
            ..selection("")
        };
        assert_eq!(
            quoted(&file).as_deref(),
            Some("I'm looking at `/repo/app.rs`.")
        );
        assert_eq!(
            quoted(&selection("hello")).as_deref(),
            Some("From the text I selected:\n```\nhello\n```")
        );
        let page = |text: &str| Selection {
            url: Some("http://localhost:4201/docs".to_owned()),
            title: Some("Docs".to_owned()),
            ..selection(text)
        };
        assert_eq!(
            quoted(&page("Sign in")).as_deref(),
            Some("From Docs (http://localhost:4201/docs):\n```\nSign in\n```")
        );
        assert_eq!(
            quoted(&page("")).as_deref(),
            Some("I'm looking at Docs (http://localhost:4201/docs).")
        );
        let turn = Selection {
            entry: Some("4".to_owned()),
            title: Some("why does it fail?".to_owned()),
            about: Some("mozaic:agent".to_owned()),
            key: None,
            ..selection("")
        };
        assert_eq!(
            quoted(&turn).as_deref(),
            Some("I'm looking at “why does it fail?”.")
        );
        let untitled = Selection {
            entry: Some("4".to_owned()),
            ..selection("")
        };
        assert_eq!(quoted(&untitled), None);
        let bare = Selection {
            about: Some("mozaic:git".to_owned()),
            key: None,
            ..selection("")
        };
        assert_eq!(quoted(&bare), None);
        let labelled = Selection {
            title: Some("Inbox".to_owned()),
            ..bare
        };
        assert_eq!(
            quoted(&labelled).as_deref(),
            Some("I'm looking at “Inbox”.")
        );
        let selected = Selection {
            title: Some("Inbox".to_owned()),
            ..selection("hello")
        };
        assert_eq!(
            quoted(&selected).as_deref(),
            Some("From the text I selected:\n```\nhello\n```")
        );
    }

    #[test]
    fn a_finished_command_says_where_it_ran_how_it_ended_and_how_long_it_took() {
        assert_eq!(
            finished(
                "scripts/build-wasm",
                "mozaic",
                Some(0),
                Duration::from_secs(227)
            ),
            "`scripts/build-wasm` in mozaic finished: exit 0 after 3m 47s"
        );
        assert_eq!(
            finished("make", "~", None, Duration::from_secs(3723)),
            "`make` in ~ finished after 1h 02m"
        );
        assert_eq!(took(Duration::from_millis(48_900)), "48s");
    }

    #[test]
    fn a_command_says_how_it_ended_then_its_output_in_a_fence() {
        assert_eq!(
            command("npm test", "/repo", Some(1)),
            "`npm test` in /repo (exit 1)"
        );
        assert_eq!(
            ran(
                "cargo test",
                "/repo",
                Some(101),
                Ok("```rust\nfn main() {}\n```"),
                3_120
            ),
            "I ran `cargo test` in /repo (exit 101). Its output, with 3120 lines cut:\n````\n```rust\nfn main() {}\n```\n````"
        );
        assert_eq!(
            ran("cargo test", "/repo", None, Ok("ok"), 1),
            "I ran `cargo test` in /repo (no exit code). Its output, with 1 line cut:\n```\nok\n```"
        );
        assert_eq!(
            ran("cargo test", "/repo", Some(0), Ok(""), 0),
            "I ran `cargo test` in /repo (exit 0). It printed nothing."
        );
        assert_eq!(
            ran(
                "cargo test",
                "/repo",
                Some(1),
                Err("content `abc` is gone"),
                0
            ),
            "I ran `cargo test` in /repo (exit 1). Its output couldn't be read: content `abc` is gone."
        );
    }
}
