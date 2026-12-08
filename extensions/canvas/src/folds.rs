use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::mozaic_canvas::{
    Arrangement, Camera, CameraMoved, DockedPanel, DockedReply, Docking, Fold, GroupCollapsed,
    LayoutReply, PanelCollapsed, PanelPlaced, PanelsDocked, PanelsPlaced, Placed, SectionsArranged,
    Split, SplitChanged, Tabs, TabsChanged, Tiling, Upcasters, View, ViewChanged, v0_6_0,
};

#[derive(Default, Serialize, Deserialize)]
pub struct Canvas {
    panels: Vec<Placed>,
    camera: Option<Camera>,
    tabs: Option<Tabs>,
    collapsed: Vec<String>,
    view: Option<View>,
    collapsed_panels: Vec<String>,
    sections: Option<Vec<String>>,
    #[serde(default)]
    docked: Vec<DockedPanel>,
    #[serde(default)]
    split: Option<Split>,
}

impl Canvas {
    fn place(&mut self, placed: Placed) {
        self.panels.retain(|panel| panel.panel != placed.panel);
        self.panels.push(placed);
    }
}

impl Fold for Canvas {
    fn panel_placed(&mut self, event: Event<PanelPlaced>) -> Result<(), String> {
        self.place(event.payload.placed);
        Ok(())
    }

    fn panels_placed(&mut self, event: Event<PanelsPlaced>) -> Result<(), String> {
        for placed in event.payload.panels {
            self.place(placed);
        }
        Ok(())
    }

    fn group_collapsed(&mut self, event: Event<GroupCollapsed>) -> Result<(), String> {
        let folded = event.payload;
        self.collapsed.retain(|group| *group != folded.group);
        if folded.collapsed {
            self.collapsed.push(folded.group);
        }
        Ok(())
    }

    fn panel_collapsed(&mut self, event: Event<PanelCollapsed>) -> Result<(), String> {
        let folded = event.payload;
        self.collapsed_panels.retain(|panel| *panel != folded.panel);
        if folded.collapsed {
            self.collapsed_panels.push(folded.panel);
        }
        Ok(())
    }

    fn sections_arranged(&mut self, event: Event<SectionsArranged>) -> Result<(), String> {
        self.sections = event.payload.sections;
        Ok(())
    }

    fn panels_docked(&mut self, event: Event<PanelsDocked>) -> Result<(), String> {
        self.docked = event.payload.panels;
        Ok(())
    }

    fn view_changed(&mut self, event: Event<ViewChanged>) -> Result<(), String> {
        self.view = Some(event.payload.view);
        Ok(())
    }

    fn camera_moved(&mut self, event: Event<CameraMoved>) -> Result<(), String> {
        self.camera = Some(event.payload.camera);
        Ok(())
    }

    fn tabs_changed(&mut self, event: Event<TabsChanged>) -> Result<(), String> {
        self.tabs = Some(event.payload.tabs);
        Ok(())
    }

    fn split_changed(&mut self, event: Event<SplitChanged>) -> Result<(), String> {
        self.split = Some(event.payload.split);
        Ok(())
    }

    fn docked(&self) -> DockedReply {
        Docking {
            panels: self.docked.clone(),
        }
    }

    fn layout(&self) -> LayoutReply {
        Arrangement {
            panels: self.panels.clone(),
            camera: self.camera.clone(),
            tabs: self.tabs.clone().unwrap_or(Tabs {
                open: Vec::new(),
                active: None,
                tiling: Tiling::One,
            }),
            collapsed: self.collapsed.clone(),
            view: self.view.unwrap_or(View::Canvas),
            collapsed_panels: self.collapsed_panels.clone(),
            sections: self.sections.clone(),
            split: self.split.clone(),
        }
    }
}

impl Upcasters for Canvas {
    fn camera_moved_0_6_0(old: v0_6_0::CameraMoved) -> CameraMoved {
        CameraMoved {
            camera: Camera {
                x: old.x,
                y: old.y,
                zoom: old.zoom,
            },
        }
    }

    fn panel_placed_0_6_0(old: v0_6_0::PanelPlaced) -> PanelPlaced {
        PanelPlaced {
            placed: Placed {
                panel: old.panel,
                x: old.x,
                y: old.y,
                w: old.w,
                h: old.h,
            },
        }
    }

    fn tabs_changed_0_6_0(old: v0_6_0::TabsChanged) -> TabsChanged {
        let tiling = match old.tiling {
            v0_6_0::Tiling::One => Tiling::One,
            v0_6_0::Tiling::SideBySide => Tiling::SideBySide,
            v0_6_0::Tiling::Grid => Tiling::Grid,
            v0_6_0::Tiling::MainStack => Tiling::MainStack,
        };
        TabsChanged {
            tabs: Tabs {
                open: old.open,
                active: old.active,
                tiling,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    use mozaic_fold::testing::Folded;

    fn folded() -> Folded<Canvas> {
        mozaic_fold::folded!(Canvas, crate::mozaic_canvas).on("workspace:a")
    }

    trait Layout {
        fn layout(&self) -> Value;
    }

    impl Layout for Folded<Canvas> {
        fn layout(&self) -> Value {
            self.ask("layout", json!({}))
        }
    }

    #[test]
    fn a_panel_keeps_only_where_it_was_placed_last() {
        let mut folded = folded();
        assert_eq!(
            folded.layout(),
            json!({"panels": [], "camera": null, "tabs": {"open": [], "active": null, "tiling": "one"}, "collapsed": [], "view": "canvas", "collapsedPanels": [], "sections": null, "split": null})
        );
        folded.fold(
            "panel-placed",
            json!({"placed": {"panel": "terminal:1", "x": 0, "y": 0, "w": 640, "h": 420}}),
        );
        folded.fold(
            "panel-placed",
            json!({"placed": {"panel": "terminal:2", "x": 680, "y": 0, "w": 640, "h": 420}}),
        );
        folded.fold(
            "panel-placed",
            json!({"placed": {"panel": "terminal:1", "x": -40, "y": 500, "w": 800, "h": 300}}),
        );
        assert_eq!(
            folded.layout()["panels"],
            json!([
                {"panel": "terminal:2", "x": 680, "y": 0, "w": 640, "h": 420},
                {"panel": "terminal:1", "x": -40, "y": 500, "w": 800, "h": 300},
            ])
        );
    }

    #[test]
    fn a_group_moves_its_panels_in_one_go_and_stays_folded_until_opened() {
        let mut folded = folded();
        folded.fold(
            "panel-placed",
            json!({"placed": {"panel": "terminal:1", "x": 0, "y": 0, "w": 640, "h": 420}}),
        );
        folded.fold(
            "panels-placed",
            json!({"panels": [
                {"panel": "terminal:1", "x": 100, "y": 50, "w": 640, "h": 420},
                {"panel": "file:2", "x": 780, "y": 50, "w": 720, "h": 460},
            ]}),
        );
        assert_eq!(
            folded.layout()["panels"],
            json!([
                {"panel": "terminal:1", "x": 100, "y": 50, "w": 640, "h": 420},
                {"panel": "file:2", "x": 780, "y": 50, "w": 720, "h": 460},
            ])
        );
        for (group, collapsed) in [
            ("group:a", true),
            ("group:b", true),
            ("group:a", true),
            ("group:b", false),
        ] {
            folded.fold(
                "group-collapsed",
                json!({"group": group, "collapsed": collapsed}),
            );
        }
        assert_eq!(folded.layout()["collapsed"], json!(["group:a"]));
    }

    #[test]
    fn a_panel_folds_to_its_title_until_it_is_expanded() {
        let mut folded = folded();
        for (panel, collapsed) in [
            ("terminal:a", true),
            ("file:b", true),
            ("terminal:a", false),
        ] {
            folded.fold(
                "panel-collapsed",
                json!({"panel": panel, "collapsed": collapsed}),
            );
        }
        assert_eq!(folded.layout()["collapsedPanels"], json!(["file:b"]));
        assert_eq!(folded.layout()["collapsed"], json!([]));
    }

    #[test]
    fn a_sidebar_keeps_its_own_sections_until_they_are_cleared() {
        let mut folded = folded();
        folded.fold(
            "sections-arranged",
            json!({"sections": ["question", "ask"]}),
        );
        assert_eq!(folded.layout()["sections"], json!(["question", "ask"]));
        folded.fold("sections-arranged", json!({"sections": []}));
        assert_eq!(folded.layout()["sections"], json!([]));
        folded.fold("sections-arranged", json!({"sections": null}));
        assert_eq!(folded.layout()["sections"], json!(null));
    }

    #[test]
    fn the_docked_panels_are_the_ones_docked_last() {
        let mut folded = folded();
        assert_eq!(folded.ask("docked", json!({})), json!({"panels": []}));
        let docked = json!([{"panel": "panel:a", "kind": "mozaic:terminal"}]);
        folded.fold("panels-docked", json!({"panels": docked}));
        assert_eq!(folded.ask("docked", json!({})), json!({"panels": docked}));
        folded.fold("panels-docked", json!({"panels": []}));
        assert_eq!(folded.ask("docked", json!({})), json!({"panels": []}));
    }

    #[test]
    fn a_workspace_opens_as_it_was_last_shown() {
        let mut folded = folded();
        folded.fold("view-changed", json!({"view": "lst"}));
        assert_eq!(folded.layout()["view"], json!("lst"));
        folded.fold("view-changed", json!({"view": "canvas"}));
        assert_eq!(folded.layout()["view"], json!("canvas"));
    }

    #[test]
    fn the_tabs_are_as_they_were_last_left() {
        let mut folded = folded();
        folded.fold(
            "tabs-changed",
            json!({"tabs": {"open": ["terminal:1"], "active": "terminal:1", "tiling": "one"}}),
        );
        folded.fold(
            "tabs-changed",
            json!({"tabs": {"open": ["terminal:1", "terminal:2"], "active": null, "tiling": "sideBySide"}}),
        );
        assert_eq!(
            folded.layout()["tabs"],
            json!({"open": ["terminal:1", "terminal:2"], "active": null, "tiling": "sideBySide"})
        );
    }

    #[test]
    fn the_split_is_the_one_set_last_and_leaves_the_tabs_alone() {
        let mut folded = folded();
        let tabs = json!({"open": ["terminal:1", "file:2"], "active": "file:2", "tiling": "grid"});
        folded.fold("tabs-changed", json!({ "tabs": tabs }));
        assert_eq!(folded.layout()["split"], json!(null));
        assert_eq!(folded.layout()["tabs"], tabs);
        let halves = json!({"panes": [
            {"panel": "terminal:1", "column": 0, "row": 0, "columns": 12, "rows": 24},
            {"panel": "file:2", "column": 12, "row": 0, "columns": 12, "rows": 24},
        ], "focus": 1, "shown": true});
        let whole = json!({"panes": [
            {"panel": null, "column": 0, "row": 0, "columns": 24, "rows": 24},
        ], "focus": 0, "shown": false});
        folded.fold("split-changed", json!({ "split": halves }));
        folded.fold("split-changed", json!({ "split": whole }));
        assert_eq!(folded.layout()["split"], whole);
        assert_eq!(folded.layout()["tabs"], tabs);
    }

    #[test]
    fn the_camera_is_where_it_last_settled() {
        let mut folded = folded();
        folded.fold(
            "camera-moved",
            json!({"camera": {"x": 10, "y": -20, "zoom": 100}}),
        );
        folded.fold(
            "camera-moved",
            json!({"camera": {"x": 300, "y": 40, "zoom": 75}}),
        );
        assert_eq!(
            folded.layout()["camera"],
            json!({"x": 300, "y": 40, "zoom": 75})
        );
    }
}
