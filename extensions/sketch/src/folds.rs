use std::collections::BTreeMap;

use mozaic_ui::{Block, Here, Stored};
use mozaic_wit_json::{Event, U64};
use serde::{Deserialize, Serialize};

use crate::apps::{self, Listed};
use crate::banner::banner;
use crate::bar::bar;
use crate::mozaic_sketch::{
    Drawing, DrawnReply, Fold, FolderReply, FormatReply, KeyReply, MakerReply, NameReply,
    PanelReply, PicksSent, RecentReply, RecentSketch, RememberedReply, SentPicks, SentReply,
    SketchDrawn, SketchKept, SketchLetGo, SketchMade, SketchMoved, SketchOpened, SketchesListed,
    SketchesReply, StateChanged, StateValue, Upcasters,
};
use crate::shape::shapes;
use crate::{MOST_KEPT, NO_BLOCKS};

const TITLE: &str = "Sketch";
const MOST_RECENT: usize = 200;
const MOST_LISTED: usize = 40;
const MOST_FILES: usize = 100;
const MOST_SENT: usize = 200;

#[derive(Default, Serialize, Deserialize)]
pub struct Sketch {
    opened: Option<SketchOpened>,
    drawing: Option<Drawing>,
    #[serde(default)]
    recent: Vec<RecentSketch>,
    #[serde(default)]
    listed: BTreeMap<String, Listed>,
    remembered: BTreeMap<String, BTreeMap<String, String>>,
    #[serde(default)]
    sent: BTreeMap<String, SentPicks>,
}

fn folder_of(path: &str) -> Option<String> {
    path.rsplit_once('/')
        .map(|(folder, _)| if folder.is_empty() { "/" } else { folder }.to_owned())
}

impl Fold for Sketch {
    fn sketch_opened(&mut self, event: Event<SketchOpened>) -> Result<(), String> {
        self.opened = Some(event.payload);
        Ok(())
    }

    fn sketch_drawn(&mut self, event: Event<SketchDrawn>) -> Result<(), String> {
        self.drawing = Some(event.payload.drawing);
        Ok(())
    }

    fn sketch_moved(&mut self, event: Event<SketchMoved>) -> Result<(), String> {
        if let Some(opened) = &mut self.opened {
            opened.file = event.payload.file;
        }
        Ok(())
    }

    fn sketch_made(&mut self, event: Event<SketchMade>) -> Result<(), String> {
        let Event { ts, payload, .. } = event;
        self.recent
            .retain(|recent| recent.file.path != payload.file.path);
        self.recent.insert(
            0,
            RecentSketch {
                file: payload.file,
                maker: payload.maker,
                at: U64(ts),
            },
        );
        self.recent.truncate(MOST_RECENT);
        Ok(())
    }

    fn sketch_kept(&mut self, event: Event<SketchKept>) -> Result<(), String> {
        let SketchKept { was, now } = event.payload;
        self.recent.retain(|recent| recent.file.path != was);
        if let Some(state) = self.remembered.remove(&was) {
            self.remembered.insert(now.clone(), state);
        }
        if let Some(sent) = self.sent.remove(&was) {
            self.sent.insert(now, sent);
        }
        Ok(())
    }

    fn sketch_let_go(&mut self, event: Event<SketchLetGo>) -> Result<(), String> {
        self.recent
            .retain(|recent| recent.file.path != event.payload.path);
        Ok(())
    }

    fn sketches_listed(&mut self, event: Event<SketchesListed>) -> Result<(), String> {
        let SketchesListed {
            folder,
            home,
            project,
            mut files,
        } = event.payload;
        if files.is_empty() {
            self.listed.remove(&folder);
            return Ok(());
        }
        files.truncate(MOST_FILES);
        self.listed.insert(
            folder,
            Listed {
                home,
                project,
                files,
            },
        );
        while self.listed.len() > MOST_LISTED {
            self.listed.pop_first();
        }
        Ok(())
    }

    fn state_changed(&mut self, event: Event<StateChanged>) -> Result<(), String> {
        let StateChanged {
            path,
            state: StateValue { key, value },
        } = event.payload;
        let kept = self.remembered.entry(path).or_default();
        if kept.len() < MOST_KEPT || kept.contains_key(&key) {
            kept.insert(key, value);
        }
        Ok(())
    }

    fn picks_sent(&mut self, event: Event<PicksSent>) -> Result<(), String> {
        let PicksSent { path, sent } = event.payload;
        self.sent.insert(path, sent);
        while self.sent.len() > MOST_SENT {
            self.sent.pop_first();
        }
        Ok(())
    }

    fn sent(&self, path: String) -> SentReply {
        self.sent.get(&path).cloned()
    }

    fn remembered(&self, path: String) -> RememberedReply {
        self.remembered
            .get(&path)
            .into_iter()
            .flatten()
            .map(|(key, value)| StateValue {
                key: key.clone(),
                value: value.clone(),
            })
            .collect()
    }

    fn panel(&self) -> PanelReply {
        let Some(drawing) = &self.drawing else {
            return vec![Block::Text {
                value: "Drawing…".to_owned(),
            }];
        };
        let mut blocks = Vec::with_capacity(3);
        if let Some(opened) = &self.opened {
            blocks.push(bar(opened, drawing));
        }
        if !drawing.problems.is_empty() {
            blocks.push(banner(&drawing.problems));
        }
        if drawing.blocks.bytes.0 != NO_BLOCKS.len() as u64 {
            blocks.push(Block::Stored(Stored {
                content: drawing.blocks.hash.clone(),
            }));
        } else if drawing.problems.is_empty() {
            blocks.push(Block::Text {
                value: "This sketch has no blocks yet.".to_owned(),
            });
        }
        blocks
    }

    fn name(&self) -> NameReply {
        self.drawing
            .as_ref()
            .map(|drawing| drawing.title.as_str())
            .or_else(|| {
                self.opened
                    .as_ref()
                    .map(|opened| opened.file.title.as_str())
            })
            .unwrap_or(TITLE)
            .to_owned()
    }

    fn key(&self) -> KeyReply {
        self.opened.as_ref().map(|opened| opened.file.path.clone())
    }

    fn maker(&self) -> MakerReply {
        self.opened.as_ref().and_then(|opened| opened.maker.clone())
    }

    fn folder(&self) -> FolderReply {
        let file = &self.opened.as_ref()?.file;
        file.project.clone().or_else(|| folder_of(&file.path))
    }

    fn drawn(&self) -> DrawnReply {
        self.drawing.clone()
    }

    fn recent(&self) -> RecentReply {
        self.recent.clone()
    }

    fn sketches(&self, here: Here) -> SketchesReply {
        apps::sketches(&self.recent, &self.listed, &here)
    }

    fn format(&self) -> FormatReply {
        crate::format::format(shapes())
    }
}

impl Upcasters for Sketch {}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    fn folded() -> Folded<Sketch> {
        mozaic_fold::folded!(Sketch, crate::mozaic_sketch).on("panel:sketch")
    }

    fn opened(path: &str, title: &str, project: Option<&str>) -> Value {
        json!({
            "file": { "path": path, "title": title, "home": "project", "project": project },
            "maker": "panel:claude",
            "pinned": null,
        })
    }

    fn drawn(title: &str, hash: &str, bytes: &str, problems: Value) -> Value {
        json!({ "drawing": {
            "title": title,
            "blocks": { "hash": hash, "bytes": bytes },
            "revision": "r1",
            "variants": [],
            "problems": problems,
            "waiting": null,
        } })
    }

    #[test]
    fn an_opened_sketch_draws_its_stored_blocks_named_and_keyed_by_its_file() {
        let mut folded = folded();
        assert_eq!(folded.ask("panel", json!({}))[0]["_tag"], "text");
        assert_eq!(folded.ask("name", json!({})), "Sketch");
        assert_eq!(folded.ask("key", json!({})), Value::Null);
        assert_eq!(folded.ask("maker", json!({})), Value::Null);
        let path = "/repo/.mozaic/sketches/flow.sketch.json";
        folded.fold("sketch-opened", opened(path, "flow", Some("/repo")));
        assert_eq!(folded.ask("name", json!({})), "flow");
        assert_eq!(folded.ask("key", json!({})), path);
        assert_eq!(folded.ask("maker", json!({})), "panel:claude");
        assert_eq!(folded.ask("folder", json!({})), "/repo");
        folded.fold(
            "sketch-drawn",
            drawn("How a right-click works", "abc", "120", json!([])),
        );
        let panel = folded.ask("panel", json!({}));
        assert_eq!(panel[0]["_tag"], "made");
        assert_eq!(panel[1], json!({ "_tag": "stored", "content": "abc" }));
        assert_eq!(panel.as_array().map(Vec::len), Some(2));
        assert_eq!(folded.ask("name", json!({})), "How a right-click works");
        assert_eq!(folded.ask("drawn", json!({}))["revision"], "r1");
    }

    #[test]
    fn problems_draw_a_banner_over_what_still_draws() {
        let mut folded = folded();
        folded.fold(
            "sketch-opened",
            opened("/tmp/flow.sketch.json", "flow", None),
        );
        assert_eq!(folded.ask("folder", json!({})), "/tmp");
        let problems = json!([
            { "at": "blocks[3].facts.title", "message": "missing" },
            { "at": "blocks[5].sparkline", "message": "`sparkline` isn't a block Mozaic draws" },
        ]);
        folded.fold("sketch-drawn", drawn("flow", "abc", "120", problems));
        let panel = folded.ask("panel", json!({}));
        assert_eq!(panel[0]["_tag"], "made");
        assert_eq!(panel[1]["_tag"], "banner");
        assert_eq!(panel[1]["title"], "This sketch has 2 problems");
        assert_eq!(
            panel[1]["output"],
            "blocks[3].facts.title: missing\nblocks[5].sparkline: `sparkline` isn't a block Mozaic draws"
        );
        assert_eq!(panel[2], json!({ "_tag": "stored", "content": "abc" }));
    }

    #[test]
    fn a_sketch_with_no_blocks_says_so_unless_its_problems_explain_it() {
        let mut folded = folded();
        folded.fold(
            "sketch-opened",
            opened("/tmp/empty.sketch.json", "empty", None),
        );
        folded.fold("sketch-drawn", drawn("empty", "e", "2", json!([])));
        let panel = folded.ask("panel", json!({}));
        assert_eq!(
            panel[1],
            json!({ "_tag": "text", "value": "This sketch has no blocks yet." })
        );
        let broken = json!([{ "at": "line 1, column 2", "message": "isn't JSON: EOF" }]);
        folded.fold("sketch-drawn", drawn("empty", "e", "2", broken));
        let panel = folded.ask("panel", json!({}));
        assert_eq!(panel.as_array().map(Vec::len), Some(2));
        assert_eq!(panel[1]["title"], "This sketch has a problem");
    }

    fn file(path: &str, title: &str, home: &str, project: Option<&str>) -> Value {
        json!({ "path": path, "title": title, "home": home, "project": project })
    }

    fn bar_of(home: &str, project: Option<&str>, maker: Option<&str>, path: &str) -> Value {
        let mut folded = folded();
        folded.fold(
            "sketch-opened",
            json!({ "file": file(path, "flow", home, project), "maker": maker, "pinned": null }),
        );
        folded.fold("sketch-drawn", drawn("flow", "abc", "120", json!([])));
        folded.ask("panel", json!({}))[0].clone()
    }

    #[test]
    fn the_bar_is_tinted_with_the_maker_for_claudes_sketches_and_offers_keep_in_its_project() {
        let bar = bar_of(
            "recent",
            Some("/Users/me/source/mozaic"),
            Some("panel:claude"),
            "/data/recent/flow.sketch.json",
        );
        assert_eq!(bar["maker"], "panel:claude");
        assert_eq!(bar["tinted"], true);
        assert_eq!(bar["live"], true);
        assert_eq!(bar["revision"], "r1");
        let [keep]: [Value; 1] = bar["actions"]
            .as_array()
            .cloned()
            .and_then(|actions| actions.try_into().ok())
            .expect("one action");
        assert_eq!(keep["label"], "Keep in mozaic");
        assert_eq!(keep["request"], "mozaic:sketch/keep");
        assert_eq!(
            keep["payload"],
            json!({ "path": "/data/recent/flow.sketch.json" }).to_string()
        );
    }

    #[test]
    fn a_recent_sketch_from_outside_a_repo_has_nowhere_to_be_kept_and_a_reopened_one_names_claude()
    {
        let bar = bar_of("recent", None, None, "/data/recent/flow.sketch.json");
        assert_eq!(bar["maker"], Value::Null);
        assert_eq!(bar["label"], "Claude");
        assert_eq!(bar["tinted"], true);
        assert_eq!(bar["actions"], json!([]));
    }

    #[test]
    fn your_sketches_get_a_plain_bar_and_a_projects_own_say_where_they_came_from() {
        let yours = bar_of(
            "yours",
            None,
            Some("panel:claude"),
            "/Users/me/.config/mozaic/sketches/acme.sketch.json",
        );
        assert_eq!(yours["label"], "Yours");
        assert_eq!(yours["maker"], Value::Null);
        assert_eq!(yours["tinted"], false);
        let project = bar_of(
            "project",
            Some("/Users/me/source/mozaic"),
            None,
            "/Users/me/source/mozaic/.mozaic/sketches/flow.sketch.json",
        );
        assert_eq!(project["label"], "From mozaic");
        assert_eq!(project["tinted"], false);
        assert_eq!(project["actions"], json!([]));
    }

    #[test]
    fn a_kept_sketch_moves_its_panels_file_and_keeps_its_maker() {
        let mut folded = folded();
        folded.fold(
            "sketch-opened",
            json!({
                "file": file("/data/recent/flow.sketch.json", "flow", "recent", Some("/r/mozaic")),
                "maker": "panel:claude",
                "pinned": null,
            }),
        );
        folded.fold(
            "sketch-moved",
            json!({ "file": file("/r/mozaic/.mozaic/sketches/flow.sketch.json", "flow", "project", Some("/r/mozaic")) }),
        );
        assert_eq!(
            folded.ask("key", json!({})),
            "/r/mozaic/.mozaic/sketches/flow.sketch.json"
        );
        folded.fold("sketch-drawn", drawn("flow", "abc", "120", json!([])));
        let bar = folded.ask("panel", json!({}))[0].clone();
        assert_eq!(bar["maker"], "panel:claude");
        assert_eq!(bar["actions"], json!([]));
    }

    fn app() -> Folded<Sketch> {
        mozaic_fold::folded!(Sketch, crate::mozaic_sketch).on("mozaic:sketch")
    }

    fn made(app: &mut Folded<Sketch>, path: &str, title: &str) {
        app.fold(
            "sketch-made",
            json!({ "file": file(path, title, "recent", Some("/r/mozaic")), "maker": "panel:claude" }),
        );
    }

    fn paths(recent: &Value) -> Vec<&str> {
        recent
            .as_array()
            .expect("a list")
            .iter()
            .filter_map(|entry| entry["file"]["path"].as_str())
            .collect()
    }

    #[test]
    fn recent_sketches_are_newest_first_once_each_and_kept_or_let_go_ones_leave() {
        let mut app = app();
        made(&mut app, "/d/recent/a.sketch.json", "A");
        made(&mut app, "/d/recent/b.sketch.json", "B");
        made(&mut app, "/d/recent/c.sketch.json", "C");
        made(&mut app, "/d/recent/a.sketch.json", "A");
        let recent = app.ask("recent", json!({}));
        assert_eq!(
            paths(&recent),
            [
                "/d/recent/a.sketch.json",
                "/d/recent/c.sketch.json",
                "/d/recent/b.sketch.json"
            ]
        );
        assert_eq!(recent[0]["at"], "1700000000004");
        assert_eq!(recent[0]["maker"], "panel:claude");
        app.fold(
            "sketch-kept",
            json!({ "was": "/d/recent/c.sketch.json", "now": "/r/mozaic/.mozaic/sketches/c.sketch.json" }),
        );
        app.fold(
            "sketch-let-go",
            json!({ "path": "/d/recent/b.sketch.json" }),
        );
        assert_eq!(
            paths(&app.ask("recent", json!({}))),
            ["/d/recent/a.sketch.json"]
        );
    }

    fn here(folders: &[&str]) -> Value {
        json!({ "workspace": "w", "panels": [], "chosen": null, "home": "/Users/me", "folders": folders })
    }

    fn listed(
        app: &mut Folded<Sketch>,
        folder: &str,
        home: &str,
        project: Option<&str>,
        names: &[&str],
    ) {
        let files: Vec<Value> = names
            .iter()
            .map(|name| file(&format!("{folder}/{name}.sketch.json"), name, home, project))
            .collect();
        app.fold(
            "sketches-listed",
            json!({ "folder": folder, "home": home, "project": project, "files": files }),
        );
    }

    fn entries(app: &Folded<Sketch>, here: Value) -> Vec<(String, String)> {
        let blocks = app.ask("sketches", json!({ "here": here }));
        assert_eq!(blocks[0]["_tag"], "filter");
        assert_eq!(blocks[1]["grouping"], "byGroup");
        blocks[1]["entries"]
            .as_array()
            .expect("entries")
            .iter()
            .map(|entry| {
                (
                    entry["group"].as_str().expect("a group").to_owned(),
                    entry["row"]["label"].as_str().expect("a label").to_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn the_sketches_app_lists_recent_the_project_in_front_and_yours() {
        let mut app = app();
        made(
            &mut app,
            "/d/recent/a.sketch.json",
            "How a right-click works",
        );
        listed(
            &mut app,
            "/r/mozaic/.mozaic/sketches",
            "project",
            Some("/r/mozaic"),
            &["Attention settings"],
        );
        listed(
            &mut app,
            "/r/other/.mozaic/sketches",
            "project",
            Some("/r/other"),
            &["Elsewhere"],
        );
        listed(
            &mut app,
            "/Users/me/.config/mozaic/sketches",
            "yours",
            None,
            &["Acme stack", "Release checklist"],
        );
        let group = |name: &str, label: &str| (name.to_owned(), label.to_owned());
        assert_eq!(
            entries(&app, here(&["/r/mozaic/app"])),
            [
                group("Recent", "How a right-click works"),
                group("In mozaic", "Attention settings"),
                group("Yours", "Acme stack"),
                group("Yours", "Release checklist"),
            ]
        );
        assert_eq!(
            entries(&app, here(&[])),
            [
                group("Recent", "How a right-click works"),
                group("Yours", "Acme stack"),
                group("Yours", "Release checklist"),
            ]
        );
    }

    #[test]
    fn a_recent_row_offers_keep_and_let_go_and_a_row_opens_its_sketch() {
        let mut app = app();
        made(&mut app, "/d/recent/a.sketch.json", "A flow");
        listed(
            &mut app,
            "/Users/me/.config/mozaic/sketches",
            "yours",
            None,
            &["acme"],
        );
        let blocks = app.ask("sketches", json!({ "here": here(&[]) }));
        let [recent, yours]: [Value; 2] = blocks[1]["entries"]
            .as_array()
            .cloned()
            .and_then(|rows| rows.try_into().ok())
            .expect("two rows");
        assert_eq!(recent["row"]["detail"], "Claude in mozaic");
        assert_eq!(recent["actions"][0]["label"], "Keep in mozaic");
        assert_eq!(recent["actions"][0]["request"], "mozaic:sketch/keep");
        assert_eq!(recent["menu"][0]["label"], "Let go");
        assert_eq!(recent["open"]["request"], "mozaic:sketch/show");
        assert_eq!(
            recent["open"]["payload"],
            json!({ "path": "/d/recent/a.sketch.json" }).to_string()
        );
        assert_eq!(yours["row"]["detail"], "~/.config/mozaic/sketches");
        assert_eq!(yours["actions"], json!([]));
    }

    #[test]
    fn a_folder_with_no_sketches_left_leaves_the_app() {
        let mut app = app();
        listed(
            &mut app,
            "/Users/me/.config/mozaic/sketches",
            "yours",
            None,
            &["acme"],
        );
        listed(
            &mut app,
            "/Users/me/.config/mozaic/sketches",
            "yours",
            None,
            &[],
        );
        assert!(entries(&app, here(&[])).is_empty());
    }

    #[test]
    fn the_format_is_answered_anywhere() {
        let folded = mozaic_fold::folded!(Sketch, crate::mozaic_sketch).on("mozaic:sketch");
        let format = folded.ask("format", json!({}));
        assert!(
            format
                .as_str()
                .is_some_and(|text| text.starts_with("# Sketch files"))
        );
    }

    #[test]
    fn what_a_sketch_remembers_goes_with_it_when_it_is_kept() {
        let mut folded = mozaic_fold::folded!(Sketch, crate::mozaic_sketch).on("mozaic:sketch");
        folded.fold(
            "state-changed",
            json!({ "path": "/recent/a.sketch.json", "state": { "key": "view", "value": r#""b""# } }),
        );
        folded.fold(
            "sketch-kept",
            json!({ "was": "/recent/a.sketch.json", "now": "/r/a.sketch.json" }),
        );
        assert_eq!(
            folded.ask("remembered", json!({ "path": "/r/a.sketch.json" })),
            json!([{ "key": "view", "value": r#""b""# }])
        );
        assert_eq!(
            folded.ask("remembered", json!({ "path": "/recent/a.sketch.json" })),
            json!([])
        );
    }

    #[test]
    fn what_was_sent_is_kept_by_its_file_newest_last_and_goes_with_it_when_it_is_kept() {
        let mut folded = mozaic_fold::folded!(Sketch, crate::mozaic_sketch).on("mozaic:sketch");
        let sent = |at: u64| {
            json!({ "path": "/recent/a.sketch.json", "sent": {
                "terminal": "panel:claude", "at": at.to_string(), "took": "started", "picks": 2, "notes": 1,
                "standing": [{ "key": "view", "question": "View", "answer": "B", "note": null }],
            } })
        };
        assert_eq!(
            folded.ask("sent", json!({ "path": "/recent/a.sketch.json" })),
            json!(null)
        );
        folded.fold("picks-sent", sent(1));
        folded.fold("picks-sent", sent(2));
        folded.fold(
            "sketch-kept",
            json!({ "was": "/recent/a.sketch.json", "now": "/r/a.sketch.json" }),
        );
        let kept = folded.ask("sent", json!({ "path": "/r/a.sketch.json" }));
        assert_eq!(kept["at"], "2");
        assert_eq!(kept["took"], "started");
        assert_eq!(
            folded.ask("sent", json!({ "path": "/recent/a.sketch.json" })),
            json!(null)
        );
    }

    #[test]
    fn what_a_sketch_remembers_is_kept_by_its_file_and_key() {
        let folded = || mozaic_fold::folded!(Sketch, crate::mozaic_sketch).on("mozaic:sketch");
        let mut folded = folded();
        let changed = |path: &str, key: &str, value: &str| json!({ "path": path, "state": { "key": key, "value": value } });
        assert_eq!(
            folded.ask("remembered", json!({ "path": "/a.sketch.json" })),
            json!([])
        );
        folded.fold(
            "state-changed",
            changed("/a.sketch.json", "ready", r#"["redirect"]"#),
        );
        folded.fold("state-changed", changed("/a.sketch.json", "view", r#""b""#));
        folded.fold(
            "state-changed",
            changed("/a.sketch.json", "ready", r#"["redirect","health"]"#),
        );
        folded.fold("state-changed", changed("/b.sketch.json", "ready", "[]"));
        assert_eq!(
            folded.ask("remembered", json!({ "path": "/a.sketch.json" })),
            json!([
                { "key": "ready", "value": r#"["redirect","health"]"# },
                { "key": "view", "value": r#""b""# },
            ])
        );
        assert_eq!(
            folded.ask("remembered", json!({ "path": "/b.sketch.json" })),
            json!([{ "key": "ready", "value": "[]" }])
        );
    }

    #[test]
    fn a_sketch_remembers_at_most_so_many_values() {
        let mut folded = mozaic_fold::folded!(Sketch, crate::mozaic_sketch).on("mozaic:sketch");
        for index in 0..=MOST_KEPT {
            folded.fold(
                "state-changed",
                json!({ "path": "/a.sketch.json", "state": { "key": format!("k{index}"), "value": "1" } }),
            );
        }
        folded.fold(
            "state-changed",
            json!({ "path": "/a.sketch.json", "state": { "key": "k0", "value": "2" } }),
        );
        let kept = folded.ask("remembered", json!({ "path": "/a.sketch.json" }));
        assert_eq!(kept.as_array().map(Vec::len), Some(MOST_KEPT));
        assert!(kept.as_array().is_some_and(|kept| {
            kept.iter()
                .any(|each| each["key"] == "k0" && each["value"] == "2")
        }));
    }
}
