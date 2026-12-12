use mozaic_ui::{
    Action, Asked, Block, Does, Entry, Grouping, Here, Item, ListEntry, Listing, Row, Sent,
};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::menu::save_as_template;
use crate::mozaic_workspace::{
    AddPanel, AppReply, CreateWorkspace, Fold, FolderAdded, FolderRemoved, FolderlessReply, Group,
    GroupJoined, GroupLeft, GroupMade, GroupRecolored, GroupRenamed, GroupUnlinked, Link,
    LinksReply, MakeGroup, OpenedReply, PACKAGE, Panel, PanelAdded, PanelLinked, PanelName,
    PanelNamesReply, PanelRemoved, PanelRenamed, SuggestionDismissed, SuggestionReply, Upcasters,
    Workspace, WorkspaceClosed, WorkspaceCreated, WorkspaceOpened, WorkspaceRenamed,
    WorkspacesArranged, WorkspacesReply, v0_1_0, v0_2_0, v0_4_0, v0_6_0, v0_7_0,
};

const TERMINAL: &str = mozaic_terminal::PACKAGE;

#[derive(Default, Serialize, Deserialize)]
pub struct Pool {
    workspaces: Vec<Workspace>,
    opened: Option<String>,
    links: Vec<Link>,
    #[serde(default)]
    dismissed: Vec<SuggestionDismissed>,
    #[serde(default)]
    names: Vec<PanelName>,
    #[serde(default)]
    founded: Vec<String>,
}

impl Pool {
    fn workspace(&mut self, id: &str) -> Result<&mut Workspace, String> {
        self.workspaces
            .iter_mut()
            .find(|workspace| workspace.workspace == id)
            .ok_or_else(|| format!("there's no workspace `{id}`"))
    }

    fn group(&mut self, workspace: &str, id: &str) -> Result<&mut Group, String> {
        self.workspace(workspace)?
            .groups
            .iter_mut()
            .find(|group| group.group == id)
            .ok_or_else(|| format!("there's no group `{id}`"))
    }
}

fn take_out(groups: &mut Vec<Group>, panels: &[String], keeping: Option<&str>) {
    groups.retain_mut(|group| {
        if keeping == Some(group.group.as_str()) {
            return true;
        }
        let before = group.panels.len();
        group.panels.retain(|panel| !panels.contains(panel));
        group.panels.len() == before || group.panels.len() >= 2
    });
}

fn once(panels: Vec<String>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for panel in panels {
        if !kept.contains(&panel) {
            kept.push(panel);
        }
    }
    kept
}

fn moved(order: &[&str], at: usize, to: usize) -> Entry {
    let mut moved: Vec<&str> = order.to_vec();
    moved.swap(at, to);
    Entry {
        label: if to < at { "Move up" } else { "Move down" }.to_owned(),
        description: None,
        current: false,
        does: Does::Request(Sent {
            request: "arrange-workspaces".to_owned(),
            payload: json!({ "order": moved }).to_string(),
        }),
        fold: None,
    }
}

impl Pool {
    fn app_row(&self, workspace: &Workspace, order: &[&str], at: usize) -> ListEntry {
        let id = &workspace.workspace;
        let mut menu = Vec::new();
        if at > 0 {
            menu.push(moved(order, at, at - 1));
        }
        if at + 1 < order.len() {
            menu.push(moved(order, at, at + 1));
        }
        menu.push(save_as_template(id, "Save as template…".to_owned()));
        if order.len() > 1 {
            menu.push(Entry {
                label: "Close workspace…".to_owned(),
                description: None,
                current: false,
                does: Does::CloseWorkspace { value: id.clone() },
                fold: None,
            });
        }
        ListEntry {
            row: Row {
                tone: None,
                label: workspace.name.clone(),
                detail: None,
                panel: None,
                at: None,
            },
            actions: Vec::new(),
            key: Some(id.clone()),
            glyph: Some(workspace.glyph.clone()),
            color: (!workspace.color.is_empty()).then(|| workspace.color.clone()),
            current: self.opened.as_ref() == Some(id),
            open: Some(Action {
                label: format!("Open {}", workspace.name),
                request: format!("{PACKAGE}/open-workspace"),
                payload: json!({ "workspace": id }).to_string(),
                strm: None,
                confirm: None,
            }),
            rename: Some(Asked {
                request: format!("{PACKAGE}/rename-workspace"),
                payload: json!({ "workspace": id }).to_string(),
                field: "name".to_owned(),
                placeholder: "Name".to_owned(),
            }),
            menu,
            workspace: Some(id.clone()),
            icon: None,
            controls: Vec::new(),
            badges: Vec::new(),
            edge: None,
            tags: Vec::new(),
            group: None,
            mark: None,
        }
    }
}

impl Fold for Pool {
    fn workspace_created(&mut self, event: Event<WorkspaceCreated>) -> Result<(), String> {
        let created = event.payload;
        self.workspaces.push(Workspace {
            workspace: created.workspace,
            name: created.name,
            glyph: created.glyph,
            color: created.color,
            panels: Vec::new(),
            groups: Vec::new(),
            folders: Vec::new(),
        });
        Ok(())
    }

    fn workspace_renamed(&mut self, event: Event<WorkspaceRenamed>) -> Result<(), String> {
        let renamed = event.payload;
        self.workspace(&renamed.workspace)?.name = renamed.name;
        Ok(())
    }

    fn workspaces_arranged(&mut self, event: Event<WorkspacesArranged>) -> Result<(), String> {
        let order = event.payload.order;
        self.workspaces.sort_by_key(|workspace| {
            order
                .iter()
                .position(|id| *id == workspace.workspace)
                .unwrap_or(order.len())
        });
        Ok(())
    }

    fn workspace_closed(&mut self, event: Event<WorkspaceClosed>) -> Result<(), String> {
        let closed = event.payload.workspace;
        let at = self
            .workspaces
            .iter()
            .position(|workspace| workspace.workspace == closed)
            .ok_or_else(|| format!("no workspace `{closed}`"))?;
        self.workspaces.remove(at);
        if self.opened.as_deref() == Some(closed.as_str()) {
            let next = self.workspaces.get(at).or_else(|| self.workspaces.last());
            self.opened = next.map(|workspace| workspace.workspace.clone());
        }
        Ok(())
    }

    fn workspace_opened(&mut self, event: Event<WorkspaceOpened>) -> Result<(), String> {
        let opened = event.payload.workspace;
        self.workspace(&opened)?;
        self.opened = Some(opened);
        Ok(())
    }

    fn panel_added(&mut self, event: Event<PanelAdded>) -> Result<(), String> {
        let PanelAdded { workspace, panel } = event.payload;
        let workspace = self.workspace(&workspace)?;
        if !workspace
            .panels
            .iter()
            .any(|each| each.panel == panel.panel)
        {
            workspace.panels.push(panel);
        }
        Ok(())
    }

    fn panel_removed(&mut self, event: Event<PanelRemoved>) -> Result<(), String> {
        let removed = event.payload;
        let workspace = self.workspace(&removed.workspace)?;
        workspace
            .panels
            .retain(|panel| panel.panel != removed.panel);
        take_out(&mut workspace.groups, &[removed.panel], None);
        Ok(())
    }

    fn group_made(&mut self, event: Event<GroupMade>) -> Result<(), String> {
        let GroupMade { workspace, group } = event.payload;
        let panels = once(group.panels);
        let workspace = self.workspace(&workspace)?;
        take_out(&mut workspace.groups, &panels, None);
        workspace.groups.push(Group { panels, ..group });
        Ok(())
    }

    fn group_joined(&mut self, event: Event<GroupJoined>) -> Result<(), String> {
        let joined = event.payload;
        let group = self.group(&joined.workspace, &joined.group)?;
        let adding: Vec<String> = once(joined.panels)
            .into_iter()
            .filter(|panel| !group.panels.contains(panel))
            .collect();
        group.panels.extend(adding.iter().cloned());
        let workspace = self.workspace(&joined.workspace)?;
        take_out(&mut workspace.groups, &adding, Some(&joined.group));
        Ok(())
    }

    fn group_left(&mut self, event: Event<GroupLeft>) -> Result<(), String> {
        let left = event.payload;
        take_out(
            &mut self.workspace(&left.workspace)?.groups,
            &[left.panel],
            None,
        );
        Ok(())
    }

    fn group_renamed(&mut self, event: Event<GroupRenamed>) -> Result<(), String> {
        let renamed = event.payload;
        self.group(&renamed.workspace, &renamed.group)?.name = renamed.name;
        Ok(())
    }

    fn group_recolored(&mut self, event: Event<GroupRecolored>) -> Result<(), String> {
        let recolored = event.payload;
        self.group(&recolored.workspace, &recolored.group)?.color = recolored.color;
        Ok(())
    }

    fn group_unlinked(&mut self, event: Event<GroupUnlinked>) -> Result<(), String> {
        let unlinked = event.payload;
        self.group(&unlinked.workspace, &unlinked.group)?;
        self.workspace(&unlinked.workspace)?
            .groups
            .retain(|group| group.group != unlinked.group);
        Ok(())
    }

    fn workspaces(&self) -> WorkspacesReply {
        self.workspaces.clone()
    }

    fn panel_linked(&mut self, event: Event<PanelLinked>) -> Result<(), String> {
        let linked = event.payload.link;
        self.links.retain(|link| link.panel != linked.panel);
        self.links.push(linked);
        Ok(())
    }

    fn opened(&self) -> OpenedReply {
        self.opened.clone()
    }

    fn suggestion_dismissed(&mut self, event: Event<SuggestionDismissed>) -> Result<(), String> {
        if !self.dismissed.contains(&event.payload) {
            self.dismissed.push(event.payload);
        }
        Ok(())
    }

    fn app(&self, here: Here) -> AppReply {
        let new = Block::Menu(Item {
            text: "+".to_owned(),
            detail: Some("New workspace".to_owned()),
            tone: None,
            menu: vec![Entry {
                label: "New workspace…".to_owned(),
                description: None,
                current: false,
                does: Does::Ask(Asked {
                    request: "new-workspace".to_owned(),
                    payload: json!({ "here": here }).to_string(),
                    field: "name".to_owned(),
                    placeholder: "Name".to_owned(),
                }),
                fold: None,
            }],
            more: Some("template-menu".to_owned()),
            placing: None,
        });
        let order: Vec<&str> = self
            .workspaces
            .iter()
            .map(|workspace| workspace.workspace.as_str())
            .collect();
        let entries = self
            .workspaces
            .iter()
            .enumerate()
            .map(|(at, workspace)| self.app_row(workspace, &order, at))
            .collect();
        vec![
            new,
            Block::Listing(Listing {
                entries,
                grouping: Grouping::AsGiven,
                fold_in_front: false,
                empty: None,
                reorder: Some(format!("{PACKAGE}/arrange-workspaces")),
                stacked: None,
            }),
        ]
    }

    fn suggestion(&self, here: Here) -> SuggestionReply {
        let Some(workspace) = self
            .workspaces
            .iter()
            .find(|workspace| Some(&workspace.workspace) == here.workspace.as_ref())
        else {
            return Vec::new();
        };
        let dismissed: Vec<String> = self
            .dismissed
            .iter()
            .filter(|dismissed| dismissed.workspace == workspace.workspace)
            .map(|dismissed| dismissed.key.clone())
            .collect();
        crate::suggest::suggestion(workspace, &self.links, &here, &dismissed).map_or_else(
            Vec::new,
            |suggestion| {
                let blocks: Vec<Block> =
                    crate::suggest::blocks(&workspace.workspace, &suggestion, &here);
                blocks
            },
        )
    }

    fn links(&self) -> LinksReply {
        self.links.clone()
    }

    fn panel_renamed(&mut self, event: Event<PanelRenamed>) -> Result<(), String> {
        let PanelRenamed { panel, name } = event.payload;
        self.names.retain(|named| named.panel != panel);
        if let Some(name) = name {
            self.names.push(PanelName { panel, name });
        }
        Ok(())
    }

    fn panel_names(&self) -> PanelNamesReply {
        self.names.clone()
    }

    fn folder_added(&mut self, event: Event<FolderAdded>) -> Result<(), String> {
        let FolderAdded {
            workspace, folder, ..
        } = event.payload;
        let held = self.workspace(&workspace)?;
        if !held.folders.contains(&folder) {
            held.folders.push(folder);
        }
        if !self.founded.contains(&workspace) {
            self.founded.push(workspace);
        }
        Ok(())
    }

    fn folder_removed(&mut self, event: Event<FolderRemoved>) -> Result<(), String> {
        let FolderRemoved { workspace, folder } = event.payload;
        self.workspace(&workspace)?
            .folders
            .retain(|held| *held != folder);
        Ok(())
    }

    fn folderless(&self) -> FolderlessReply {
        self.workspaces
            .iter()
            .filter(|workspace| !self.founded.contains(&workspace.workspace))
            .map(|workspace| workspace.workspace.clone())
            .collect()
    }
}

fn kind_0_1_0(old: v0_1_0::PanelKind) -> String {
    match old {
        v0_1_0::PanelKind::Terminal => TERMINAL.to_owned(),
    }
}

impl Upcasters for Pool {
    fn panel_added_0_1_0(old: v0_1_0::PanelAdded) -> v0_2_0::PanelAdded {
        v0_2_0::PanelAdded {
            workspace: old.workspace,
            panel: old.panel,
            kind: kind_0_1_0(old.kind),
        }
    }

    fn add_panel_0_1_0(old: v0_1_0::AddPanel) -> AddPanel {
        AddPanel {
            workspace: old.workspace,
            panel: old.panel,
            kind: kind_0_1_0(old.kind),
        }
    }

    fn create_workspace_0_4_0(old: v0_4_0::CreateWorkspace) -> CreateWorkspace {
        CreateWorkspace {
            name: old.name,
            glyph: None,
            color: None,
        }
    }

    fn make_group_0_6_0(old: v0_6_0::MakeGroup) -> MakeGroup {
        MakeGroup {
            workspace: old.workspace,
            panels: old.panels,
            name: None,
        }
    }

    fn group_made_0_7_0(old: v0_7_0::GroupMade) -> GroupMade {
        GroupMade {
            workspace: old.workspace,
            group: Group {
                group: old.group,
                name: old.name,
                color: old.color,
                panels: old.panels,
            },
        }
    }

    fn panel_added_0_7_0(old: v0_7_0::PanelAdded) -> PanelAdded {
        PanelAdded {
            workspace: old.workspace,
            panel: Panel {
                panel: old.panel,
                kind: old.kind,
            },
        }
    }

    fn panel_linked_0_7_0(old: v0_7_0::PanelLinked) -> PanelLinked {
        PanelLinked {
            link: Link {
                panel: old.panel,
                terminal: old.terminal,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use mozaic_fold::testing::Folded;
    use serde_json::{Value, json};

    use super::*;

    fn folded() -> Folded<Pool> {
        mozaic_fold::folded!(Pool, crate::mozaic_workspace)
    }

    trait Pooling {
        fn create(&mut self, workspace: &str, name: &str);
        fn with_panels(&mut self, panels: &[&str]);
        fn make(&mut self, group: &str, panels: &[&str]);
        fn groups(&self) -> Value;
    }

    impl Pooling for Folded<Pool> {
        fn create(&mut self, workspace: &str, name: &str) {
            self.fold(
                "workspace-created",
                json!({"workspace": workspace, "name": name, "glyph": "◆", "color": "peach"}),
            );
        }

        fn with_panels(&mut self, panels: &[&str]) {
            self.create("workspace:a", "Finance UI");
            for panel in panels {
                self.fold(
                    "panel-added",
                    json!({"workspace": "workspace:a", "panel": {"panel": panel, "kind": "mozaic:terminal"}}),
                );
            }
        }

        fn make(&mut self, group: &str, panels: &[&str]) {
            self.fold(
                "group-made",
                json!({"workspace": "workspace:a", "group": {"group": group, "name": group, "color": "teal", "panels": panels}}),
            );
        }

        fn groups(&self) -> Value {
            let workspaces = self.ask("workspaces", json!({}));
            let groups = workspaces[0]["groups"].as_array().unwrap();
            groups
                .iter()
                .map(|group| {
                    (
                        group["group"].as_str().unwrap().to_owned(),
                        group["panels"].clone(),
                    )
                })
                .collect::<serde_json::Map<String, Value>>()
                .into()
        }
    }

    #[test]
    fn a_workspace_holds_each_panel_once_until_it_is_removed() {
        let mut folded = folded();
        folded.create("workspace:a", "Finance UI");
        for _ in 0..2 {
            folded
                .fold(
                    "panel-added",
                    json!({"workspace": "workspace:a", "panel": {"panel": "terminal:1", "kind": "mozaic:terminal"}}),
                );
        }
        folded.fold(
            "workspace-renamed",
            json!({"workspace": "workspace:a", "name": "Finance"}),
        );
        assert_eq!(
            folded.ask("workspaces", json!({})),
            json!([{"workspace": "workspace:a", "name": "Finance", "glyph": "◆", "color": "peach",
                    "panels": [{"panel": "terminal:1", "kind": "mozaic:terminal"}], "groups": [], "folders": []}])
        );
        folded.fold(
            "panel-removed",
            json!({"workspace": "workspace:a", "panel": "terminal:1"}),
        );
        assert_eq!(folded.ask("workspaces", json!({}))[0]["panels"], json!([]));
    }

    #[test]
    fn a_workspace_shows_each_folder_once_in_the_order_they_joined() {
        let mut folded = folded();
        folded.create("workspace:a", "Finance UI");
        folded.create("workspace:b", "Notes");
        let added = |folder: &str, why: &str| json!({"workspace": "workspace:a", "folder": folder, "why": why});
        folded.fold(
            "folder-added",
            added("/Users/me/finance-ui", "firstTerminal"),
        );
        folded.fold("folder-added", added("/Users/me/Notes", "you"));
        folded.fold("folder-added", added("/Users/me/finance-ui", "offer"));
        let workspaces = folded.ask("workspaces", json!({}));
        assert_eq!(
            workspaces[0]["folders"],
            json!(["/Users/me/finance-ui", "/Users/me/Notes"])
        );
        assert_eq!(workspaces[1]["folders"], json!([]));
        folded.fold(
            "folder-removed",
            json!({"workspace": "workspace:a", "folder": "/Users/me/finance-ui"}),
        );
        assert_eq!(
            folded.ask("workspaces", json!({}))[0]["folders"],
            json!(["/Users/me/Notes"])
        );
        assert!(
            folded
                .try_fold(
                    "folder-added",
                    json!({"workspace": "workspace:z", "folder": "/tmp", "why": "you"}),
                )
                .is_err()
        );
    }

    #[test]
    fn a_workspace_waits_for_its_first_folder_only_until_it_has_had_one() {
        let mut folded = folded();
        folded.create("workspace:a", "Finance UI");
        folded.create("workspace:b", "Notes");
        assert_eq!(
            folded.ask("folderless", json!({})),
            json!(["workspace:a", "workspace:b"])
        );
        folded.fold(
            "folder-added",
            json!({"workspace": "workspace:a", "folder": "/Users/me/finance-ui", "why": "firstTerminal"}),
        );
        folded.fold(
            "folder-removed",
            json!({"workspace": "workspace:a", "folder": "/Users/me/finance-ui"}),
        );
        assert_eq!(folded.ask("folderless", json!({})), json!(["workspace:b"]));
        assert_eq!(folded.ask("workspaces", json!({}))[0]["folders"], json!([]));
    }

    #[test]
    fn a_panel_keeps_the_name_you_gave_it_until_you_clear_it() {
        let mut folded = folded();
        folded.fold(
            "panel-renamed",
            json!({"panel": "terminal:1", "name": "server"}),
        );
        folded.fold(
            "panel-renamed",
            json!({"panel": "terminal:2", "name": "tests"}),
        );
        folded.fold(
            "panel-renamed",
            json!({"panel": "terminal:1", "name": "api"}),
        );
        assert_eq!(
            folded.ask("panel-names", json!({})),
            json!([{"panel": "terminal:2", "name": "tests"}, {"panel": "terminal:1", "name": "api"}])
        );
        folded.fold(
            "panel-renamed",
            json!({"panel": "terminal:2", "name": null}),
        );
        assert_eq!(
            folded.ask("panel-names", json!({})),
            json!([{"panel": "terminal:1", "name": "api"}])
        );
    }

    #[test]
    fn a_panel_added_before_kinds_were_open_is_a_terminal() {
        let mut folded = folded();
        folded.create("workspace:a", "Finance UI");
        folded.fold_at(
            "panel-added",
            "0.1.0",
            json!({"workspace": "workspace:a", "panel": "terminal:1", "kind": "terminal"}),
        );
        assert_eq!(
            folded.ask("workspaces", json!({}))[0]["panels"],
            json!([{"panel": "terminal:1", "kind": "mozaic:terminal"}])
        );
    }

    #[test]
    fn closing_the_workspace_youre_in_moves_you_to_its_neighbor() {
        let mut folded = folded();
        for (id, name) in [
            ("workspace:a", "Finance"),
            ("workspace:b", "Forms"),
            ("workspace:c", "Notes"),
        ] {
            folded.create(id, name);
        }
        let opened = |folded: &Folded<Pool>| folded.ask("opened", json!({}));
        folded.fold("workspace-opened", json!({"workspace": "workspace:b"}));
        folded.fold("workspace-closed", json!({"workspace": "workspace:b"}));
        assert_eq!(opened(&folded), "workspace:c");
        folded.fold("workspace-closed", json!({"workspace": "workspace:c"}));
        assert_eq!(opened(&folded), "workspace:a");
        let left: Vec<Value> = folded
            .ask("workspaces", json!({}))
            .as_array()
            .unwrap()
            .clone();
        assert_eq!(left.len(), 1);
        assert!(
            folded
                .try_fold("workspace-closed", json!({"workspace": "workspace:gone"}))
                .is_err()
        );
    }

    #[test]
    fn a_workspace_offers_closing_only_while_theres_another() {
        let mut folded = folded();
        folded.create("workspace:a", "Finance");
        let labels = |folded: &Folded<Pool>| -> Vec<String> {
            let here =
                json!({"here": {"workspace": null, "panels": [], "chosen": null, "home": ""}});
            let app = crate::mozaic_workspace::query(
                &folded.state,
                "mozaic:workspace/app",
                &here.to_string(),
            )
            .unwrap();
            app.matches("Close workspace…")
                .map(ToOwned::to_owned)
                .collect()
        };
        assert!(labels(&folded).is_empty());
        folded.create("workspace:b", "Forms");
        assert_eq!(labels(&folded).len(), 2);
    }

    #[test]
    fn a_panel_can_sit_in_several_workspaces() {
        let mut folded = folded();
        folded.create("workspace:a", "Finance UI");
        folded.create("workspace:b", "Forms UI");
        for workspace in ["workspace:a", "workspace:b"] {
            folded
                .fold(
                    "panel-added",
                    json!({"workspace": workspace, "panel": {"panel": "terminal:acme", "kind": "mozaic:terminal"}}),
                );
        }
        let workspaces = folded.ask("workspaces", json!({}));
        assert_eq!(workspaces[0]["panels"], workspaces[1]["panels"]);
    }

    #[test]
    fn the_app_offers_a_new_workspace_where_you_are_and_a_row_per_workspace() {
        let mut folded = folded();
        folded.create("workspace:a", "Finance UI");
        folded.create("workspace:b", "Notes");
        folded.fold("workspace-opened", json!({"workspace": "workspace:b"}));
        let here = json!({"here": {
            "workspace": "workspace:b",
            "panels": [
                {"panel": "terminal:1", "kind": "mozaic:terminal", "title": "web", "folder": "/Users/me/web", "front": false},
                {"panel": "terminal:2", "kind": "mozaic:terminal", "title": "api", "folder": "/Users/me/api", "front": true},
            ],
            "chosen": null,
            "home": "/Users/me",
        }});
        let answer = crate::mozaic_workspace::query(
            &folded.state,
            "mozaic:workspace/app",
            &here.to_string(),
        )
        .unwrap();
        let app: Value = serde_json::from_str(&answer).unwrap();
        let asked = &app[0]["menu"][0]["does"];
        assert_eq!(asked["request"], "new-workspace");
        let payload: Value = serde_json::from_str(asked["payload"].as_str().unwrap()).unwrap();
        assert_eq!(payload["here"]["panels"][1]["folder"], "/Users/me/api");
        assert_eq!(app[0]["more"], "template-menu");
        let rows = app[1]["entries"].as_array().unwrap();
        assert_eq!(app[1]["reorder"], "mozaic:workspace/arrange-workspaces");
        assert_eq!(rows[0]["row"]["label"], "Finance UI");
        assert_eq!(rows[0]["current"], false);
        assert_eq!(rows[1]["current"], true);
        let menu: Vec<&str> = rows[0]["menu"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["label"].as_str().unwrap())
            .collect();
        assert_eq!(menu, ["Move down", "Save as template…", "Close workspace…"]);
        assert_eq!(
            rows[0]["menu"][0]["does"]["payload"],
            json!({"order": ["workspace:b", "workspace:a"]}).to_string()
        );
    }

    #[test]
    fn a_panel_is_in_one_group_at_a_time() {
        let mut folded = folded();
        folded.with_panels(&["a", "b", "c", "d"]);
        folded.make("one", &["a", "b", "c", "a"]);
        folded.make("two", &["c", "d"]);
        assert_eq!(
            folded.groups(),
            json!({"one": ["a", "b"], "two": ["c", "d"]})
        );
        folded.fold(
            "group-joined",
            json!({"workspace": "workspace:a", "group": "two", "panels": ["b", "d"]}),
        );
        assert_eq!(folded.groups(), json!({"two": ["c", "d", "b"]}));
    }

    #[test]
    fn a_group_left_with_one_panel_dissolves_but_one_made_from_a_single_panel_stays() {
        let mut folded = folded();
        folded.with_panels(&["a", "b", "c", "d"]);
        folded.make("pair", &["a", "b"]);
        folded.make("trio", &["c", "d"]);
        folded.make("lone", &["x"]);
        folded.fold(
            "group-left",
            json!({"workspace": "workspace:a", "panel": "a"}),
        );
        folded.fold(
            "panel-removed",
            json!({"workspace": "workspace:a", "panel": "c"}),
        );
        assert_eq!(folded.groups(), json!({"lone": ["x"]}));
    }

    #[test]
    fn a_group_keeps_its_name_and_color_until_it_is_unlinked() {
        let mut folded = folded();
        folded.with_panels(&["a", "b"]);
        folded.make("group:1", &["a", "b"]);
        folded.fold(
            "group-renamed",
            json!({"workspace": "workspace:a", "group": "group:1", "name": "Acme stack"}),
        );
        folded.fold(
            "group-recolored",
            json!({"workspace": "workspace:a", "group": "group:1", "color": "pink"}),
        );
        assert_eq!(
            folded.ask("workspaces", json!({}))[0]["groups"],
            json!([{"group": "group:1", "name": "Acme stack", "color": "pink", "panels": ["a", "b"]}])
        );
        folded.fold(
            "group-unlinked",
            json!({"workspace": "workspace:a", "group": "group:1"}),
        );
        assert_eq!(folded.groups(), json!({}));
        assert_eq!(
            folded.ask("workspaces", json!({}))[0]["panels"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(
            folded
                .try_fold(
                    "group-renamed",
                    json!({"workspace": "workspace:a", "group": "group:1", "name": "x"}),
                )
                .is_err()
        );
    }

    #[test]
    fn a_panel_belongs_to_the_terminal_it_was_last_linked_to() {
        let mut folded = folded();
        assert_eq!(folded.ask("links", json!({})), json!([]));
        for terminal in ["terminal:1", "terminal:2"] {
            folded.fold(
                "panel-linked",
                json!({"link": {"panel": "file:a", "terminal": terminal}}),
            );
        }
        folded.fold(
            "panel-linked",
            json!({"link": {"panel": "file:b", "terminal": "terminal:1"}}),
        );
        assert_eq!(
            folded.ask("links", json!({})),
            json!([
                {"panel": "file:a", "terminal": "terminal:2"},
                {"panel": "file:b", "terminal": "terminal:1"},
            ])
        );
    }

    #[test]
    fn the_last_workspace_opened_is_remembered() {
        let mut folded = folded();
        assert_eq!(folded.ask("opened", json!({})), Value::Null);
        folded.create("workspace:a", "Finance UI");
        folded.fold("workspace-opened", json!({"workspace": "workspace:a"}));
        assert_eq!(folded.ask("opened", json!({})), json!("workspace:a"));
        assert!(
            folded
                .try_fold("workspace-opened", json!({"workspace": "workspace:z"}))
                .is_err()
        );
    }

    #[test]
    fn workspaces_keep_the_order_they_were_arranged_in_with_new_ones_after() {
        let mut folded = folded();
        for (workspace, name) in [
            ("workspace:a", "A"),
            ("workspace:b", "B"),
            ("workspace:c", "C"),
        ] {
            folded.create(workspace, name);
        }
        folded.fold_at(
            "workspaces-arranged",
            "0.6.0",
            json!({"order": ["workspace:c", "workspace:a"]}),
        );
        folded.create("workspace:d", "D");
        let names: Vec<Value> = folded
            .ask("workspaces", json!({}))
            .as_array()
            .unwrap()
            .iter()
            .map(|workspace| workspace["name"].clone())
            .collect();
        assert_eq!(names, [json!("C"), json!("A"), json!("B"), json!("D")]);
    }
}
