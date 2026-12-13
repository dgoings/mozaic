use std::path::Path;

use mozaic_agent::{Provider, ProviderReady, SessionMeta};
use mozaic_attention::{Dismiss, DismissReply, Severity, Signal, Signals};
use mozaic_sketch::{
    Choose, Drawing, Drawn, Home, Keep, Key, LetGo, Name, Note, Open, Panel, Pick, PicksSent,
    Recent, RecentMenu, Remembered, Send as SendPicks, Show, ShowUnanswered, Shown, SketchDrawn,
    SketchKept, SketchLetGo, SketchMade, SketchMoved, SketchOpened, Sketches, SketchesListed,
    StateChanged, StateValue, Step, Sweep,
};
use mozaic_terminal::{SessionReason, SessionStarted};
use mozaic_test::{Rig, until};
use mozaic_ui::{Block, Does, Here};
use mozaic_wit_json::WitResult;
use serde_json::{Value, json};

const PACKAGE: &str = "mozaic:sketch";
const CLAUDE: &str = "panel:claude";
const PANEL: &str = "panel:sketch";
const LARGEST: usize = 256 * 1024;
const MOST_BLOCKS: usize = 2_000;
const DEFAULT_FUEL: u64 = 100_000_000;

fn rig() -> Rig {
    Rig::new(&["extensions/sketch"])
}

fn rig_with_terminal() -> Rig {
    Rig::new(&["extensions/sketch", "extensions/terminal"])
}

fn all_at_once() -> &'static str {
    "[extensions.\"mozaic:sketch\"]\ndecisions = \"all-at-once\"\n"
}

fn rig_all_at_once() -> Rig {
    Rig::with_settings(&["extensions/sketch"], all_at_once())
}

fn rig_with_terminal_all_at_once() -> Rig {
    Rig::with_settings(&["extensions/sketch", "extensions/terminal"], all_at_once())
}

fn terminal_in(rig: &Rig, folder: &Path) {
    rig.log(
        CLAUDE,
        &SessionStarted {
            shell: "zsh".to_owned(),
            cwd: folder.display().to_string(),
            reason: SessionReason::Started,
        },
    );
}

fn repo_in(rig: &Rig) -> std::path::PathBuf {
    let repo = rig.dir().join("source/mozaic");
    std::fs::create_dir_all(repo.join("app")).expect("folders");
    std::fs::create_dir(repo.join(".git")).expect("a repo");
    repo
}

fn here(folders: &[&Path]) -> Here {
    Here {
        workspace: Some("w".to_owned()),
        panels: Vec::new(),
        chosen: None,
        home: rig_home(),
        folders: Some(
            folders
                .iter()
                .map(|folder| folder.display().to_string())
                .collect(),
        ),
    }
}

fn rig_home() -> String {
    "/nowhere".to_owned()
}

fn shown(rig: &Rig, path: Option<&str>, sketch: Option<&str>) -> Shown {
    let show = Show {
        path: path.map(str::to_owned),
        sketch: sketch.map(str::to_owned),
        beside: None,
    };
    match rig.request(CLAUDE, &show) {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("show failed: {value}"),
    }
}

fn opened(rig: &Rig, panel: &str, path: &str) {
    let open = Open {
        path: path.to_owned(),
        maker: Some(CLAUDE.to_owned()),
        pinned: None,
    };
    assert_eq!(rig.request(panel, &open), WitResult::Ok { value: () });
}

fn drawing(rig: &Rig, panel: &str) -> Drawing {
    rig.query(panel, &Drawn {})
        .expect("the panel drew its sketch")
}

fn drawn_blocks(rig: &Rig, drawing: &Drawing) -> Vec<Block> {
    serde_json::from_str(&rig.read(&drawing.blocks.hash)).expect("the drawing decodes as blocks")
}

fn sketch_text(title: &str, blocks: &Value) -> String {
    serde_json::to_string_pretty(&json!({ "sketch": 1, "title": title, "blocks": blocks }))
        .expect("a sketch encodes")
}

fn explanation() -> String {
    sketch_text(
        "How a right-click reaches an extension",
        &json!([
            { "markdown": "A right-click asks every extension's **selection actions**." },
            { "table": { "columns": ["Step", "Where"], "rows": [["Right-click", "TextMenuHost"]] } },
            { "code": { "text": "[[selection-action]]", "language": "toml" } },
        ]),
    )
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_sketch_shown_as_json_is_saved_as_recent_and_opens_beside_the_panel_it_was_asked_on() {
    let rig = rig();
    let text = explanation();
    let shown = shown(&rig, None, Some(&text));
    assert!(shown.problems.is_empty(), "{:?}", shown.problems);
    assert!(
        shown
            .path
            .ends_with("/recent/how-a-right-click-reaches-an-extension.sketch.json"),
        "{}",
        shown.path
    );
    assert_eq!(std::fs::read_to_string(&shown.path).expect("saved"), text);
    let [wanted] = rig.shown_panels().try_into().expect("one panel shown");
    assert_eq!(wanted.kind, "mozaic:sketch");
    assert_eq!(wanted.key.as_deref(), Some(shown.path.as_str()));
    assert_eq!(wanted.beside.as_deref(), Some(CLAUDE));
    let args: Value = serde_json::from_str(&wanted.args).expect("args are JSON");
    assert_eq!(
        args,
        json!({ "path": shown.path, "maker": CLAUDE, "pinned": null })
    );

    opened(&rig, PANEL, &shown.path);
    let [opening]: [SketchOpened; 1] = rig.facts(PANEL).try_into().expect("one opened");
    assert_eq!(opening.file.home, Home::Recent);
    assert_eq!(opening.maker.as_deref(), Some(CLAUDE));
    let drawing = drawing(&rig, PANEL);
    let blocks = drawn_blocks(&rig, &drawing);
    assert!(matches!(
        blocks.as_slice(),
        [Block::Markdown { .. }, Block::Table(_), Block::Code(_)]
    ));
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    assert!(
        matches!(panel.as_slice(), [Block::Made(_), Block::Stored(stored)] if stored.content == drawing.blocks.hash)
    );
    assert_eq!(
        rig.query(PANEL, &Name {}),
        "How a right-click reaches an extension"
    );
    assert_eq!(rig.query(PANEL, &Key {}), Some(shown.path));
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_sketch_shown_by_its_path_is_keyed_by_it_so_showing_it_again_brings_the_same_panel_in_front() {
    let rig = rig();
    let dir = tempfile::tempdir().expect("a temporary folder");
    let repo = dir.path().join("repo");
    let folder = repo.join(".mozaic/sketches");
    std::fs::create_dir_all(&folder).expect("folders");
    std::fs::create_dir(repo.join(".git")).expect("a repo");
    let path = folder.join("flow.sketch.json");
    std::fs::write(&path, explanation()).expect("written");
    let path = path.display().to_string();
    for _ in 0..2 {
        assert_eq!(shown(&rig, Some(&path), None).path, path);
    }
    let keys: Vec<Option<String>> = rig
        .shown_panels()
        .into_iter()
        .map(|panel| panel.key)
        .collect();
    assert_eq!(keys, [Some(path.clone()), Some(path.clone())]);
    opened(&rig, PANEL, &path);
    let [opening]: [SketchOpened; 1] = rig.facts(PANEL).try_into().expect("one opened");
    assert_eq!(opening.file.home, Home::Project);
    assert_eq!(opening.file.project, Some(repo.display().to_string()));
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn what_is_wrong_with_a_sketch_is_answered_and_drawn_at_its_place() {
    let rig = rig();
    let text = sketch_text(
        "Broken",
        &json!([{ "heading": "Fine" }, { "facts": { "facts": [] } }]),
    );
    let shown = shown(&rig, None, Some(&text));
    let problems: Vec<(String, String)> = shown
        .problems
        .iter()
        .map(|problem| (problem.at.clone(), problem.message.clone()))
        .collect();
    assert_eq!(
        problems,
        [("blocks[1].facts.title".to_owned(), "missing".to_owned())]
    );
    opened(&rig, PANEL, &shown.path);
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    let [Block::Made(_), Block::Banner(banner), Block::Stored(_)] = panel.as_slice() else {
        panic!("expected a banner over the drawing, found {panel:?}");
    };
    assert_eq!(
        banner.output.as_deref(),
        Some("blocks[1].facts.title: missing")
    );
    assert!(matches!(
        drawn_blocks(&rig, &drawing(&rig, PANEL)).as_slice(),
        [Block::Heading { .. }]
    ));
    let neither = Show {
        path: None,
        sketch: None,
        beside: None,
    };
    assert!(matches!(
        rig.request(CLAUDE, &neither),
        WitResult::Err { .. }
    ));
    let relative = Show {
        path: Some("flow.sketch.json".to_owned()),
        sketch: None,
        beside: None,
    };
    assert!(matches!(
        rig.request(CLAUDE, &relative),
        WitResult::Err { .. }
    ));
}

fn largest() -> String {
    let block = |index: usize| match index % 4 {
        0 => {
            json!({ "markdown": format!("Step {index}: the reactor reads the file, expands it, and keeps it.") })
        }
        1 => {
            json!({ "facts": { "title": "Ports", "facts": [{ "label": "web", "value": "4201" }] } })
        }
        2 => {
            json!({ "table": { "columns": ["A", "B"], "rows": [["one", "two"], ["three", "four"]] } })
        }
        _ => json!({ "id": format!("row-{index}"), "row": { "label": "A row", "tone": "ok" } }),
    };
    let compact = |blocks: &[Value]| json!({ "title": "Largest", "blocks": blocks }).to_string();
    let mut blocks: Vec<Value> = (0..MOST_BLOCKS).map(block).collect();
    let padding = LARGEST.saturating_sub(compact(&blocks).len() + 64);
    blocks[0] = json!({ "markdown": "x".repeat(padding) });
    let text = compact(&blocks);
    assert!(
        text.len() <= LARGEST && text.len() > LARGEST - 1024,
        "{}",
        text.len()
    );
    text
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn the_largest_sketch_draws_within_a_third_of_sketchs_budget() {
    let rig = Rig::with_settings(
        &["extensions/sketch"],
        &format!("[folds.\"mozaic:sketch\"]\ncall-fuel = {DEFAULT_FUEL}\n"),
    );
    let text = largest();
    let shown = shown(&rig, None, Some(&text));
    assert!(shown.problems.is_empty(), "{:?}", shown.problems);
    opened(&rig, PANEL, &shown.path);
    assert_eq!(drawn_blocks(&rig, &drawing(&rig, PANEL)).len(), MOST_BLOCKS);
}

fn saved_again(path: &Path, text: &str) {
    let swapped = path.with_extension("json.tmp");
    std::fs::write(&swapped, text).expect("written");
    std::fs::rename(&swapped, path).expect("swapped in");
}

#[test]
#[ignore = "watches the real filesystem through FSEvents, which the real tier runs"]
fn saving_the_file_draws_it_again_and_broken_json_keeps_what_was_drawn() {
    let rig = rig();
    let dir = tempfile::tempdir().expect("a temporary folder");
    let path = dir.path().join("flow.sketch.json");
    std::fs::write(&path, explanation()).expect("written");
    let shown_path = path.display().to_string();
    opened(&rig, PANEL, &shown_path);
    let first = drawing(&rig, PANEL);

    let more = sketch_text(
        "How a right-click reaches an extension",
        &json!([{ "heading": "One more row" }, { "markdown": "Drawn again." }]),
    );
    saved_again(&path, &more);
    let again = rig.wait_for(PANEL, |drawn: &SketchDrawn| {
        drawn.drawing.revision != first.revision
    });
    assert!(again.drawing.problems.is_empty());
    assert!(matches!(
        drawn_blocks(&rig, &again.drawing).as_slice(),
        [Block::Heading { .. }, Block::Markdown { .. }]
    ));

    saved_again(&path, "{ \"blocks\": [ { \"heading\": ");
    let broken = rig.wait_for(PANEL, |drawn: &SketchDrawn| {
        !drawn.drawing.problems.is_empty()
    });
    assert_eq!(broken.drawing.blocks, again.drawing.blocks);
    assert!(broken.drawing.problems[0].message.starts_with("isn't JSON"));
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    assert!(matches!(
        panel.as_slice(),
        [Block::Made(_), Block::Banner(_), Block::Stored(_)]
    ));
}

fn kept(rig: &Rig, stream: &str, path: Option<&str>) -> WitResult<String, String> {
    rig.request(
        stream,
        &Keep {
            path: path.map(str::to_owned),
        },
    )
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn keeping_a_recent_sketch_moves_it_into_the_repo_of_the_terminal_that_made_it() {
    let rig = rig_with_terminal();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo.join("app"));
    let text = explanation();
    let shown = shown(&rig, None, Some(&text));
    let [made]: [SketchMade; 1] = rig.facts(PACKAGE).try_into().expect("one made");
    assert_eq!(made.file.home, Home::Recent);
    assert_eq!(made.file.project, Some(repo.display().to_string()));
    assert_eq!(made.maker.as_deref(), Some(CLAUDE));

    opened(&rig, PANEL, &shown.path);
    let [opening]: [SketchOpened; 1] = rig.facts(PANEL).try_into().expect("one opened");
    assert_eq!(opening.file.project, Some(repo.display().to_string()));
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    let [Block::Made(bar), Block::Stored(_)] = panel.as_slice() else {
        panic!("expected the bar over the drawing, found {panel:?}");
    };
    assert!(bar.tinted && bar.live);
    assert_eq!(bar.maker.as_deref(), Some(CLAUDE));
    let [keep] = bar.actions.as_slice() else {
        panic!("expected Keep, found {:?}", bar.actions);
    };
    assert_eq!(keep.label, "Keep in mozaic");

    let WitResult::Ok { value: now } = kept(&rig, PANEL, Some(&shown.path)) else {
        panic!("keeping failed");
    };
    let expected = repo.join(".mozaic/sketches/how-a-right-click-reaches-an-extension.sketch.json");
    assert_eq!(now, expected.display().to_string());
    assert_eq!(std::fs::read_to_string(&expected).expect("moved"), text);
    assert!(!Path::new(&shown.path).exists());
    let [event]: [SketchKept; 1] = rig.facts(PACKAGE).try_into().expect("one kept");
    assert_eq!((event.was, event.now), (shown.path.clone(), now.clone()));
    assert!(rig.query(PACKAGE, &Recent {}).is_empty());

    let [moved]: [SketchMoved; 1] = rig.facts(PANEL).try_into().expect("one moved");
    assert_eq!(moved.file.path, now);
    assert_eq!(moved.file.home, Home::Project);
    assert_eq!(rig.query(PANEL, &Key {}), Some(now.clone()));
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    let [Block::Made(bar), Block::Stored(_)] = panel.as_slice() else {
        panic!("expected the bar over the drawing, found {panel:?}");
    };
    assert_eq!(bar.maker.as_deref(), Some(CLAUDE));
    assert!(bar.actions.is_empty());

    let listings: Vec<SketchesListed> = rig.facts(PACKAGE);
    let projects = listings
        .iter()
        .find(|listed| listed.home == Home::Project)
        .expect("the project's sketches listed");
    assert_eq!(projects.project, Some(repo.display().to_string()));
    let blocks: Vec<Block> = rig.query(
        PACKAGE,
        &Sketches {
            here: here(&[&repo.join("app")]),
        },
    );
    let Block::Listing(listing) = &blocks[1] else {
        panic!("expected a listing, found {blocks:?}");
    };
    let groups: Vec<_> = listing
        .entries
        .iter()
        .map(|entry| entry.group.clone().expect("a group"))
        .collect();
    assert_eq!(groups, ["In mozaic"]);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn keeping_never_replaces_a_sketch_already_in_the_project_and_needs_a_project() {
    let rig = rig_with_terminal();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo);
    let text = explanation();
    let first = shown(&rig, None, Some(&text)).path;
    assert!(matches!(
        kept(&rig, PACKAGE, Some(&first)),
        WitResult::Ok { .. }
    ));
    let again = shown(&rig, None, Some(&text)).path;
    assert_eq!(again, first);
    let WitResult::Err { value } = kept(&rig, PACKAGE, Some(&again)) else {
        panic!("a second keep replaced the first");
    };
    assert!(value.contains("already has a sketch"), "{value}");
    assert!(Path::new(&again).exists());
    assert_eq!(rig.query(PACKAGE, &Recent {}).len(), 1);

    let outside = rig_with_terminal();
    terminal_in(&outside, outside.dir());
    let loose = shown(&outside, None, Some(&text)).path;
    let WitResult::Err { value } = kept(&outside, PACKAGE, Some(&loose)) else {
        panic!("kept with no project");
    };
    assert!(value.contains("which project"), "{value}");

    let elsewhere = outside.dir().join("loose.sketch.json");
    std::fs::write(&elsewhere, &text).expect("written");
    let WitResult::Err { value } = kept(&outside, PACKAGE, Some(&elsewhere.display().to_string()))
    else {
        panic!("kept a sketch that isn't recent");
    };
    assert!(value.contains("isn't a recent sketch"), "{value}");
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_panel_with_no_path_keeps_its_own_sketch() {
    let rig = rig_with_terminal();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo);
    let shown = shown(&rig, None, Some(&explanation()));
    opened(&rig, PANEL, &shown.path);
    let WitResult::Ok { value } = kept(&rig, PANEL, None) else {
        panic!("keeping failed");
    };
    assert!(value.starts_with(&repo.display().to_string()), "{value}");
}

fn aged(path: &str, days: u64) {
    let file = std::fs::File::options()
        .write(true)
        .open(path)
        .expect("opened");
    let then = std::time::SystemTime::now() - std::time::Duration::from_secs(days * 86_400);
    file.set_modified(then).expect("aged");
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn sweeping_lets_go_of_recent_sketches_older_than_the_setting_and_of_ones_deleted_by_hand() {
    let rig = rig();
    let old = shown(
        &rig,
        None,
        Some(&sketch_text("Old", &json!([{ "heading": "a" }]))),
    )
    .path;
    let fresh = shown(
        &rig,
        None,
        Some(&sketch_text("Fresh", &json!([{ "heading": "b" }]))),
    )
    .path;
    let gone = shown(
        &rig,
        None,
        Some(&sketch_text("Gone", &json!([{ "heading": "c" }]))),
    )
    .path;
    aged(&old, 20);
    aged(&fresh, 13);
    std::fs::remove_file(&gone).expect("deleted");
    assert_eq!(rig.query(PACKAGE, &Recent {}).len(), 3);

    assert_eq!(rig.request(PACKAGE, &Sweep {}), WitResult::Ok { value: () });
    let mut let_go: Vec<String> = rig
        .facts::<SketchLetGo>(PACKAGE)
        .into_iter()
        .map(|event| event.path)
        .collect();
    let_go.sort();
    let mut expected = vec![old.clone(), gone];
    expected.sort();
    assert_eq!(let_go, expected);
    assert!(!Path::new(&old).exists());
    assert!(Path::new(&fresh).exists());
    let recent = rig.query(PACKAGE, &Recent {});
    let [only] = recent.as_slice() else {
        panic!("expected one recent sketch, found {recent:?}");
    };
    assert_eq!(only.file.path, fresh);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn letting_go_deletes_only_a_recent_sketch() {
    let rig = rig();
    let path = shown(&rig, None, Some(&explanation())).path;
    let other = rig.dir().join("mine.sketch.json");
    std::fs::write(&other, explanation()).expect("written");
    let refused = rig.request(
        PACKAGE,
        &LetGo {
            path: other.display().to_string(),
        },
    );
    assert!(matches!(refused, WitResult::Err { .. }));
    assert!(other.exists());
    let done = rig.request(PACKAGE, &LetGo { path: path.clone() });
    assert_eq!(done, WitResult::Ok { value: () });
    assert!(!Path::new(&path).exists());
    assert!(rig.query(PACKAGE, &Recent {}).is_empty());
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn your_own_sketches_are_listed_and_a_plain_bar_draws_them() {
    let rig = rig();
    let yours = rig.dir().join("config/sketches");
    std::fs::create_dir_all(&yours).expect("folders");
    std::fs::write(yours.join("acme-stack.sketch.json"), explanation()).expect("written");
    std::fs::write(yours.join("notes.txt"), "not a sketch").expect("written");
    assert_eq!(rig.request(PACKAGE, &Sweep {}), WitResult::Ok { value: () });
    let listed: Vec<SketchesListed> = rig.facts(PACKAGE);
    let [listing] = listed.as_slice() else {
        panic!("expected one listing, found {listed:?}");
    };
    assert_eq!(listing.home, Home::Yours);
    let titles: Vec<&str> = listing
        .files
        .iter()
        .map(|file| file.title.as_str())
        .collect();
    assert_eq!(titles, ["Acme stack"]);

    assert_eq!(rig.request(PACKAGE, &Sweep {}), WitResult::Ok { value: () });
    assert_eq!(rig.facts::<SketchesListed>(PACKAGE).len(), 1);

    let path = yours.join("acme-stack.sketch.json").display().to_string();
    opened(&rig, PANEL, &path);
    let [opening]: [SketchOpened; 1] = rig.facts(PANEL).try_into().expect("one opened");
    assert_eq!(opening.file.home, Home::Yours);
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    let Block::Made(bar) = &panel[0] else {
        panic!("expected the bar first, found {panel:?}");
    };
    assert!(!bar.tinted);
    assert_eq!(bar.maker, None);
    assert_eq!(bar.label.as_deref(), Some("Yours"));
    assert!(bar.actions.is_empty());
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn recent_sketches_in_the_palette_open_their_sketch_and_reopening_one_keeps_its_maker() {
    let rig = rig_with_terminal();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo);
    let path = shown(&rig, None, Some(&explanation())).path;
    let WitResult::Ok { value: entries } = rig.request(PACKAGE, &RecentMenu {}) else {
        panic!("the menu failed");
    };
    let [entry] = entries.as_slice() else {
        panic!("expected one entry, found {entries:?}");
    };
    assert_eq!(entry.label, "How a right-click reaches an extension");
    assert_eq!(
        entry.description.as_deref(),
        Some("Claude in mozaic · just now")
    );
    let Does::Request(sent) = &entry.does else {
        panic!("expected a request, found {:?}", entry.does);
    };
    assert_eq!(sent.request, "show");
    let payload: Value = serde_json::from_str(&sent.payload).expect("JSON");
    assert_eq!(payload, json!({ "path": path }));

    let again = Show {
        path: Some(path.clone()),
        sketch: None,
        beside: None,
    };
    let reopened = rig.request(PACKAGE, &again);
    assert!(matches!(reopened, WitResult::Ok { .. }));
    let wanted = rig.shown_panels().pop().expect("a panel shown");
    assert_eq!(wanted.beside, None);
    let args: Value = serde_json::from_str(&wanted.args).expect("args are JSON");
    assert_eq!(args["maker"], CLAUDE);
    assert_eq!(rig.query(PACKAGE, &Recent {}).len(), 1);
}

fn remembering() -> String {
    serde_json::to_string_pretty(&json!({
        "title": "Acme stack",
        "state": { "ready": ["redirect"] },
        "blocks": [
            { "picks": { "state": "ready", "label": "Ready when", "many": true, "options": [
                { "value": "redirect", "label": "Sign-in redirects" },
                { "value": "health", "label": "Health is green" },
            ] } },
            { "choice": { "state": "env", "label": "Environment", "options": [
                { "value": "dev", "label": "Dev", "blocks": [{ "text": "Local stack" }] },
                { "value": "prod", "label": "Prod", "blocks": [{ "text": "Real data" }] },
            ] } },
            { "action": { "label": "Restart finance-ui", "request": "mozaic:terminal/run",
                "payload": { "command": "acme restart finance-ui" }, "terminal": "~/source/acme/acme-stack" } },
        ],
    }))
    .expect("a sketch encodes")
}

fn picks_of(blocks: &[Block]) -> Vec<String> {
    blocks
        .iter()
        .find_map(|block| match block {
            Block::Picks(list) => Some(list.chosen.clone()),
            _ => None,
        })
        .expect("a checklist")
}

fn chosen_of(blocks: &[Block]) -> (String, Option<String>) {
    let at = blocks
        .iter()
        .position(|block| matches!(block, Block::Choice(_)))
        .expect("a dropdown");
    let Block::Choice(choice) = &blocks[at] else {
        unreachable!("found a dropdown");
    };
    let under = match blocks.get(at + 1) {
        Some(Block::Text { value }) => Some(value.clone()),
        _ => None,
    };
    (choice.chosen.clone(), under)
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_checklist_and_a_dropdown_remember_what_you_pick_and_draw_it_again_at_once() {
    let rig = rig_all_at_once();
    let shown = shown(&rig, None, Some(&remembering()));
    opened(&rig, PANEL, &shown.path);
    let first = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(picks_of(&first), ["redirect"]);
    assert_eq!(
        chosen_of(&first),
        ("dev".to_owned(), Some("Local stack".to_owned()))
    );
    assert!(first.iter().all(|block| !matches!(block, Block::Action(_))));

    let both = Pick {
        key: "ready".to_owned(),
        values: vec!["redirect".to_owned(), "health".to_owned()],
    };
    assert_eq!(rig.request(PANEL, &both), WitResult::Ok { value: () });
    let ticked = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(picks_of(&ticked), ["redirect", "health"]);

    let prod = Choose {
        key: "env".to_owned(),
        chosen: "prod".to_owned(),
    };
    assert_eq!(rig.request(PANEL, &prod), WitResult::Ok { value: () });
    let switched = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(
        chosen_of(&switched),
        ("prod".to_owned(), Some("Real data".to_owned()))
    );
    assert_eq!(picks_of(&switched), ["redirect", "health"]);

    let facts: Vec<StateChanged> = rig.facts(PACKAGE);
    let keys: Vec<(&str, &str)> = facts
        .iter()
        .map(|fact| (fact.state.key.as_str(), fact.state.value.as_str()))
        .collect();
    assert_eq!(
        keys,
        [("ready", r#"["redirect","health"]"#), ("env", r#""prod""#)]
    );
    assert_eq!(rig.request(PANEL, &both), WitResult::Ok { value: () });
    assert_eq!(rig.facts::<StateChanged>(PACKAGE).len(), 2);
    let kept = rig.query(
        PACKAGE,
        &Remembered {
            path: shown.path.clone(),
        },
    );
    assert_eq!(kept.len(), 2);

    opened(&rig, "panel:again", &shown.path);
    let again = drawn_blocks(&rig, &drawing(&rig, "panel:again"));
    assert_eq!(picks_of(&again), ["redirect", "health"]);
    assert_eq!(chosen_of(&again).0, "prod");
}

fn prototype() -> String {
    serde_json::to_string_pretty(&json!({
        "title": "Sidebar",
        "blocks": [
            { "heading": "1. Layout" },
            { "text": "How apps share a sidebar" },
            { "tabs": { "state": "layout", "label": "Layout", "options": [
                { "value": "one", "label": "One at a time", "blocks": [{ "text": "One shows" }] },
                { "value": "tiled", "label": "Tiled", "blocks": [{ "text": "Tiles show" }] },
            ] } },
            { "heading": "2. Also" },
            { "picks": { "state": "also", "many": true, "options": [
                { "value": "keys", "label": "Keys", "description": "A key per button" },
            ] } },
            { "text": "That is all" },
        ],
    }))
    .expect("a sketch encodes")
}

fn texts_of(blocks: &[Block]) -> Vec<String> {
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Text { value } | Block::Markdown { value } => Some(value.clone()),
            _ => None,
        })
        .collect()
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_prototype_asks_one_question_at_a_time_and_remembers_the_step_after_a_restart() {
    let rig = rig();
    let shown = shown(&rig, None, Some(&prototype()));
    opened(&rig, PANEL, &shown.path);
    let first = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert!(matches!(first[0], Block::Tabs(_)));
    assert_eq!(texts_of(&first), ["How apps share a sidebar", "One shows"]);

    let tiled = Pick {
        key: "layout".to_owned(),
        values: vec!["tiled".to_owned()],
    };
    assert_eq!(rig.request(PANEL, &tiled), WitResult::Ok { value: () });
    let picked = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(
        texts_of(&picked),
        ["How apps share a sidebar", "Tiles show"]
    );

    let later = Step {
        chosen: "1".to_owned(),
    };
    assert_eq!(rig.request(PANEL, &later), WitResult::Ok { value: () });
    let second = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert!(texts_of(&second).is_empty());
    assert!(second.iter().any(|block| matches!(block, Block::Picks(_))));

    opened(&rig, "panel:again", &shown.path);
    let again = drawn_blocks(&rig, &drawing(&rig, "panel:again"));
    assert!(again.iter().any(|block| matches!(block, Block::Picks(_))));

    let review = Step {
        chosen: "review".to_owned(),
    };
    assert_eq!(rig.request(PANEL, &review), WitResult::Ok { value: () });
    let last = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(
        texts_of(&last),
        [
            "**Layout**\n\nTiled",
            "**Also**\n\nnothing ticked",
            "That is all"
        ]
    );

    let nowhere = Step {
        chosen: "7".to_owned(),
    };
    assert!(matches!(
        rig.request(PANEL, &nowhere),
        WitResult::Err { .. }
    ));
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_prototype_made_in_a_terminal_offers_to_send_only_on_its_review() {
    let rig = rig_with_terminal();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo);
    let shown = shown(&rig, None, Some(&prototype()));
    opened(&rig, PANEL, &shown.path);
    let sends = |blocks: &[Block]| {
        blocks
            .iter()
            .filter(|block| matches!(block, Block::Primary(send) if send.request == "mozaic:sketch/send"))
            .count()
    };
    for step in ["0", "1"] {
        let moved = Step {
            chosen: step.to_owned(),
        };
        assert_eq!(rig.request(PANEL, &moved), WitResult::Ok { value: () });
        assert_eq!(
            sends(&drawn_blocks(&rig, &drawing(&rig, PANEL))),
            0,
            "step {step}"
        );
    }
    let review = Step {
        chosen: "review".to_owned(),
    };
    assert_eq!(rig.request(PANEL, &review), WitResult::Ok { value: () });
    assert_eq!(sends(&drawn_blocks(&rig, &drawing(&rig, PANEL))), 1);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_panel_with_no_picks_is_drawn_as_a_page_whatever_the_setting() {
    let rig = rig();
    let shown = shown(&rig, None, Some(&explanation()));
    opened(&rig, PANEL, &shown.path);
    let blocks = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert!(blocks.iter().all(|block| !matches!(block, Block::Tabs(_))));
    assert_eq!(blocks.len(), 3);
}

fn note_under(blocks: &[Block]) -> (String, Option<String>) {
    let at = blocks
        .iter()
        .position(|block| matches!(block, Block::Choice(_)))
        .expect("a dropdown");
    let (note, ask) = match (blocks.get(at + 2), blocks.get(at + 3)) {
        (Some(Block::Text { value }), Some(Block::Ask(ask))) => (Some(value.clone()), ask),
        (Some(Block::Ask(ask)), _) => (None, ask),
        other => panic!("expected a note under the dropdown, found {other:?}"),
    };
    (ask.label.clone(), note)
}

fn noted(key: &str, text: &str) -> Note {
    Note {
        key: key.to_owned(),
        text: text.to_owned(),
    }
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_note_under_a_pick_is_remembered_drawn_changed_and_taken_away() {
    let rig = rig_all_at_once();
    let shown = shown(&rig, None, Some(&remembering()));
    opened(&rig, PANEL, &shown.path);
    let first = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(note_under(&first), ("Add a note…".to_owned(), None));
    assert!(first.iter().any(|block| matches!(block, Block::Ask(_))));

    let said = noted("env", "  only for terminals  ");
    assert_eq!(rig.request(PANEL, &said), WitResult::Ok { value: () });
    let with = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(
        note_under(&with),
        (
            "Change note…".to_owned(),
            Some("Note: only for terminals".to_owned())
        )
    );
    let facts: Vec<StateChanged> = rig.facts(PACKAGE);
    assert_eq!(facts[0].state.key, "env#note");
    assert_eq!(facts[0].state.value, r#""only for terminals""#);

    assert_eq!(
        rig.request(PANEL, &noted("env", "")),
        WitResult::Ok { value: () }
    );
    let without = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert_eq!(note_under(&without), ("Add a note…".to_owned(), None));

    opened(&rig, "panel:again", &shown.path);
    assert_eq!(
        note_under(&drawn_blocks(&rig, &drawing(&rig, "panel:again"))).0,
        "Add a note…"
    );
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_note_for_a_pick_the_file_does_not_have_or_too_long_is_refused() {
    let rig = rig_all_at_once();
    let shown = shown(&rig, None, Some(&remembering()));
    opened(&rig, PANEL, &shown.path);
    assert!(matches!(
        rig.request(PANEL, &noted("nope", "hello")),
        WitResult::Err { .. }
    ));
    assert!(matches!(
        rig.request(PANEL, &noted("env", &"x".repeat(2_001))),
        WitResult::Err { .. }
    ));
    assert_eq!(rig.facts::<StateChanged>(PACKAGE).len(), 0);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_sketch_made_in_a_terminal_ends_with_a_button_that_sends_its_picks_to_that_agent() {
    let rig = rig_with_terminal_all_at_once();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo);
    let shown = shown(&rig, None, Some(&remembering()));
    opened(&rig, PANEL, &shown.path);
    assert_eq!(
        rig.request(PANEL, &noted("env", "keep it")),
        WitResult::Ok { value: () }
    );
    let blocks = drawn_blocks(&rig, &drawing(&rig, PANEL));
    let [.., Block::Primary(send), Block::Action(close)] = blocks.as_slice() else {
        panic!(
            "expected Send my picks and Send and close last, found {:?}",
            blocks.last()
        );
    };
    assert_eq!(send.label, "Send my picks");
    assert_eq!(send.request, "mozaic:sketch/send");
    assert_eq!(send.payload, r#"{"close":false}"#);
    assert_eq!(send.strm, None);
    assert_eq!(close.label, "Send and close");
    assert_eq!(close.payload, r#"{"close":true}"#);
    let _ = repo;
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn sending_when_the_agent_cannot_take_the_picks_answers_the_problem_and_keeps_the_button() {
    let rig = rig_with_terminal_all_at_once();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo);
    let shown = shown(&rig, None, Some(&remembering()));
    opened(&rig, PANEL, &shown.path);
    let send = SendPicks { close: true };
    assert!(matches!(rig.request(PANEL, &send), WitResult::Err { .. }));
    assert!(rig.facts::<PicksSent>(PACKAGE).is_empty());
    let blocks = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert!(matches!(blocks.last(), Some(Block::Action(_))));
    assert!(
        blocks
            .iter()
            .any(|block| matches!(block, Block::Primary(_)))
    );
    assert!(blocks.iter().all(|block| !matches!(block, Block::Row(_))));
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_sketch_with_no_maker_or_no_picks_has_no_send_button() {
    let rig = rig_all_at_once();
    let made = shown(&rig, None, Some(&remembering()));
    let open = Open {
        path: made.path.clone(),
        maker: None,
        pinned: None,
    };
    assert_eq!(rig.request(PANEL, &open), WitResult::Ok { value: () });
    let blocks = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert!(
        blocks
            .iter()
            .all(|block| !matches!(block, Block::Primary(_)))
    );

    let rig = rig_with_terminal_all_at_once();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo);
    let plain = shown(&rig, None, Some(&explanation()));
    opened(&rig, PANEL, &plain.path);
    let blocks = drawn_blocks(&rig, &drawing(&rig, PANEL));
    assert!(
        blocks
            .iter()
            .all(|block| !matches!(block, Block::Primary(_)))
    );
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_pick_the_file_does_not_offer_is_refused_and_remembers_nothing() {
    let rig = rig_all_at_once();
    let shown = shown(&rig, None, Some(&remembering()));
    opened(&rig, PANEL, &shown.path);
    let unknown_key = Pick {
        key: "nope".to_owned(),
        values: Vec::new(),
    };
    let unknown_option = Pick {
        key: "ready".to_owned(),
        values: vec!["gone".to_owned()],
    };
    let wrong_kind = Choose {
        key: "ready".to_owned(),
        chosen: "health".to_owned(),
    };
    assert!(matches!(
        rig.request(PANEL, &unknown_key),
        WitResult::Err { .. }
    ));
    assert!(matches!(
        rig.request(PANEL, &unknown_option),
        WitResult::Err { .. }
    ));
    assert!(matches!(
        rig.request(PANEL, &wrong_kind),
        WitResult::Err { .. }
    ));
    assert!(matches!(
        rig.request(CLAUDE, &unknown_key),
        WitResult::Err { .. }
    ));
    assert_eq!(rig.facts::<StateChanged>(PACKAGE).len(), 0);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_button_for_a_terminal_that_is_not_open_is_left_out_and_the_banner_says_so() {
    let rig = rig_all_at_once();
    let shown = shown(&rig, None, Some(&remembering()));
    opened(&rig, PANEL, &shown.path);
    let drawing = drawing(&rig, PANEL);
    assert_eq!(drawing.problems.len(), 1);
    assert_eq!(drawing.problems[0].at, "blocks[2].action.terminal");
    assert!(
        drawing.problems[0]
            .message
            .starts_with("no terminal is open in ~/source/acme/acme-stack")
    );
    assert!(shown.problems.is_empty());
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    assert!(matches!(
        panel.as_slice(),
        [Block::Made(_), Block::Banner(_), Block::Stored(_)]
    ));
}

const PNG: &[u8] = b"\x89PNG\r\n\x1a\nthe rest of a render";
const SVG: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>";

fn pictures_sketch(repo: &Path, name: &str, blocks: &Value) -> String {
    let folder = repo.join(".mozaic/sketches");
    std::fs::create_dir_all(&folder).expect("folders");
    let path = folder.join(name);
    std::fs::write(&path, sketch_text("Pictures", blocks)).expect("written");
    path.display().to_string()
}

fn images_of(blocks: &[Block]) -> Vec<&mozaic_ui::Image> {
    blocks
        .iter()
        .filter_map(|block| match block {
            Block::Image(image) => Some(image),
            _ => None,
        })
        .collect()
}

fn problems_of(drawing: &Drawing) -> Vec<(String, String)> {
    drawing
        .problems
        .iter()
        .map(|problem| (problem.at.clone(), problem.message.clone()))
        .collect()
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_sketch_shows_pictures_from_its_folder_and_its_project_through_the_content_store() {
    let rig = rig();
    let repo = repo_in(&rig);
    let folder = repo.join(".mozaic/sketches");
    std::fs::create_dir_all(folder.join("shots")).expect("folders");
    std::fs::write(folder.join("shots/bar.png"), PNG).expect("a png");
    std::fs::create_dir_all(repo.join("docs")).expect("folders");
    std::fs::write(repo.join("docs/flow.svg"), SVG).expect("an svg");
    let full = repo.join("docs/flow.svg").display().to_string();
    let path = pictures_sketch(
        &repo,
        "pictures.sketch.json",
        &json!([
            { "heading": "Two renders" },
            { "image": { "path": "shots/bar.png", "alt": "The sketch bar", "caption": "Tinted", "width": 480 } },
            { "image": { "path": "../../docs/flow.svg", "alt": "The flow" } },
            { "image": { "path": full, "alt": "The flow again", "caption": "By full path" } },
        ]),
    );
    let shown = shown(&rig, Some(&path), None);
    assert!(shown.problems.is_empty(), "{:?}", shown.problems);
    opened(&rig, PANEL, &path);
    let drawing = drawing(&rig, PANEL);
    assert!(drawing.problems.is_empty(), "{:?}", drawing.problems);
    let blocks = drawn_blocks(&rig, &drawing);
    let images = images_of(&blocks);
    assert_eq!(images.len(), 3);
    let png = rig.put("sketch-image", PNG);
    let svg = rig.put("sketch-image", SVG.as_bytes());
    assert_eq!(images[0].alt, "The sketch bar");
    assert_eq!(images[0].caption.as_deref(), Some("Tinted"));
    assert_eq!(images[0].width, Some(480));
    assert_eq!(images[0].content.as_deref(), Some(png.hash.as_str()));
    assert_eq!(images[0].format, Some(mozaic_ui::ImageFormat::Png));
    assert_eq!(images[1].content.as_deref(), Some(svg.hash.as_str()));
    assert_eq!(images[1].format, Some(mozaic_ui::ImageFormat::Svg));
    assert_eq!(images[2].content, images[1].content);
    assert_eq!(rig.read(&svg.hash), SVG);
    assert!(images.iter().all(|image| image.load.is_none()));
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_picture_outside_its_folder_and_project_missing_too_big_or_not_a_picture_is_named_in_the_banner()
 {
    let rig = rig();
    let repo = repo_in(&rig);
    let folder = repo.join(".mozaic/sketches");
    std::fs::create_dir_all(&folder).expect("folders");
    let elsewhere = rig.dir().join("elsewhere");
    std::fs::create_dir_all(&elsewhere).expect("folders");
    std::fs::write(elsewhere.join("secret.png"), PNG).expect("a png");
    std::fs::write(folder.join("fine.png"), PNG).expect("a png");
    std::fs::write(folder.join("page.png"), "<html>not a picture</html>").expect("a page");
    std::fs::write(folder.join("huge.png"), vec![0_u8; (5 << 20) + 1]).expect("a big file");
    let outside = elsewhere.join("secret.png").display().to_string();
    let path = pictures_sketch(
        &repo,
        "wrong.sketch.json",
        &json!([
            { "image": { "path": "fine.png", "alt": "Fine" } },
            { "image": { "path": "../../../elsewhere/secret.png", "alt": "Outside" } },
            { "image": { "path": outside, "alt": "Outside by full path" } },
            { "image": { "path": "gone.png", "alt": "Gone" } },
            { "image": { "path": "huge.png", "alt": "Huge" } },
            { "image": { "path": "page.png", "alt": "Not a picture" } },
            { "image": { "path": "fine.png" } },
        ]),
    );
    let shown = shown(&rig, Some(&path), None);
    let said = |problems: &[mozaic_sketch::Problem]| -> Vec<(String, String)> {
        problems
            .iter()
            .map(|problem| (problem.at.clone(), problem.message.clone()))
            .collect()
    };
    assert_eq!(
        said(&shown.problems)
            .iter()
            .map(|(at, _)| at.as_str())
            .collect::<Vec<_>>(),
        [
            "blocks[6].image.alt",
            "blocks[1].image.path",
            "blocks[2].image.path",
            "blocks[3].image.path",
            "blocks[4].image.path",
            "blocks[5].image.path",
        ]
    );
    opened(&rig, PANEL, &path);
    let drawing = drawing(&rig, PANEL);
    let problems = problems_of(&drawing);
    let messages: Vec<&str> = problems
        .iter()
        .map(|(_, message)| message.as_str())
        .collect();
    assert!(
        messages[1].starts_with("“../../../elsewhere/secret.png” is outside this sketch's folder")
    );
    assert!(messages[2].contains("is outside this sketch's folder and its project"));
    assert!(messages[3].starts_with("“gone.png” isn't there: "));
    assert_eq!(
        messages[4],
        "“huge.png” is 5.0 MB, and a picture in a sketch is at most 5 MB"
    );
    assert_eq!(
        messages[5],
        "“page.png” isn't a PNG, JPEG, GIF, or SVG picture"
    );
    let panel: Vec<Block> = rig.query(PANEL, &Panel {});
    let [Block::Made(_), Block::Banner(banner), Block::Stored(_)] = panel.as_slice() else {
        panic!("expected a banner over the drawing, found {panel:?}");
    };
    assert!(
        banner
            .output
            .as_deref()
            .is_some_and(|output| output.contains("blocks[3].image.path: “gone.png” isn't there"))
    );
    let blocks = drawn_blocks(&rig, &drawing);
    assert_eq!(images_of(&blocks).len(), 1);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_picture_that_changes_draws_again_with_its_new_content_and_a_big_one_draws_within_budget() {
    let rig = rig();
    let repo = repo_in(&rig);
    let folder = repo.join(".mozaic/sketches");
    std::fs::create_dir_all(&folder).expect("folders");
    let mut big = PNG.to_vec();
    big.resize((5 << 20) - 16, 7);
    std::fs::write(folder.join("render.png"), &big).expect("a png");
    let path = pictures_sketch(
        &repo,
        "big.sketch.json",
        &json!([{ "image": { "path": "render.png", "alt": "A render" } }]),
    );
    opened(&rig, PANEL, &path);
    let first = drawing(&rig, PANEL);
    assert!(first.problems.is_empty(), "{:?}", first.problems);
    let blocks = drawn_blocks(&rig, &first);
    let before = images_of(&blocks)[0].content.clone();
    assert_eq!(
        before.as_deref(),
        Some(rig.put("sketch-image", &big).hash.as_str())
    );

    std::fs::write(folder.join("render.png"), PNG).expect("a new png");
    opened(&rig, PANEL, &path);
    let second = drawing(&rig, PANEL);
    let blocks = drawn_blocks(&rig, &second);
    assert_ne!(images_of(&blocks)[0].content, before);
    assert_eq!(
        images_of(&blocks)[0].content.as_deref(),
        Some(rig.put("sketch-image", PNG).hash.as_str())
    );
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_recent_sketch_may_show_pictures_from_the_project_of_the_terminal_that_made_it() {
    let rig = rig_with_terminal();
    let repo = repo_in(&rig);
    terminal_in(&rig, &repo.join("app"));
    std::fs::create_dir_all(repo.join("shots")).expect("folders");
    std::fs::write(repo.join("shots/bar.png"), PNG).expect("a png");
    let elsewhere = rig.dir().join("elsewhere.png");
    std::fs::write(&elsewhere, PNG).expect("a png");
    let inside = repo.join("shots/bar.png").display().to_string();
    let text = sketch_text(
        "From a terminal",
        &json!([
            { "image": { "path": inside, "alt": "In the project" } },
            { "image": { "path": elsewhere.display().to_string(), "alt": "Outside it" } },
        ]),
    );
    let shown = shown(&rig, None, Some(&text));
    let said: Vec<&str> = shown
        .problems
        .iter()
        .map(|problem| problem.at.as_str())
        .collect();
    assert_eq!(said, ["blocks[1].image.path"]);
    opened(&rig, PANEL, &shown.path);
    let drawing = drawing(&rig, PANEL);
    let blocks = drawn_blocks(&rig, &drawing);
    assert_eq!(images_of(&blocks).len(), 1);
    assert_eq!(problems_of(&drawing).len(), 1);
}

const AGENT: &str = "terminal:a";
const ATTENTION: &str = "mozaic:attention";

fn rig_asking() -> Rig {
    let rig = Rig::with_settings(
        &[
            "extensions/sketch",
            "extensions/terminal",
            "extensions/attention",
            "extensions/agent",
        ],
        "",
    );
    rig.log(
        "mozaic:agent",
        &ProviderReady {
            provider: Provider {
                provider: "claude".into(),
                name: "Claude".into(),
                program: "claude-agent-acp".into(),
                args: Vec::new(),
                env: Vec::new(),
                agent_version: "2.1.308".into(),
                adapter_version: Some("0.94.0".into()),
                adapter: None,
                meta: Some(SessionMeta {
                    allowed_tools: ["claudeCode", "options", "allowedTools"]
                        .map(Into::into)
                        .to_vec(),
                    tool_response: ["claudeCode", "toolResponse"].map(Into::into).to_vec(),
                }),
                sign_in: None,
                start_mode: None,
                fallback: false,
                folder: None,
                place: None,
            },
        },
    );
    let repo = repo_in(&rig);
    rig.log(
        AGENT,
        &SessionStarted {
            shell: "zsh".to_owned(),
            cwd: repo.display().to_string(),
            reason: SessionReason::Started,
        },
    );
    rig
}

fn drawn_by_agent(rig: &Rig, sketch: &str) -> Shown {
    let show = Show {
        path: None,
        sketch: Some(sketch.to_owned()),
        beside: None,
    };
    match rig.request(AGENT, &show) {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("show failed: {value}"),
    }
}

fn opened_by_agent(rig: &Rig, path: &str) {
    let open = Open {
        path: path.to_owned(),
        maker: Some(AGENT.to_owned()),
        pinned: None,
    };
    assert_eq!(rig.request(PANEL, &open), WitResult::Ok { value: () });
}

fn waiting_signal(rig: &Rig) -> Option<Signal> {
    rig.query(ATTENTION, &Signals {})
        .into_iter()
        .find(|signal| signal.source == PACKAGE)
}

fn waiting_until(rig: &Rig, what: &str, found: impl Fn(&Signal) -> bool) -> Signal {
    until(what, || waiting_signal(rig).filter(|signal| found(signal)))
}

fn gone_from_the_inbox(rig: &Rig) {
    until("the signal to go", || {
        waiting_signal(rig).is_none().then_some(())
    });
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_prototype_shown_by_a_terminal_waits_in_the_inbox_with_its_questions_and_a_button_that_opens_it()
 {
    let rig = rig_asking();
    let made = drawn_by_agent(&rig, &prototype());
    let signal = waiting_until(&rig, "the signal to be raised", |_| true);
    assert_eq!(signal.key, made.path);
    assert_eq!(signal.severity, Severity::Warn);
    assert_eq!(signal.title, "Sidebar · 2 questions waiting");
    assert_eq!(signal.panel.as_deref(), Some(AGENT));
    let [open] = signal.actions.as_slice() else {
        panic!("expected one button, found {:?}", signal.actions);
    };
    assert_eq!(open.label, "Open");
    assert_eq!(open.strm, AGENT);
    assert_eq!(open.request, "mozaic:sketch/show-unanswered");
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn a_sketch_with_no_questions_or_no_terminal_that_made_it_waits_for_nothing() {
    let rig = rig_asking();
    drawn_by_agent(&rig, &explanation());
    let loose = Rig::new(&[
        "extensions/sketch",
        "extensions/attention",
        "extensions/terminal",
    ]);
    let made = shown(&loose, None, Some(&prototype()));
    opened(&loose, PANEL, &made.path);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(waiting_signal(&rig).is_none());
    assert!(waiting_signal(&loose).is_none());
}

fn pick_one(rig: &Rig, key: &str, value: &str) {
    let pick = Pick {
        key: key.to_owned(),
        values: vec![value.to_owned()],
    };
    assert_eq!(rig.request(PANEL, &pick), WitResult::Ok { value: () });
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn picking_updates_how_many_are_answered_and_a_dismissed_signal_stays_dismissed() {
    let rig = rig_asking();
    let path = drawn_by_agent(&rig, &prototype()).path;
    opened_by_agent(&rig, &path);
    waiting_until(&rig, "the signal", |_| true);
    pick_one(&rig, "layout", "tiled");
    waiting_until(&rig, "one answered", |signal| {
        signal.title == "Sidebar · 2 questions waiting · 1 of 2 answered"
    });
    let dismissed = Dismiss {
        source: PACKAGE.to_owned(),
        key: path.clone(),
    };
    assert_eq!(
        rig.request(ATTENTION, &dismissed),
        DismissReply::Ok { value: () }
    );
    gone_from_the_inbox(&rig);
    pick_one(&rig, "layout", "one");
    let key = Pick {
        key: "also".to_owned(),
        values: vec!["keys".to_owned()],
    };
    assert_eq!(rig.request(PANEL, &key), WitResult::Ok { value: () });
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(waiting_signal(&rig).is_none());
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn the_button_opens_the_sketch_at_its_first_unanswered_question_or_its_review() {
    let rig = rig_asking();
    let path = drawn_by_agent(&rig, &prototype()).path;
    opened_by_agent(&rig, &path);
    pick_one(&rig, "layout", "tiled");
    let open = ShowUnanswered { path: path.clone() };
    let reply = rig.request(AGENT, &open);
    assert!(matches!(reply, WitResult::Ok { .. }), "{reply:?}");
    let remembered = rig.query(PACKAGE, &Remembered { path: path.clone() });
    let step = |remembered: &[StateValue]| {
        remembered
            .iter()
            .find(|value| value.key == "#step")
            .map(|value| value.value.clone())
    };
    assert_eq!(step(&remembered).as_deref(), Some(r#""1""#));
    let key = Pick {
        key: "also".to_owned(),
        values: vec!["keys".to_owned()],
    };
    assert_eq!(rig.request(PANEL, &key), WitResult::Ok { value: () });
    assert!(matches!(
        rig.request(AGENT, &ShowUnanswered { path: path.clone() }),
        WitResult::Ok { .. }
    ));
    let remembered = rig.query(PACKAGE, &Remembered { path });
    assert_eq!(step(&remembered).as_deref(), Some(r#""review""#));
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn sending_the_picks_clears_the_signal_and_a_later_send_does_not_bring_it_back() {
    let rig = rig_asking();
    let path = drawn_by_agent(&rig, &prototype()).path;
    opened_by_agent(&rig, &path);
    waiting_until(&rig, "the signal", |_| true);
    pick_one(&rig, "layout", "tiled");
    let send = SendPicks { close: false };
    assert_eq!(rig.request(PANEL, &send), WitResult::Ok { value: () });
    gone_from_the_inbox(&rig);
    pick_one(&rig, "layout", "one");
    assert_eq!(rig.request(PANEL, &send), WitResult::Ok { value: () });
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(waiting_signal(&rig).is_none());
    assert_eq!(rig.facts::<PicksSent>(PACKAGE).len(), 2);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn letting_go_of_a_recent_sketch_lets_its_signal_go() {
    let rig = rig_asking();
    let path = drawn_by_agent(&rig, &prototype()).path;
    waiting_until(&rig, "the signal", |_| true);
    assert_eq!(
        rig.request(PACKAGE, &LetGo { path }),
        WitResult::Ok { value: () }
    );
    gone_from_the_inbox(&rig);
}

#[test]
#[ignore = "loads the built sketch extension, which the real tier builds"]
fn keeping_a_sketch_that_waits_moves_its_signal_to_where_it_went() {
    let rig = rig_asking();
    let path = drawn_by_agent(&rig, &prototype()).path;
    waiting_until(&rig, "the signal", |_| true);
    let to = match rig.request(
        AGENT,
        &Keep {
            path: Some(path.clone()),
        },
    ) {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("keep failed: {value}"),
    };
    let moved = waiting_until(&rig, "the signal under its new path", |signal| {
        signal.key == to
    });
    assert_eq!(moved.title, "Sidebar · 2 questions waiting");
    until("the old signal to go", || {
        let all = rig.query(ATTENTION, &Signals {});
        (all.len() == 1).then_some(())
    });
}
