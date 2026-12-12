use mozaic_terminal::{Block, Session, SessionReason};
use mozaic_ui::{
    Block as Shown, Does, Entry, Opening, Output, Sent, StreamDivider, StreamEntry, StreamItem,
    StyledRun as Run, Tone,
};
use serde_json::json;

use crate::ran::STOPPED_BY_YOU;

const STOPPED: &str = "stopped when its shell ended";
const INTERRUPT: &str = "\u{3}";

fn entry(label: &str, does: Does) -> Entry {
    Entry {
        label: label.to_owned(),
        description: None,
        current: false,
        does,
        fold: None,
    }
}

fn sent(request: &str, payload: serde_json::Value) -> Sent {
    Sent {
        request: request.to_owned(),
        payload: payload.to_string(),
    }
}

fn styled(block: &Block) -> Option<Vec<Run>> {
    block.styled_command.as_ref().map(|runs| {
        runs.iter()
            .map(|run| Run {
                text: run.text.clone(),
                fg: run.fg,
                bg: run.bg,
                flgs: run.flgs,
                cells: run.cells,
            })
            .collect()
    })
}

fn ended(block: &Block) -> (Tone, String) {
    if block.stopped {
        return (Tone::Warn, "didn't finish".to_owned());
    }
    match block.exit_code {
        Some(0) => (Tone::Ok, "✓".to_owned()),
        Some(code) if STOPPED_BY_YOU.contains(&code) => (Tone::Warn, "interrupted".to_owned()),
        Some(code) => (Tone::Bad, format!("exit {code}")),
        None => (Tone::Idle, "no exit code".to_owned()),
    }
}

fn command(block: &Block) -> StreamEntry {
    let (tone, chip) = ended(block);
    let rerun = entry(
        "Re-run",
        Does::Request(sent("run", json!({ "command": block.command }))),
    );
    let mut menu = vec![
        rerun.clone(),
        entry(
            "Copy command",
            Does::Copy {
                value: block.command.clone(),
            },
        ),
    ];
    let mut body = Vec::new();
    if block.lines > 0 {
        menu.push(entry(
            "Copy output",
            Does::CopyAnswer(sent(
                "output-text",
                json!({ "command": block.block.0.to_string() }),
            )),
        ));
        body.push(Shown::Output(Output {
            pages: block.pages.iter().map(|page| page.hash.clone()).collect(),
            dropped: block.dropped,
        }));
    }
    StreamEntry {
        id: block.block.0.to_string(),
        started_at: block.started_at,
        duration_ms: (!block.stopped).then_some(block.duration_ms),
        folder: Some(block.cwd.clone()),
        title: block.command.clone(),
        styled_title: styled(block),
        sign: None,
        about: Vec::new(),
        tone,
        chip,
        note: block.stopped.then(|| STOPPED.to_owned()),
        body,
        buttons: if block.stopped {
            vec![rerun]
        } else {
            Vec::new()
        },
        menu,
        opens: Opening::AsLeft,
        stop: None,
        counts_to: None,
    }
}

pub fn running(block: &Block) -> StreamEntry {
    StreamEntry {
        id: block.block.0.to_string(),
        started_at: block.started_at,
        duration_ms: None,
        folder: Some(block.cwd.clone()),
        title: block.command.clone(),
        styled_title: styled(block),
        sign: None,
        about: Vec::new(),
        tone: Tone::Idle,
        chip: "running".to_owned(),
        note: None,
        body: Vec::new(),
        buttons: Vec::new(),
        menu: vec![entry(
            "Copy command",
            Does::Copy {
                value: block.command.clone(),
            },
        )],
        opens: Opening::AsLeft,
        stop: Some(sent(
            "send-input",
            json!({ "text": INTERRUPT, "paste": false }),
        )),
        counts_to: None,
    }
}

fn divider(session: &Session) -> StreamItem {
    let label = match session.reason {
        SessionReason::Started => "Shell started",
        SessionReason::Restarted => "Shell restarted",
        SessionReason::Cleared => "Cleared",
    };
    StreamItem::Divider(StreamDivider {
        started_at: session.started_at,
        label: label.to_owned(),
        clears: session.reason == SessionReason::Cleared,
        tone: None,
        hover: None,
    })
}

pub fn items(blocks: &[Block], sessions: &[Session], cut: bool) -> Vec<StreamItem> {
    let oldest = blocks.first().map_or(u64::MAX, |block| block.session.0);
    let first = sessions.first().map(|session| session.session);
    let dividers = sessions.iter().filter(|session| {
        if cut {
            session.session.0 > oldest
        } else {
            Some(session.session) != first || session.reason == SessionReason::Cleared
        }
    });
    let mut items: Vec<(u64, StreamItem)> = dividers
        .map(|session| (session.session.0, divider(session)))
        .chain(
            blocks
                .iter()
                .map(|block| (block.block.0, StreamItem::Entry(command(block)))),
        )
        .collect();
    items.sort_by_key(|(seq, _)| *seq);
    items.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use mozaic_terminal::ContentRef;
    use mozaic_wit_json::U64;

    use super::*;

    fn block(at: u64, session: u64, exit_code: Option<i32>, lines: u32) -> Block {
        Block {
            block: U64(at),
            session: U64(session),
            command: format!("make {at}"),
            cwd: "/repo".into(),
            finished: true,
            stopped: false,
            exit_code,
            duration_ms: U64(1200),
            lines,
            dropped: 0,
            pages: vec![ContentRef {
                hash: format!("page-{at}"),
                bytes: U64(10),
            }],
            styled_command: None,
            started_at: U64(1_000 + at),
        }
    }

    fn session(at: u64, reason: SessionReason) -> Session {
        Session {
            session: U64(at),
            shell: "/bin/zsh".into(),
            cwd: "/repo".into(),
            busy: false,
            ended: false,
            reason,
            started_at: U64(1_000 + at),
        }
    }

    fn shown(items: &[StreamItem]) -> Vec<String> {
        items
            .iter()
            .map(|item| match item {
                StreamItem::Entry(entry) => format!("{} {}", entry.title, entry.chip),
                StreamItem::Divider(divider) => format!("— {}", divider.label),
            })
            .collect()
    }

    #[test]
    fn commands_read_as_entries_between_their_shells_dividers() {
        let sessions = [
            session(1, SessionReason::Started),
            session(5, SessionReason::Restarted),
        ];
        let blocks = [
            block(2, 1, Some(0), 3),
            block(3, 1, Some(2), 0),
            block(6, 5, Some(130), 1),
        ];
        assert_eq!(
            shown(&items(&blocks, &sessions, false)),
            [
                "make 2 ✓",
                "make 3 exit 2",
                "— Shell restarted",
                "make 6 interrupted"
            ]
        );
        let cut = items(&blocks[2..], &sessions, true);
        assert_eq!(shown(&cut), ["make 6 interrupted"]);
    }

    #[test]
    fn a_cleared_shell_says_so_and_clears_what_came_before() {
        let sessions = [session(4, SessionReason::Cleared)];
        let listed = items(&[block(6, 4, Some(0), 1)], &sessions, false);
        let StreamItem::Divider(cleared) = &listed[0] else {
            panic!("{listed:?}");
        };
        assert!(cleared.clears);
    }

    #[test]
    fn an_entry_offers_its_output_and_rerun_and_a_stopped_one_a_rerun_button() {
        let StreamItem::Entry(ran) = &items(&[block(2, 1, Some(0), 3)], &[], false)[0] else {
            panic!();
        };
        let labels: Vec<&str> = ran.menu.iter().map(|each| each.label.as_str()).collect();
        assert_eq!(labels, ["Re-run", "Copy command", "Copy output"]);
        assert!(matches!(&ran.body[0], Shown::Output(output) if output.pages == ["page-2"]));
        assert!(ran.buttons.is_empty());
        let stopped = Block {
            stopped: true,
            lines: 0,
            ..block(3, 1, None, 0)
        };
        let StreamItem::Entry(stopped) = &items(&[stopped], &[], false)[0] else {
            panic!();
        };
        assert_eq!(stopped.chip, "didn't finish");
        assert_eq!(stopped.note.as_deref(), Some(STOPPED));
        assert_eq!(stopped.duration_ms, None);
        assert_eq!(stopped.buttons[0].label, "Re-run");
        assert!(stopped.body.is_empty());
    }
}
