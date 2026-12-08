use std::collections::BTreeSet;

use crate::mozaic_canvas::{Pane, Split};

const CELLS: u32 = 24;
const SMALLEST: u32 = 3;
const MOST: usize = 64;

fn at(pane: &Pane) -> String {
    format!("the pane at column {}, row {}", pane.column, pane.row)
}

fn off_grid(pane: &Pane) -> bool {
    u64::from(pane.column) + u64::from(pane.columns) > u64::from(CELLS)
        || u64::from(pane.row) + u64::from(pane.rows) > u64::from(CELLS)
}

fn pane_refusal(pane: &Pane) -> Option<String> {
    if off_grid(pane) {
        return Some(format!("{} runs off the {CELLS} by {CELLS} grid", at(pane)));
    }
    (pane.columns < SMALLEST || pane.rows < SMALLEST).then(|| {
        format!(
            "{} is {} by {} cells, and a pane is at least {SMALLEST} by {SMALLEST}",
            at(pane),
            pane.columns,
            pane.rows
        )
    })
}

fn overlap(a: &Pane, b: &Pane) -> bool {
    a.column < b.column + b.columns
        && b.column < a.column + a.columns
        && a.row < b.row + b.rows
        && b.row < a.row + a.rows
}

fn overlap_refusal(panes: &[Pane]) -> Option<String> {
    panes.iter().enumerate().find_map(|(index, a)| {
        panes[index + 1..]
            .iter()
            .find(|b| overlap(a, b))
            .map(|b| format!("{} overlaps {}", at(a), at(b)))
    })
}

fn hole_refusal(panes: &[Pane]) -> Option<String> {
    let covered: u32 = panes.iter().map(|pane| pane.columns * pane.rows).sum();
    let all = CELLS * CELLS;
    (covered != all)
        .then(|| format!("the panes cover {covered} of the grid's {all} cells, leaving a hole"))
}

fn repeated_refusal(panes: &[Pane]) -> Option<String> {
    let mut seen = BTreeSet::new();
    panes
        .iter()
        .filter_map(|pane| pane.panel.as_deref())
        .find(|panel| !seen.insert(*panel))
        .map(|panel| format!("`{panel}` is in two panes"))
}

fn focus_refusal(split: &Split) -> Option<String> {
    let panes = split.panes.len();
    let held = usize::try_from(split.focus).is_ok_and(|focus| focus < panes);
    (!held).then(|| {
        format!(
            "focus is pane {}, but the split has {panes} panes",
            split.focus
        )
    })
}

pub fn refusal(split: &Split) -> Option<String> {
    let panes = &split.panes;
    if panes.len() > MOST {
        return Some(format!(
            "a split holds at most {MOST} panes, not {}",
            panes.len()
        ));
    }
    panes
        .iter()
        .find_map(pane_refusal)
        .or_else(|| overlap_refusal(panes))
        .or_else(|| hole_refusal(panes))
        .or_else(|| focus_refusal(split))
        .or_else(|| repeated_refusal(panes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pane(panel: Option<&str>, column: u32, row: u32, columns: u32, rows: u32) -> Pane {
        Pane {
            panel: panel.map(str::to_owned),
            column,
            row,
            columns,
            rows,
        }
    }

    fn split(panes: Vec<Pane>, focus: u32) -> Split {
        Split {
            panes,
            focus,
            shown: true,
        }
    }

    fn halves() -> Vec<Pane> {
        vec![
            pane(Some("terminal:1"), 0, 0, 12, 24),
            pane(Some("file:2"), 12, 0, 12, 24),
        ]
    }

    #[test]
    fn a_halved_grid_is_a_split() {
        assert_eq!(refusal(&split(halves(), 1)), None);
        let whole = vec![pane(None, 0, 0, 24, 24)];
        assert_eq!(refusal(&split(whole, 0)), None);
    }

    #[test]
    fn a_split_that_does_not_tile_the_grid_is_refused() {
        let refused = [
            (
                vec![pane(None, 0, 0, 12, 24)],
                0,
                "the panes cover 288 of the grid's 576 cells, leaving a hole",
            ),
            (
                vec![pane(None, 0, 0, 12, 24), pane(None, 6, 0, 18, 24)],
                0,
                "the pane at column 0, row 0 overlaps the pane at column 6, row 0",
            ),
            (
                vec![pane(None, 0, 0, 2, 24), pane(None, 2, 0, 22, 24)],
                0,
                "the pane at column 0, row 0 is 2 by 24 cells, and a pane is at least 3 by 3",
            ),
            (
                vec![pane(None, 12, 0, 13, 24), pane(None, 0, 0, 12, 24)],
                0,
                "the pane at column 12, row 0 runs off the 24 by 24 grid",
            ),
            (
                vec![
                    pane(Some("terminal:1"), 0, 0, 12, 24),
                    pane(Some("terminal:1"), 12, 0, 12, 24),
                ],
                0,
                "`terminal:1` is in two panes",
            ),
            (halves(), 2, "focus is pane 2, but the split has 2 panes"),
            (
                vec![pane(None, 0, 0, 3, 3); 65],
                0,
                "a split holds at most 64 panes, not 65",
            ),
        ];
        for (panes, focus, reason) in refused {
            assert_eq!(refusal(&split(panes, focus)).as_deref(), Some(reason));
        }
    }
}
