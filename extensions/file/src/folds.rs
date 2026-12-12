use std::path::Path;

use mozaic_ui::{Badge, Block, Editor, FileTree, Here, Image, NearbyPanel, TextView, TreeRoot};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::browse::{branch, inside};
use crate::{TEXT, is_image};

use crate::mozaic_file::{
    ExplorerReply, FileKept, FileOpened, FilePreviewed, FileReply, FileSaved, Fold, OpenPath,
    OpenedFile, PACKAGE, PanelReply, PathReply, PreviewingReply, TitleReply, Upcasters, View,
    ViewChanged, v0_3_0, v0_4_0,
};

const NO_FOLDERS_TITLE: &str = "No folders yet";
const NO_FOLDERS: &str = "Open a terminal in a repo, or add a folder.";
const NO_WORKSPACE_TITLE: &str = "No workspace open";
const NO_WORKSPACE: &str = "Open a workspace to see its folders.";
const NO_ROOTS_ICON: &str = "folder";
const TERMINAL: &str = "mozaic:terminal";
const UNNAMED: &str = "File";
const ROOT: &str = "root";
const HIDDEN: &str = "show-hidden";
const CHANGED: &str = "folders-changed";

fn named(name: &str) -> Option<String> {
    Some(name.to_owned())
}

fn shown(file: &OpenedFile) -> Block {
    if is_image(&file.path) {
        Block::Image(picture(file))
    } else {
        Block::Editor(editor(file))
    }
}

fn picture(file: &OpenedFile) -> Image {
    Image {
        alt: Path::new(&file.path).file_name().map_or_else(
            || file.path.clone(),
            |name| name.to_string_lossy().into_owned(),
        ),
        caption: None,
        width: None,
        content: None,
        format: None,
        path: Some(file.path.clone()),
        load: named("image"),
    }
}

fn editor(file: &OpenedFile) -> Editor {
    Editor {
        path: file.path.clone(),
        load: "load".to_owned(),
        save: named("save"),
        args: None,
        content_kind: TEXT.to_owned(),
        changed: named("file-changed"),
        view: match file.view {
            View::Read => TextView::Read,
            View::Edit => TextView::Edit,
        },
        set_view: named("set-view"),
        image: named("image"),
        wrap_lines: named("wrap-lines"),
        line_numbers: named("line-numbers"),
        close_brackets: named("close-brackets"),
    }
}

fn short(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_owned(),
    }
}

fn front<'a>(terminals: &[&'a NearbyPanel]) -> Option<&'a NearbyPanel> {
    terminals
        .iter()
        .find(|terminal| terminal.front)
        .or_else(|| terminals.first())
        .copied()
}

fn working_in<'a>(terminals: &[&'a NearbyPanel], folder: &str) -> Option<&'a NearbyPanel> {
    let within: Vec<&NearbyPanel> = terminals
        .iter()
        .filter(|terminal| {
            terminal
                .folder
                .as_deref()
                .is_some_and(|cwd| inside(cwd, folder))
        })
        .copied()
        .collect();
    front(&within)
}

fn folder_name(folder: &str) -> String {
    Path::new(folder).file_name().map_or_else(
        || folder.to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn root(folder: &str, here: &Here, terminals: &[&NearbyPanel], several: bool) -> TreeRoot {
    let beside = front(terminals).map(|terminal| terminal.panel.as_str());
    let working = working_in(terminals, folder);
    let in_front = several
        && front(terminals)
            .and_then(|terminal| terminal.folder.as_deref())
            .is_some_and(|cwd| inside(cwd, folder));
    TreeRoot {
        path: folder.to_owned(),
        label: folder_name(folder),
        detail: working.is_none().then(|| short(folder, &here.home)),
        badges: in_front
            .then(|| Badge {
                text: "front".to_owned(),
                tone: None,
                color: None,
            })
            .into_iter()
            .collect(),
        top: branch(folder, beside),
        place: working.map(|_| format!("{PACKAGE}/{ROOT}")),
        strm: working.map(|terminal| terminal.panel.clone()),
    }
}

fn explorer(here: &Here) -> Vec<Block> {
    let terminals: Vec<&NearbyPanel> = here
        .panels
        .iter()
        .filter(|panel| panel.kind == TERMINAL && panel.folder.is_some())
        .collect();
    let folders = here.folders.as_deref().unwrap_or_default();
    let (no_roots_title, no_roots) = if here.workspace.is_some() {
        (NO_FOLDERS_TITLE, NO_FOLDERS)
    } else {
        (NO_WORKSPACE_TITLE, NO_WORKSPACE)
    };
    vec![Block::FileTree(FileTree {
        label: "Files".to_owned(),
        roots: folders
            .iter()
            .map(|folder| root(folder, here, &terminals, folders.len() > 1))
            .collect(),
        empty: Some("Empty".to_owned()),
        no_roots: Some(no_roots.to_owned()),
        no_roots_title: Some(no_roots_title.to_owned()),
        no_roots_icon: Some(NO_ROOTS_ICON.to_owned()),
        panel: front(&terminals).map(|terminal| terminal.panel.clone()),
        hidden: Some(HIDDEN.to_owned()),
        workspace: here.workspace.clone(),
        changed: named(CHANGED),
    })]
}

#[derive(Default, Serialize, Deserialize)]
pub struct FilePanel {
    file: Option<OpenedFile>,
    #[serde(default)]
    previewing: bool,
}

impl Fold for FilePanel {
    fn file_opened(&mut self, event: Event<FileOpened>) -> Result<(), String> {
        self.file = Some(event.payload.file);
        self.previewing = false;
        Ok(())
    }

    fn file_previewed(&mut self, event: Event<FilePreviewed>) -> Result<(), String> {
        self.file = Some(event.payload.file);
        self.previewing = true;
        Ok(())
    }

    fn file_kept(&mut self, _event: Event<FileKept>) -> Result<(), String> {
        self.previewing = false;
        Ok(())
    }

    fn view_changed(&mut self, event: Event<ViewChanged>) -> Result<(), String> {
        let file = self
            .file
            .as_mut()
            .ok_or_else(|| "a view changed before a file was opened".to_owned())?;
        file.view = event.payload.view;
        Ok(())
    }

    fn file_saved(&mut self, _event: Event<FileSaved>) -> Result<(), String> {
        Ok(())
    }

    fn file(&self) -> FileReply {
        self.file.clone()
    }

    fn title(&self) -> TitleReply {
        self.file
            .as_ref()
            .and_then(|file| Path::new(&file.path).file_name())
            .map_or_else(
                || UNNAMED.to_owned(),
                |name| name.to_string_lossy().into_owned(),
            )
    }

    fn path(&self) -> PathReply {
        self.file.as_ref().map(|file| file.path.clone())
    }

    fn previewing(&self) -> PreviewingReply {
        self.previewing
    }

    fn panel(&self) -> PanelReply {
        self.file.iter().map(shown).collect()
    }

    fn explorer(&self, here: Here) -> ExplorerReply {
        explorer(&here)
    }
}

impl Upcasters for FilePanel {
    fn open_path_0_4_0(old: v0_4_0::OpenPath) -> OpenPath {
        OpenPath {
            path: old.path,
            view: old.view.map(|view| match view {
                v0_4_0::View::Read => View::Read,
                v0_4_0::View::Edit => View::Edit,
            }),
            preview: None,
        }
    }

    fn file_opened_0_3_0(old: v0_3_0::FileOpened) -> FileOpened {
        let view = match old.view {
            v0_3_0::View::Read => View::Read,
            v0_3_0::View::Edit => View::Edit,
        };
        FileOpened {
            file: OpenedFile {
                path: old.path,
                view,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    use mozaic_fold::testing::Folded;

    fn folded() -> Folded<FilePanel> {
        mozaic_fold::folded!(FilePanel, crate::mozaic_file).on("file:a")
    }

    trait Opened {
        fn file(&self) -> Value;
    }

    impl Opened for Folded<FilePanel> {
        fn file(&self) -> Value {
            self.ask("file", json!({}))
        }
    }

    fn here(folders: Value) -> Value {
        let terminal = |panel: &str, folder: &str, front: bool| json!({"panel": panel, "kind": "mozaic:terminal", "title": panel, "folder": folder, "front": front});
        json!({"here": {
            "workspace": "workspace:a",
            "panels": [
                terminal("terminal:1", "/Users/me/api", false),
                {"panel": "file:1", "kind": "mozaic:file", "title": "README.md", "folder": null, "front": false},
                terminal("terminal:2", "/Users/me/web/src", true),
            ],
            "chosen": null,
            "home": "/Users/me",
            "folders": folders,
        }})
    }

    #[test]
    fn files_shows_the_workspaces_folders_each_with_a_terminal_working_in_it() {
        let folded = folded();
        let tree = &folded.ask(
            "explorer",
            here(json!(["/Users/me/web", "/Users/me/Notes"])),
        )[0];
        assert_eq!(tree["_tag"], "fileTree");
        assert_eq!(tree["workspace"], "workspace:a");
        assert_eq!(tree["panel"], "terminal:2");
        assert_eq!(tree["hidden"], "show-hidden");
        assert_eq!(tree["changed"], "folders-changed");
        let web = &tree["roots"][0];
        assert_eq!(web["label"], "web");
        assert_eq!(web["detail"], Value::Null);
        assert_eq!(web["badges"][0]["text"], "front");
        assert_eq!(web["place"], "mozaic:file/root");
        assert_eq!(web["strm"], "terminal:2");
        assert_eq!(
            web["top"]["payload"],
            json!({"path": "/Users/me/web", "beside": "terminal:2"}).to_string()
        );
        assert_eq!(web["top"]["lists"], "/Users/me/web");
        let notes = &tree["roots"][1];
        assert_eq!(notes["label"], "Notes");
        assert_eq!(notes["detail"], "~/Notes");
        assert_eq!(notes["badges"], json!([]));
        assert_eq!(notes["place"], Value::Null);
        let alone = &folded.ask("explorer", here(json!(["/Users/me/web"])))[0];
        assert_eq!(alone["roots"][0]["badges"], json!([]));
    }

    #[test]
    fn files_without_folders_or_a_workspace_says_what_to_do() {
        let folded = folded();
        let none = &folded.ask("explorer", here(Value::Null))[0];
        assert_eq!(none["roots"], json!([]));
        assert_eq!(
            (
                &none["noRootsIcon"],
                &none["noRootsTitle"],
                &none["noRoots"]
            ),
            (
                &json!("folder"),
                &json!(NO_FOLDERS_TITLE),
                &json!(NO_FOLDERS)
            )
        );
        let nowhere = &folded.ask(
            "explorer",
            json!({"here": {"workspace": null, "panels": [], "chosen": null, "home": "/Users/me", "folders": null}}),
        )[0];
        assert_eq!(
            (&nowhere["noRootsTitle"], &nowhere["noRoots"]),
            (&json!(NO_WORKSPACE_TITLE), &json!(NO_WORKSPACE))
        );
        assert_eq!(nowhere["panel"], Value::Null);
    }

    #[test]
    fn a_folder_holds_what_is_under_it_and_nothing_beside_it() {
        assert!(inside("/repo", "/repo"));
        assert!(inside("/repo/src/lib.rs", "/repo"));
        assert!(!inside("/repository", "/repo"));
        assert!(inside("/tmp", "/"));
    }

    #[test]
    fn a_panel_knows_its_file_and_the_view_it_was_left_in() {
        let mut folded = folded();
        assert_eq!(folded.file(), Value::Null);
        assert!(
            folded
                .try_fold("view-changed", json!({"view": "edit"}))
                .is_err()
        );
        folded
            .try_fold(
                "file-opened",
                json!({"file": {"path": "/tmp/plan.md", "view": "read"}}),
            )
            .unwrap();
        folded
            .try_fold("view-changed", json!({"view": "edit"}))
            .unwrap();
        assert_eq!(
            folded.file(),
            json!({"path": "/tmp/plan.md", "view": "edit"})
        );
    }

    #[test]
    fn a_previewed_file_is_a_preview_until_it_is_kept_or_another_file_is_opened() {
        let mut folded = folded();
        assert_eq!(folded.ask("previewing", json!({})), json!(false));
        let previewed = |path: &str| json!({"file": {"path": path, "view": "read"}});
        folded
            .try_fold("file-previewed", previewed("/tmp/a.md"))
            .unwrap();
        assert_eq!(folded.ask("previewing", json!({})), json!(true));
        assert_eq!(folded.ask("path", json!({})), "/tmp/a.md");
        folded
            .try_fold("file-previewed", previewed("/tmp/b.md"))
            .unwrap();
        assert_eq!(folded.ask("previewing", json!({})), json!(true));
        assert_eq!(folded.ask("path", json!({})), "/tmp/b.md");
        folded
            .try_fold("file-kept", json!({"path": "/tmp/b.md"}))
            .unwrap();
        assert_eq!(folded.ask("previewing", json!({})), json!(false));
        assert_eq!(folded.ask("path", json!({})), "/tmp/b.md");
        folded
            .try_fold("file-previewed", previewed("/tmp/c.md"))
            .unwrap();
        folded
            .try_fold("file-opened", previewed("/tmp/d.md"))
            .unwrap();
        assert_eq!(folded.ask("previewing", json!({})), json!(false));
        assert_eq!(folded.ask("path", json!({})), "/tmp/d.md");
    }

    #[test]
    fn a_panel_is_its_file_in_the_editor_as_it_was_left() {
        let mut folded = folded();
        assert_eq!(folded.ask("panel", json!({})), json!([]));
        folded
            .try_fold(
                "file-opened",
                json!({"file": {"path": "/tmp/data.csv", "view": "read"}}),
            )
            .unwrap();
        let read = folded.ask("panel", json!({}));
        assert_eq!(read[0]["_tag"], "editor");
        assert_eq!(read[0]["path"], "/tmp/data.csv");
        assert_eq!(read[0]["view"], "read");
        assert_eq!(read[0]["setView"], "set-view");
        assert_eq!(read[0]["changed"], "file-changed");
        folded
            .try_fold("view-changed", json!({"view": "edit"}))
            .unwrap();
        assert_eq!(folded.ask("panel", json!({}))[0]["view"], "edit");
    }

    #[test]
    fn a_picture_file_is_shown_as_its_picture_rather_than_in_the_editor() {
        let mut folded = folded();
        folded
            .try_fold(
                "file-opened",
                json!({"file": {"path": "/tmp/trip/Beach.JPG", "view": "read"}}),
            )
            .unwrap();
        let shown = folded.ask("panel", json!({}));
        assert_eq!(shown[0]["_tag"], "image");
        assert_eq!(shown[0]["path"], "/tmp/trip/Beach.JPG");
        assert_eq!(shown[0]["load"], "image");
        assert_eq!(shown[0]["alt"], "Beach.JPG");
    }

    #[test]
    fn a_panel_is_named_for_its_file_and_keyed_by_its_path() {
        let mut folded = folded();
        assert_eq!(folded.ask("title", json!({})), "File");
        assert_eq!(folded.ask("path", json!({})), Value::Null);
        folded
            .try_fold(
                "file-opened",
                json!({"file": {"path": "/tmp/notes/plan.md", "view": "read"}}),
            )
            .unwrap();
        assert_eq!(folded.ask("title", json!({})), "plan.md");
        assert_eq!(folded.ask("path", json!({})), "/tmp/notes/plan.md");
    }
}
