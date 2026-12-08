use mozaic_canvas::{Layout, Pane, SetSplit, Split, SplitChanged};
use mozaic_test::Rig;
use mozaic_wit_json::WitResult;

const WORKSPACE: &str = "workspace:a";

fn pane(panel: &str, column: u32, columns: u32) -> Pane {
    Pane {
        panel: Some(panel.to_owned()),
        column,
        row: 0,
        columns,
        rows: 24,
    }
}

fn split(panes: Vec<Pane>) -> Split {
    Split {
        panes,
        focus: 0,
        shown: true,
    }
}

fn halves() -> Split {
    split(vec![pane("terminal:1", 0, 12), pane("file:2", 12, 12)])
}

fn refused(rig: &Rig, split: Split) -> String {
    match rig.request(WORKSPACE, &SetSplit { split }) {
        WitResult::Err { value } => value,
        WitResult::Ok { .. } => panic!("the split was accepted"),
    }
}

#[test]
#[ignore = "loads the built canvas extension, which the real tier builds"]
fn a_split_is_kept_only_when_its_panes_tile_the_grid() {
    let rig = Rig::new(&["extensions/canvas"]);
    assert_eq!(rig.query(WORKSPACE, &Layout {}).split, None);
    let accepted = rig.request(WORKSPACE, &SetSplit { split: halves() });
    assert_eq!(accepted, WitResult::Ok { value: () });
    let hole = split(vec![pane("terminal:1", 0, 12)]);
    let overlap = split(vec![pane("terminal:1", 0, 12), pane("file:2", 6, 18)]);
    let narrow = split(vec![pane("terminal:1", 0, 2), pane("file:2", 2, 22)]);
    let twice = split(vec![pane("terminal:1", 0, 12), pane("terminal:1", 12, 12)]);
    for (bad, reason) in [
        (hole, "leaving a hole"),
        (overlap, "overlaps"),
        (narrow, "at least 3 by 3"),
        (twice, "is in two panes"),
    ] {
        let said = refused(&rig, bad);
        assert!(said.contains(reason), "{said}");
    }
    assert_eq!(rig.facts::<SplitChanged>(WORKSPACE).len(), 1);
    assert_eq!(rig.query(WORKSPACE, &Layout {}).split, Some(halves()));
}
