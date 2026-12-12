use mozaic_file::{OpenAt, Show};
use mozaic_test::Rig;
use mozaic_wit_json::WitResult;

#[test]
#[ignore = "loads the built file extension, which the real tier builds"]
fn a_file_claude_opens_goes_beside_the_terminal_it_was_asked_on() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("notes.md");
    std::fs::write(&path, "one\ntwo\nthree\n").unwrap();
    let path = path.display().to_string();
    let rig = Rig::new(&["extensions/file"]);
    let shown = rig.request("panel:claude", &Show { path: path.clone() });
    assert_eq!(shown, WitResult::Ok { value: () });
    let opened = rig.request(
        "panel:claude",
        &OpenAt {
            path: path.clone(),
            line: 3,
        },
    );
    assert_eq!(opened, WitResult::Ok { value: () });
    let panels = rig.shown_panels();
    let previews: Vec<bool> = panels
        .iter()
        .map(|panel| panel.args.contains("\"preview\":true"))
        .collect();
    assert_eq!(previews, [false, true]);
    let placed: Vec<(Option<String>, Option<u32>)> = panels
        .into_iter()
        .map(|panel| (panel.beside, panel.line))
        .collect();
    assert_eq!(
        placed,
        [
            (Some("panel:claude".to_owned()), None),
            (Some("panel:claude".to_owned()), Some(3)),
        ]
    );
}
