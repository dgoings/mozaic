use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event};

use crate::docking::{Rails, closed, dock_key, docked_with, docked_without, opened, railed};
use crate::mozaic_canvas::{
    ArrangeSections, ArrangeSectionsReply, Camera, CameraMoved, CollapseGroup, CollapseGroupReply,
    CollapsePanel, CollapsePanelReply, DockPanel, DockPanelReply, DockPanels, DockPanelsReply,
    Docked, GroupCollapsed, Layout, MoveCamera, MoveCameraReply, PanelCollapsed, PanelPlaced,
    PanelsDocked, PanelsPlaced, PlacePanel, PlacePanelReply, PlacePanels, PlacePanelsReply, Placed,
    RailEditor, RailEditorReply, Reactor, SectionsArranged, SetSplit, SetSplitReply, SetTabs,
    SetTabsReply, Settings, ShowAs, ShowAsReply, SplitChanged, Tabs, TabsChanged, UndockPanel,
    UndockPanelReply, ViewChanged,
};

const SMALLEST: (u32, u32) = (160, 100);
const ZOOMS: std::ops::RangeInclusive<u32> = 10..=400;
const RENAMED: [(&str, &str); 1] = [("explain", "mozaic:agent/explain")];

#[derive(Default)]
pub struct Canvas;

fn renamed(keys: &[String]) -> Option<Vec<String>> {
    let now: Vec<String> = keys
        .iter()
        .map(|key| {
            RENAMED
                .iter()
                .find(|(old, _)| old == key)
                .map_or_else(|| key.clone(), |(_, new)| (*new).to_owned())
        })
        .collect();
    (now != keys).then_some(now)
}

fn too_small(w: u32, h: u32) -> Option<String> {
    (w < SMALLEST.0 || h < SMALLEST.1).then(|| {
        format!(
            "a panel is at least {} × {}, not {w} × {h}",
            SMALLEST.0, SMALLEST.1
        )
    })
}

impl Reactor for Canvas {
    fn rail_editor(&mut self, event: Event<RailEditor>) -> Result<Answer<RailEditorReply>, String> {
        Ok(Answer::Now(RailEditorReply::Ok {
            value: crate::rails::editor(&event.payload.rails),
        }))
    }

    fn place_panel(&mut self, event: Event<PlacePanel>) -> Result<Answer<PlacePanelReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if let Some(value) = too_small(payload.w, payload.h) {
            return Ok(Answer::Now(PlacePanelReply::Err { value }));
        }
        let placed = PanelPlaced {
            placed: Placed {
                panel: payload.panel,
                x: payload.x,
                y: payload.y,
                w: payload.w,
                h: payload.h,
            },
        };
        mozaic_reactor::emit(&stream, &placed, Some(&id))?;
        Ok(Answer::Now(PlacePanelReply::Ok { value: () }))
    }

    fn move_camera(&mut self, event: Event<MoveCamera>) -> Result<Answer<MoveCameraReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if !ZOOMS.contains(&payload.zoom) {
            let value = format!(
                "zoom is {}–{}%, not {}%",
                ZOOMS.start(),
                ZOOMS.end(),
                payload.zoom
            );
            return Ok(Answer::Now(MoveCameraReply::Err { value }));
        }
        let moved = CameraMoved {
            camera: Camera {
                x: payload.x,
                y: payload.y,
                zoom: payload.zoom,
            },
        };
        mozaic_reactor::emit(&stream, &moved, Some(&id))?;
        Ok(Answer::Now(MoveCameraReply::Ok { value: () }))
    }

    fn set_tabs(&mut self, event: Event<SetTabs>) -> Result<Answer<SetTabsReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let mut open: Vec<String> = Vec::new();
        for panel in payload.open {
            if !open.contains(&panel) {
                open.push(panel);
            }
        }
        if let Some(active) = payload
            .active
            .as_ref()
            .filter(|active| !open.contains(active))
        {
            let value = format!("`{active}` isn't an open tab");
            return Ok(Answer::Now(SetTabsReply::Err { value }));
        }
        let changed = TabsChanged {
            tabs: Tabs {
                open,
                active: payload.active,
                tiling: payload.tiling,
            },
        };
        mozaic_reactor::emit(&stream, &changed, Some(&id))?;
        Ok(Answer::Now(SetTabsReply::Ok { value: () }))
    }

    fn set_split(&mut self, event: Event<SetSplit>) -> Result<Answer<SetSplitReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if let Some(value) = crate::split::refusal(&payload.split) {
            return Ok(Answer::Now(SetSplitReply::Err { value }));
        }
        let changed = SplitChanged {
            split: payload.split,
        };
        mozaic_reactor::emit(&stream, &changed, Some(&id))?;
        Ok(Answer::Now(SetSplitReply::Ok { value: () }))
    }

    fn place_panels(
        &mut self,
        event: Event<PlacePanels>,
    ) -> Result<Answer<PlacePanelsReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if let Some(value) = payload
            .panels
            .iter()
            .find_map(|placed| too_small(placed.w, placed.h))
        {
            return Ok(Answer::Now(PlacePanelsReply::Err { value }));
        }
        let placed = PanelsPlaced {
            panels: payload.panels,
        };
        mozaic_reactor::emit(&stream, &placed, Some(&id))?;
        Ok(Answer::Now(PlacePanelsReply::Ok { value: () }))
    }

    fn collapse_group(
        &mut self,
        event: Event<CollapseGroup>,
    ) -> Result<Answer<CollapseGroupReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if payload.group.trim().is_empty() {
            let value = "collapsing needs a group".to_owned();
            return Ok(Answer::Now(CollapseGroupReply::Err { value }));
        }
        let collapsed = GroupCollapsed {
            group: payload.group,
            collapsed: payload.collapsed,
        };
        mozaic_reactor::emit(&stream, &collapsed, Some(&id))?;
        Ok(Answer::Now(CollapseGroupReply::Ok { value: () }))
    }

    fn collapse_panel(
        &mut self,
        event: Event<CollapsePanel>,
    ) -> Result<Answer<CollapsePanelReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if payload.panel.trim().is_empty() {
            let value = "collapsing needs a panel".to_owned();
            return Ok(Answer::Now(CollapsePanelReply::Err { value }));
        }
        let collapsed = PanelCollapsed {
            panel: payload.panel,
            collapsed: payload.collapsed,
        };
        mozaic_reactor::emit(&stream, &collapsed, Some(&id))?;
        Ok(Answer::Now(CollapsePanelReply::Ok { value: () }))
    }

    fn arrange_sections(
        &mut self,
        event: Event<ArrangeSections>,
    ) -> Result<Answer<ArrangeSectionsReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if let Some(sections) = &payload.sections {
            let mut seen = std::collections::BTreeSet::new();
            if let Some(odd) = sections
                .iter()
                .find(|section| section.trim().is_empty() || !seen.insert(section.as_str()))
            {
                let value = format!("a sidebar can't hold `{odd}` there");
                return Ok(Answer::Now(ArrangeSectionsReply::Err { value }));
            }
        }
        let arranged = SectionsArranged {
            sections: payload.sections,
        };
        mozaic_reactor::emit(&stream, &arranged, Some(&id))?;
        Ok(Answer::Now(ArrangeSectionsReply::Ok { value: () }))
    }

    fn dock_panels(&mut self, event: Event<DockPanels>) -> Result<Answer<DockPanelsReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let mut seen = std::collections::BTreeSet::new();
        if let Some(odd) = payload
            .panels
            .iter()
            .find(|docked| docked.panel.trim().is_empty() || !seen.insert(docked.panel.as_str()))
        {
            let value = format!("a sidebar can't hold `{}` there", odd.panel);
            return Ok(Answer::Now(DockPanelsReply::Err { value }));
        }
        let docked = PanelsDocked {
            panels: payload.panels,
        };
        mozaic_reactor::emit(&stream, &docked, Some(&id))?;
        Ok(Answer::Now(DockPanelsReply::Ok { value: () }))
    }

    fn dock_panel(&mut self, event: Event<DockPanel>) -> Result<Answer<DockPanelReply>, String> {
        let Event {
            id,
            stream,
            payload: DockPanel { panel, kind, side },
            ..
        } = event;
        if panel.trim().is_empty() || kind.trim().is_empty() {
            let value = "name the panel and its kind, from the panel list".to_owned();
            return Ok(Answer::Now(DockPanelReply::Err { value }));
        }
        let docked = mozaic_reactor::query(&stream, &Docked {})?.panels;
        let panels = docked_with(docked, &panel, &kind);
        mozaic_reactor::emit(&stream, &PanelsDocked { panels }, Some(&id))?;
        let key = dock_key(&panel);
        let sections = mozaic_reactor::query(&stream, &Layout {})?.sections;
        let arranged = SectionsArranged {
            sections: Some(opened(sections, &key)),
        };
        mozaic_reactor::emit(&stream, &arranged, Some(&id))?;
        let settings = mozaic_reactor::settings_or(Settings::defaults);
        let before = Rails {
            left: settings.left_rail,
            top: settings.top_rail,
            right: settings.right_rail,
        };
        let after = railed(before.clone(), &key, &side);
        for (setting, was, now) in [
            ("left-rail", &before.left, &after.left),
            ("top-rail", &before.top, &after.top),
            ("right-rail", &before.right, &after.right),
        ] {
            if was != now {
                mozaic_reactor::save_setting(&[setting], now)?;
            }
        }
        Ok(Answer::Now(DockPanelReply::Ok { value: () }))
    }

    fn undock_panel(
        &mut self,
        event: Event<UndockPanel>,
    ) -> Result<Answer<UndockPanelReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let docked = mozaic_reactor::query(&stream, &Docked {})?.panels;
        if !docked.iter().any(|each| each.panel == payload.panel) {
            let value = format!("`{}` isn't docked", payload.panel);
            return Ok(Answer::Now(UndockPanelReply::Err { value }));
        }
        let panels = docked_without(docked, &payload.panel);
        mozaic_reactor::emit(&stream, &PanelsDocked { panels }, Some(&id))?;
        let sections = mozaic_reactor::query(&stream, &Layout {})?.sections;
        let arranged = SectionsArranged {
            sections: Some(closed(sections, &dock_key(&payload.panel))),
        };
        mozaic_reactor::emit(&stream, &arranged, Some(&id))?;
        Ok(Answer::Now(UndockPanelReply::Ok { value: () }))
    }

    fn show_as(&mut self, event: Event<ShowAs>) -> Result<Answer<ShowAsReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let changed = ViewChanged { view: payload.view };
        mozaic_reactor::emit(&stream, &changed, Some(&id))?;
        Ok(Answer::Now(ShowAsReply::Ok { value: () }))
    }
}

impl Restarted for Canvas {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        let settings = mozaic_reactor::settings_or(Settings::defaults);
        let rails = [
            ("hidden-apps", &settings.hidden_apps),
            ("left-rail", &settings.left_rail),
            ("top-rail", &settings.top_rail),
            ("right-rail", &settings.right_rail),
        ];
        for (key, keys) in rails {
            if let Some(now) = renamed(keys)
                && let Err(reason) = mozaic_reactor::save_setting(&[key], &now)
            {
                eprintln!("renaming old names in {key}: {reason}");
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::renamed;
    use crate::mozaic_canvas::{CanvasSnap, Settings};

    #[test]
    fn canvas_snap_starts_off() {
        assert_eq!(Settings::defaults().canvas_snap, CanvasSnap::Off);
    }

    #[test]
    fn an_old_rail_name_is_saved_as_todays() {
        let keys = |names: &[&str]| {
            names
                .iter()
                .map(|name| (*name).to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            renamed(&keys(&["palette", "explain", "mozaic:attention/inbox"])),
            Some(keys(&[
                "palette",
                "mozaic:agent/explain",
                "mozaic:attention/inbox"
            ]))
        );
        assert_eq!(renamed(&keys(&["palette", "mozaic:agent/explain"])), None);
    }
}
