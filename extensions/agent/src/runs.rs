use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::mozaic_agent::{Part, Tool, Turn, TurnStatus};

const COMPLETED: &str = "completed";
const FAILED: &str = "failed";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Does {
    Read,
    Ran,
    Edited,
    Searched,
    Fetched,
    Other,
}

fn does(kind: &str) -> Does {
    match kind {
        "read" => Does::Read,
        "execute" => Does::Ran,
        "edit" | "delete" | "move" => Does::Edited,
        "search" => Does::Searched,
        "fetch" => Does::Fetched,
        _ => Does::Other,
    }
}

fn running(status: &str) -> bool {
    status != COMPLETED && status != FAILED
}

fn blank(part: &Part) -> bool {
    matches!(part, Part::Text { value } if value.trim().is_empty())
}

fn moved(count: &mut u32, adding: bool) {
    *count = if adding {
        count.saturating_add(1)
    } else {
        count.saturating_sub(1)
    };
}

pub fn extension(path: &str) -> Option<String> {
    let mut bare = path;
    while let Some((before, line)) = bare.rsplit_once(':') {
        if line.is_empty() || !line.bytes().all(|byte| byte.is_ascii_digit()) {
            break;
        }
        bare = before;
    }
    let name = bare.rsplit('/').next().unwrap_or(bare);
    let (_, extension) = name.rsplit_once('.')?;
    (!extension.is_empty()).then(|| extension.to_lowercase())
}

/// What one tool call adds to its run's counts, as it stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counted {
    does: Does,
    paths: Vec<String>,
    failed: bool,
    running: bool,
}

impl Counted {
    pub fn of(tool: &Tool) -> Counted {
        let mut paths: Vec<String> = Vec::new();
        for path in tool
            .locations
            .iter()
            .chain(tool.changes.iter().map(|change| &change.path))
        {
            if !paths.contains(path) {
                paths.push(path.clone());
            }
        }
        Counted {
            does: does(&tool.kind),
            paths,
            failed: tool.status == FAILED,
            running: running(&tool.status),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Files {
    named: BTreeMap<String, u32>,
    unnamed: u32,
}

impl Files {
    fn count(&mut self, paths: &[String], adding: bool) {
        if paths.is_empty() {
            moved(&mut self.unnamed, adding);
            return;
        }
        for path in paths {
            let count = self.named.entry(path.clone()).or_default();
            moved(count, adding);
            if *count == 0 {
                self.named.remove(path);
            }
        }
    }

    fn total(&self) -> u32 {
        u32::try_from(self.named.len())
            .unwrap_or(u32::MAX)
            .saturating_add(self.unnamed)
    }
}

/// How many files a run's calls read and edited, each once, how many commands it ran, searches and fetches it made, and the rest, with how many failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub read: u32,
    pub ran: u32,
    pub edited: u32,
    pub searched: u32,
    pub fetched: u32,
    pub other: u32,
    pub failed: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Tally {
    read: Files,
    edited: Files,
    ran: u32,
    searched: u32,
    fetched: u32,
    other: u32,
    failed: u32,
}

impl Tally {
    fn count(&mut self, counted: &Counted, adding: bool) {
        match counted.does {
            Does::Read => self.read.count(&counted.paths, adding),
            Does::Edited => self.edited.count(&counted.paths, adding),
            Does::Ran => moved(&mut self.ran, adding),
            Does::Searched => moved(&mut self.searched, adding),
            Does::Fetched => moved(&mut self.fetched, adding),
            Does::Other => moved(&mut self.other, adding),
        }
        if counted.failed {
            moved(&mut self.failed, adding);
        }
    }
}

/// Tool calls in a row between two things the agent said.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    /// Where it starts among the turn's parts, and where the part after its last call is.
    pub start: usize,
    pub end: usize,
    /// Its first call's place among the turn's tools, the rest following it there.
    pub first: usize,
    pub calls: usize,
    /// Its calls still running while the turn runs, by their place among the turn's tools.
    pub running: Vec<usize>,
    tally: Tally,
}

impl Run {
    pub fn counts(&self) -> Counts {
        let tally = &self.tally;
        Counts {
            read: tally.read.total(),
            ran: tally.ran,
            edited: tally.edited.total(),
            searched: tally.searched,
            fetched: tally.fetched,
            other: tally.other,
            failed: tally.failed,
        }
    }

    pub fn tools<'a>(&self, turn: &'a Turn) -> &'a [Tool] {
        turn.tools
            .get(self.first..self.first + self.calls)
            .unwrap_or_default()
    }

    fn holds(&self, at: usize) -> bool {
        (self.first..self.first + self.calls).contains(&at)
    }

    fn count(&mut self, at: usize, counted: &Counted, adding: bool) {
        self.tally.count(counted, adding);
        if !counted.running {
            return;
        }
        if adding {
            self.running.push(at);
            self.running.sort_unstable();
        } else {
            self.running.retain(|each| *each != at);
        }
    }
}

/// What drawing a turn needs from its tool calls, kept as each one arrives and changes, so drawing a turn costs the same however many it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub runs: Vec<Run>,
    extensions: BTreeMap<String, u32>,
    #[serde(default)]
    written: u32,
}

impl Kept {
    /// Worked out from the whole turn, as keeping it call by call does.
    pub fn of(turn: &Turn) -> Kept {
        let mut kept = Kept::default();
        let mut at = 0;
        for (part, each) in turn.parts.iter().enumerate() {
            if let Part::Text { value } = each {
                kept.wrote(value);
            }
            if !matches!(each, Part::Tool { .. }) {
                continue;
            }
            if let Some(tool) = turn.tools.get(at) {
                kept.called(&turn.parts[..=part], at, tool);
            }
            at += 1;
        }
        if turn.status != TurnStatus::Running {
            kept.ended();
        }
        kept
    }

    /// `text` was added to the turn.
    pub fn wrote(&mut self, text: &str) {
        let units = u32::try_from(text.encode_utf16().count()).unwrap_or(u32::MAX);
        self.written = self.written.saturating_add(units);
    }

    /// How many UTF-16 units of text the turn holds.
    pub fn written(&self) -> u32 {
        self.written
    }

    /// The tool call `tool`, the last of `parts` and at `at` among the turn's tools.
    pub fn called(&mut self, parts: &[Part], at: usize, tool: &Tool) {
        let Some(part) = parts.len().checked_sub(1) else {
            return;
        };
        let joins = self.runs.last().is_some_and(|run| {
            parts
                .get(run.end..part)
                .is_some_and(|between| between.iter().all(blank))
        });
        if !joins {
            self.runs.push(Run {
                start: part,
                first: at,
                ..Run::default()
            });
        }
        let counted = Counted::of(tool);
        self.languages(&counted, true);
        if let Some(run) = self.runs.last_mut() {
            run.end = part + 1;
            run.calls += 1;
            run.count(at, &counted, true);
        }
    }

    /// The tool call at `at` among the turn's tools changed from counting as `before` to `after`.
    pub fn updated(&mut self, at: usize, before: &Counted, after: &Counted) {
        if before == after {
            return;
        }
        self.languages(before, false);
        self.languages(after, true);
        let found = self.runs.partition_point(|run| run.first + run.calls <= at);
        if let Some(run) = self.runs.get_mut(found).filter(|run| run.holds(at)) {
            run.count(at, before, false);
            run.count(at, after, true);
        }
    }

    /// The turn ended, so none of its calls is running any more.
    pub fn ended(&mut self) {
        for run in &mut self.runs {
            run.running.clear();
        }
    }

    /// The extension of the files its tool calls touched most, the first by name when several tie.
    pub fn language(&self) -> Option<&str> {
        let mut most: Option<(&str, u32)> = None;
        for (extension, count) in &self.extensions {
            if most.is_none_or(|(_, highest)| *count > highest) {
                most = Some((extension, *count));
            }
        }
        most.map(|(extension, _)| extension)
    }

    fn languages(&mut self, counted: &Counted, adding: bool) {
        for found in counted.paths.iter().filter_map(|path| extension(path)) {
            let count = self.extensions.entry(found.clone()).or_default();
            moved(count, adding);
            if *count == 0 {
                self.extensions.remove(&found);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::mozaic_agent::{ContentRef, FileChange};
    use mozaic_wit_json::U64;

    use super::*;

    fn tool(id: &str, kind: &str, status: &str, paths: &[&str]) -> Tool {
        Tool {
            id: id.to_owned(),
            title: format!("{kind} {id}"),
            kind: kind.to_owned(),
            status: status.to_owned(),
            locations: paths.iter().map(|path| (*path).to_owned()).collect(),
            input: None,
            output: None,
            explanation: None,
            answered: None,
            changes: Vec::new(),
        }
    }

    fn text(value: &str) -> Part {
        Part::Text {
            value: value.to_owned(),
        }
    }

    fn called(id: &str) -> Part {
        Part::Tool {
            value: id.to_owned(),
        }
    }

    fn turn(parts: Vec<Part>, tools: Vec<Tool>, status: TurnStatus) -> Turn {
        Turn {
            turn: 1,
            seq: U64(7),
            prompt: "go".to_owned(),
            cwd: "/repo".to_owned(),
            context_note: None,
            attachment: None,
            excerpts: Vec::new(),
            pictures: Vec::new(),
            sent_by: None,
            parts,
            tools,
            asking: Vec::new(),
            questions: Vec::new(),
            subagents: Vec::new(),
            status,
            stop_reason: None,
            duration_ms: None,
            started_at: U64(1),
        }
    }

    #[test]
    fn a_run_is_the_tool_calls_between_two_things_said_blank_text_between_them_joining_them() {
        let calls = Turn {
            parts: vec![
                text("Looking."),
                called("a"),
                called("b"),
                text("\n\n"),
                called("c"),
                text("Now the tests."),
                called("d"),
                Part::Steered {
                    value: "use pnpm".to_owned(),
                },
                called("e"),
            ],
            ..turn(
                Vec::new(),
                ["a", "b", "c", "d", "e"]
                    .map(|id| tool(id, "read", COMPLETED, &[]))
                    .to_vec(),
                TurnStatus::Finished,
            )
        };
        let runs: Vec<(usize, usize, usize, usize)> = Kept::of(&calls)
            .runs
            .iter()
            .map(|run| (run.start, run.end, run.first, run.calls))
            .collect();
        assert_eq!(runs, [(1, 5, 0, 3), (6, 7, 3, 1), (8, 9, 4, 1)]);
    }

    #[test]
    fn a_run_counts_files_once_each_and_calls_that_name_none_once_each() {
        let tools = vec![
            tool("a", "read", COMPLETED, &["/repo/a.rs"]),
            tool("b", "read", COMPLETED, &["/repo/a.rs"]),
            tool("c", "read", COMPLETED, &[]),
            tool("d", "execute", COMPLETED, &[]),
            tool("e", "execute", FAILED, &[]),
            tool("f", "edit", COMPLETED, &["/repo/b.ts"]),
            tool("g", "delete", COMPLETED, &["/repo/c.ts"]),
            tool("h", "search", COMPLETED, &[]),
            tool("i", "fetch", COMPLETED, &[]),
            tool("j", "think", COMPLETED, &[]),
            tool("k", "switch_mode", COMPLETED, &[]),
        ];
        let parts = tools.iter().map(|tool| called(&tool.id)).collect();
        let kept = Kept::of(&turn(parts, tools, TurnStatus::Finished));
        assert_eq!(
            kept.runs[0].counts(),
            Counts {
                read: 2,
                ran: 2,
                edited: 2,
                searched: 1,
                fetched: 1,
                other: 2,
                failed: 1,
            }
        );
    }

    #[test]
    fn calls_still_running_are_kept_until_they_finish_or_the_turn_ends() {
        let parts = vec![called("a"), called("b"), called("c")];
        let tools = vec![
            tool("a", "read", COMPLETED, &[]),
            tool("b", "execute", "in_progress", &[]),
            tool("c", "execute", "pending", &[]),
        ];
        let running = turn(parts.clone(), tools.clone(), TurnStatus::Running);
        let mut kept = Kept::of(&running);
        assert_eq!(kept.runs[0].running, [1, 2]);
        let before = Counted::of(&tools[1]);
        let after = Counted::of(&tool("b", "execute", FAILED, &[]));
        kept.updated(1, &before, &after);
        assert_eq!(kept.runs[0].running, [2]);
        assert_eq!(kept.runs[0].counts().failed, 1);
        kept.ended();
        assert!(kept.runs[0].running.is_empty());
        assert!(
            Kept::of(&turn(parts, tools, TurnStatus::Interrupted)).runs[0]
                .running
                .is_empty()
        );
    }

    #[test]
    fn kept_call_by_call_it_is_what_working_it_out_from_the_whole_turn_gives() {
        let mut growing = turn(Vec::new(), Vec::new(), TurnStatus::Running);
        let mut kept = Kept::default();
        let arriving = [
            (None, Some(tool("a", "read", "pending", &[]))),
            (None, Some(tool("b", "edit", "pending", &[]))),
            (Some("Done reading."), None),
            (None, Some(tool("c", "execute", "pending", &[]))),
            (Some(" "), None),
            (None, Some(tool("d", "edit", "pending", &["/repo/x.ts"]))),
        ];
        for (said, call) in arriving {
            if let Some(said) = said {
                growing.parts.push(text(said));
                kept.wrote(said);
            }
            if let Some(call) = call {
                growing.parts.push(called(&call.id));
                growing.tools.push(call);
                let at = growing.tools.len() - 1;
                kept.called(&growing.parts, at, &growing.tools[at]);
            }
        }
        for (at, changed) in [(0, None), (1, Some("/repo/y.rs")), (3, Some("/repo/x.ts"))] {
            let before = Counted::of(&growing.tools[at]);
            let tool = &mut growing.tools[at];
            tool.status = COMPLETED.to_owned();
            if let Some(path) = changed {
                tool.changes = vec![FileChange {
                    path: path.to_owned(),
                    patch: ContentRef {
                        hash: "p".to_owned(),
                        bytes: U64(1),
                    },
                    added: 1,
                    removed: 0,
                    exact: true,
                }];
            }
            kept.updated(at, &before, &Counted::of(&growing.tools[at]));
        }
        assert_eq!(kept, Kept::of(&growing));
        assert_eq!(kept.runs.len(), 2);
        assert_eq!(kept.runs[0].counts().edited, 1);
        assert_eq!(kept.runs[1].counts().edited, 1);
        assert_eq!(kept.runs[1].running, [2]);
        assert_eq!(kept.language(), Some("rs"));
    }

    #[test]
    fn a_turns_language_is_the_extension_it_touched_most_the_first_by_name_when_they_tie() {
        let tools = vec![
            tool(
                "a",
                "read",
                COMPLETED,
                &["/repo/src/app.ts:12", "/repo/README.md"],
            ),
            tool("b", "read", COMPLETED, &["/repo/src/b.ts"]),
            tool("c", "read", COMPLETED, &["/repo/Makefile"]),
        ];
        let parts = tools.iter().map(|tool| called(&tool.id)).collect();
        assert_eq!(
            Kept::of(&turn(parts, tools, TurnStatus::Finished)).language(),
            Some("ts")
        );
        let tied = vec![
            tool("a", "read", COMPLETED, &["/repo/a.rs"]),
            tool("b", "read", COMPLETED, &["/repo/b.md"]),
        ];
        let parts = tied.iter().map(|tool| called(&tool.id)).collect();
        assert_eq!(
            Kept::of(&turn(parts, tied, TurnStatus::Finished)).language(),
            Some("md")
        );
        assert_eq!(Kept::default().language(), None);
        assert_eq!(extension("/repo/a.RS:3:9"), Some("rs".to_owned()));
        assert_eq!(extension("/repo/.env"), Some("env".to_owned()));
        assert_eq!(extension("/repo/Makefile"), None);
    }
}
