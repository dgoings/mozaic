use mozaic_file::{Keep, OpenPath, Previewing};
use mozaic_test::Rig;
use mozaic_wit_json::WitResult;

fn open(preview: Option<bool>, path: &str) -> OpenPath {
    OpenPath {
        path: path.to_owned(),
        view: None,
        preview,
    }
}

fn written(name: &str) -> (tempfile::TempDir, String) {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join(name);
    std::fs::write(&path, "one\n").unwrap();
    let path = path.display().to_string();
    (folder, path)
}

#[test]
#[ignore = "loads the built file extension, which the real tier builds"]
fn a_file_opened_as_a_preview_stays_one_until_it_is_kept() {
    let (_folder, path) = written("notes.md");
    let rig = Rig::new(&["extensions/file"]);
    let opened = rig.request("file:a", &open(Some(true), &path));
    assert_eq!(opened, WitResult::Ok { value: () });
    assert!(rig.query("file:a", &Previewing {}));
    let kept = rig.request("file:a", &Keep {});
    assert_eq!(kept, WitResult::Ok { value: () });
    assert!(!rig.query("file:a", &Previewing {}));
}

#[test]
#[ignore = "loads the built file extension, which the real tier builds"]
fn a_file_opened_without_preview_is_its_own_and_keeping_it_changes_nothing() {
    let (_folder, path) = written("notes.md");
    let rig = Rig::new(&["extensions/file"]);
    rig.request("file:a", &open(None, &path));
    assert!(!rig.query("file:a", &Previewing {}));
    let kept = rig.request("file:a", &Keep {});
    assert_eq!(kept, WitResult::Ok { value: () });
    assert!(!rig.query("file:a", &Previewing {}));
}

#[test]
#[ignore = "loads the built file extension, which the real tier builds"]
fn a_preview_opens_to_keep_when_settings_turn_previews_off() {
    let (_folder, path) = written("notes.md");
    let rig = Rig::with_settings(
        &["extensions/file"],
        "[extensions.\"mozaic:file\"]\npreview = false\n",
    );
    rig.request("file:a", &open(Some(true), &path));
    assert!(!rig.query("file:a", &Previewing {}));
}
