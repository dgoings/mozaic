use std::path::PathBuf;

use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event};

use crate::compose::{self, Described};
use crate::folders::{first_folder, first_terminals, folder_named, holding};
use crate::menu::save_as_template;
use crate::mozaic_workspace::{
    AddFolder, AddFolderReply, AddPanel, AddPanelReply, AllPanels, ArrangeWorkspaces,
    ArrangeWorkspacesReply, CloseWorkspace, CloseWorkspaceReply, ColorGroup, ColorGroupReply,
    CreateWorkspace, CreateWorkspaceReply, DismissSuggestion, DismissSuggestionReply, FolderAdded,
    FolderRemoved, FolderWhy, Folderless, Group, GroupJoined, GroupLeft, GroupMade, GroupRecolored,
    GroupRenamed, GroupUnlinked, JoinGroup, JoinGroupReply, LeaveGroup, LeaveGroupReply, Link,
    LinkPanel, LinkPanelReply, ListPanels, ListPanelsReply, ListTemplates, ListTemplatesReply,
    ListedPanel, ListedWorkspace, MakeGroup, MakeGroupReply, NewWorkspace, NewWorkspaceReply,
    OpenTemplate, OpenTemplateFile, OpenTemplateFileReply, OpenTemplateReply, OpenWorkspace,
    OpenWorkspaceReply, Opened, Panel, PanelAdded, PanelLinked, PanelRemoved, PanelRenamed,
    Reactor, ReadTemplate, ReadTemplateReply, RemoveFolder, RemoveFolderReply, RemovePanel,
    RemovePanelReply, RenameGroup, RenameGroupReply, RenamePanel, RenamePanelReply,
    RenameWorkspace, RenameWorkspaceReply, SaveTemplate, SaveTemplateReply, SaveWorkspaceTemplate,
    SaveWorkspaceTemplateReply, Settings, StartsWith, SuggestionDismissed, Template, TemplateAsked,
    TemplateMenu, TemplateMenuReply, TemplatePanel, UnlinkGroup, UnlinkGroupReply, Workspace,
    WorkspaceClosed, WorkspaceCreated, WorkspaceOpened, WorkspaceRenamed, Workspaces,
    WorkspacesArranged,
};
use crate::templates;
use mozaic_canvas::Layout;
use mozaic_file::{File, View as FileView};
use mozaic_git::{CurrentRepo, RepoSeen};
use mozaic_terminal::{CurrentSession, SessionStarted};
use mozaic_ui::{Does, Entry, Here, NearbyPanel, Sent};

const TERMINAL: &str = mozaic_terminal::PACKAGE;
const FILE: &str = mozaic_file::PACKAGE;
const WORKSPACES: &str = crate::mozaic_workspace::PACKAGE;
const LOOKED_AT_MS: u32 = 2_000;
const GLYPHS: [&str; 11] = ["◆", "▲", "⬢", "✦", "●", "✚", "◐", "◇", "◈", "❄", "◉"];

#[derive(Default)]
pub struct Pool;

fn listed(stream: &str) -> Vec<Workspace> {
    mozaic_reactor::query(stream, &Workspaces {}).unwrap_or_default()
}

fn unused(choices: &[&str], taken: &[&str]) -> String {
    let fresh = choices.iter().find(|choice| !taken.contains(choice));
    fresh
        .unwrap_or(&choices[taken.len() % choices.len()])
        .to_string()
}

fn named(name: &str, what: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        Err(format!("a {what} needs a name"))
    } else {
        Ok(name.to_owned())
    }
}

fn find<'a>(workspaces: &'a [Workspace], id: &str) -> Result<&'a Workspace, String> {
    workspaces
        .iter()
        .find(|workspace| workspace.workspace == id)
        .ok_or_else(|| format!("there's no workspace `{id}`"))
}

fn group_in<'a>(workspace: &'a Workspace, id: &str) -> Result<&'a Group, String> {
    workspace
        .groups
        .iter()
        .find(|group| group.group == id)
        .ok_or_else(|| format!("there's no group `{id}`"))
}

fn members(workspace: &Workspace, panels: Vec<String>) -> Result<Vec<String>, String> {
    if panels.is_empty() {
        return Err("a group needs at least one panel".to_owned());
    }
    match panels
        .iter()
        .find(|panel| !workspace.panels.iter().any(|held| &held.panel == *panel))
    {
        Some(stray) => Err(format!("`{stray}` isn't in that workspace")),
        None => Ok(panels),
    }
}

fn group_name(workspace: &Workspace) -> String {
    let taken = |n: &usize| {
        workspace
            .groups
            .iter()
            .any(|group| group.name == format!("Group {n}"))
    };
    let n = (1..).find(|n| !taken(n)).unwrap_or(1);
    format!("Group {n}")
}

fn first_of(terminal: &str, cwd: Option<String>) -> Option<String> {
    let repo = mozaic_reactor::query(terminal, &CurrentRepo {})
        .ok()
        .flatten()
        .map(|repo| repo.root);
    let cwd = cwd.or_else(|| {
        mozaic_reactor::query(terminal, &CurrentSession {})
            .ok()
            .flatten()
            .map(|session| session.cwd)
    });
    first_folder(
        repo.as_deref(),
        cwd.as_deref(),
        &home().display().to_string(),
    )
}

fn started_by(terminal: &str, folder: impl FnOnce() -> Option<String>) -> Result<(), String> {
    let folderless = mozaic_reactor::query(WORKSPACES, &Folderless {})?;
    if folderless.is_empty() {
        return Ok(());
    }
    let waiting = holding(&listed(WORKSPACES), &folderless, terminal);
    if waiting.is_empty() {
        return Ok(());
    }
    let Some(folder) = folder() else {
        return Ok(());
    };
    for workspace in waiting {
        let added = FolderAdded {
            workspace,
            folder: folder.clone(),
            why: FolderWhy::FirstTerminal,
        };
        mozaic_reactor::emit(WORKSPACES, &added, None)?;
    }
    Ok(())
}

impl Reactor for Pool {
    fn session_started(&mut self, event: Event<SessionStarted>) -> Result<(), String> {
        let Event {
            stream, payload, ..
        } = event;
        mozaic_reactor::spawn(async move {
            mozaic_reactor::sleep(LOOKED_AT_MS).await;
            if let Err(reason) = started_by(&stream, || first_of(&stream, Some(payload.cwd))) {
                eprintln!("couldn't start a workspace's folders from {stream}: {reason}");
            }
        });
        Ok(())
    }

    fn repo_seen(&mut self, event: Event<RepoSeen>) -> Result<(), String> {
        let Event {
            stream, payload, ..
        } = event;
        match payload.repo {
            Some(repo) => started_by(&stream, || first_folder(Some(&repo.root), None, "")),
            None => Ok(()),
        }
    }

    fn add_folder(&mut self, event: Event<AddFolder>) -> Result<Answer<AddFolderReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let workspaces = listed(&stream);
        let added = find(&workspaces, &payload.workspace).and_then(|workspace| {
            let folder = folder_named(&payload.folder, &home().display().to_string())?;
            if !std::fs::metadata(&folder).is_ok_and(|metadata| metadata.is_dir()) {
                return Err(format!("{folder} isn't a folder"));
            }
            Ok((!workspace.folders.contains(&folder)).then(|| FolderAdded {
                workspace: payload.workspace.clone(),
                folder,
                why: FolderWhy::You,
            }))
        });
        match added {
            Ok(Some(fact)) => mozaic_reactor::record(&stream, &id, Ok(fact), ()),
            Ok(None) => Ok(Answer::Now(AddFolderReply::Ok { value: () })),
            Err(value) => Ok(Answer::Now(AddFolderReply::Err { value })),
        }
    }

    fn remove_folder(
        &mut self,
        event: Event<RemoveFolder>,
    ) -> Result<Answer<RemoveFolderReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let fact = find(&listed(&stream), &payload.workspace).and_then(|workspace| {
            workspace
                .folders
                .contains(&payload.folder)
                .then_some(())
                .ok_or_else(|| format!("Files doesn't show {} there", payload.folder))?;
            Ok(FolderRemoved {
                workspace: payload.workspace,
                folder: payload.folder,
            })
        });
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn create_workspace(
        &mut self,
        event: Event<CreateWorkspace>,
    ) -> Result<Answer<CreateWorkspaceReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let name = match named(&payload.name, "workspace") {
            Ok(name) => name,
            Err(value) => return Ok(Answer::Now(CreateWorkspaceReply::Err { value })),
        };
        let taken = listed(&stream);
        let glyphs: Vec<&str> = taken.iter().map(|taken| taken.glyph.as_str()).collect();
        let workspace = format!("workspace:{id}");
        let glyph = payload
            .glyph
            .filter(|glyph| (1..=2).contains(&glyph.trim().chars().count()))
            .map_or_else(|| unused(&GLYPHS, &glyphs), |glyph| glyph.trim().to_owned());
        let color = payload
            .color
            .map(|color| color.trim().to_owned())
            .unwrap_or_default();
        let created = WorkspaceCreated {
            workspace: workspace.clone(),
            name,
            glyph,
            color,
        };
        mozaic_reactor::emit(&stream, &created, Some(&id))?;
        Ok(Answer::Now(CreateWorkspaceReply::Ok { value: workspace }))
    }

    fn rename_workspace(
        &mut self,
        event: Event<RenameWorkspace>,
    ) -> Result<Answer<RenameWorkspaceReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let renamed = named(&payload.name, "workspace").and_then(|name| {
            find(&listed(&stream), &payload.workspace)?;
            Ok(WorkspaceRenamed {
                workspace: payload.workspace,
                name,
            })
        });
        Ok(Answer::Now(match renamed {
            Ok(renamed) => {
                mozaic_reactor::emit(&stream, &renamed, Some(&id))?;
                RenameWorkspaceReply::Ok { value: () }
            }
            Err(value) => RenameWorkspaceReply::Err { value },
        }))
    }

    fn open_workspace(
        &mut self,
        event: Event<OpenWorkspace>,
    ) -> Result<Answer<OpenWorkspaceReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if let Err(value) = find(&listed(&stream), &payload.workspace) {
            return Ok(Answer::Now(OpenWorkspaceReply::Err { value }));
        }
        let opened = WorkspaceOpened {
            workspace: payload.workspace,
        };
        mozaic_reactor::emit(&stream, &opened, Some(&id))?;
        Ok(Answer::Now(OpenWorkspaceReply::Ok { value: () }))
    }

    fn close_workspace(
        &mut self,
        event: Event<CloseWorkspace>,
    ) -> Result<Answer<CloseWorkspaceReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let workspaces = listed(&stream);
        if let Err(value) = find(&workspaces, &payload.workspace) {
            return Ok(Answer::Now(CloseWorkspaceReply::Err { value }));
        }
        if workspaces.len() < 2 {
            let value = "it's your only workspace: make another before closing this one".to_owned();
            return Ok(Answer::Now(CloseWorkspaceReply::Err { value }));
        }
        let closed = WorkspaceClosed {
            workspace: payload.workspace,
        };
        mozaic_reactor::emit(&stream, &closed, Some(&id))?;
        Ok(Answer::Now(CloseWorkspaceReply::Ok { value: () }))
    }

    fn list_panels(&mut self, event: Event<ListPanels>) -> Result<Answer<ListPanelsReply>, String> {
        let opened = mozaic_reactor::query(WORKSPACES, &Opened {})?;
        let workspaces = listed(WORKSPACES)
            .into_iter()
            .map(|workspace| ListedWorkspace {
                open: opened.as_deref() == Some(workspace.workspace.as_str()),
                panels: workspace
                    .panels
                    .iter()
                    .map(|panel| listed_panel(panel, &event.stream))
                    .collect(),
                name: workspace.name,
            })
            .collect();
        let value = AllPanels {
            you: event.stream,
            workspaces,
        };
        Ok(Answer::Now(ListPanelsReply::Ok { value }))
    }

    fn arrange_workspaces(
        &mut self,
        event: Event<ArrangeWorkspaces>,
    ) -> Result<Answer<ArrangeWorkspacesReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let workspaces = listed(&stream);
        if let Some(Err(value)) = payload
            .order
            .iter()
            .map(|workspace| find(&workspaces, workspace))
            .find(Result::is_err)
        {
            return Ok(Answer::Now(ArrangeWorkspacesReply::Err { value }));
        }
        let arranged = WorkspacesArranged {
            order: payload.order,
        };
        mozaic_reactor::emit(&stream, &arranged, Some(&id))?;
        Ok(Answer::Now(ArrangeWorkspacesReply::Ok { value: () }))
    }

    fn add_panel(&mut self, event: Event<AddPanel>) -> Result<Answer<AddPanelReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        if payload.kind.trim().is_empty() {
            let value = "a panel needs a kind, the extension that draws it".to_owned();
            return Ok(Answer::Now(AddPanelReply::Err { value }));
        }
        let workspaces = listed(&stream);
        let workspace = match find(&workspaces, &payload.workspace) {
            Ok(workspace) => workspace,
            Err(value) => return Ok(Answer::Now(AddPanelReply::Err { value })),
        };
        if !workspace
            .panels
            .iter()
            .any(|panel| panel.panel == payload.panel)
        {
            let added = PanelAdded {
                workspace: payload.workspace,
                panel: Panel {
                    panel: payload.panel,
                    kind: payload.kind,
                },
            };
            mozaic_reactor::emit(&stream, &added, Some(&id))?;
        }
        Ok(Answer::Now(AddPanelReply::Ok { value: () }))
    }

    fn remove_panel(
        &mut self,
        event: Event<RemovePanel>,
    ) -> Result<Answer<RemovePanelReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let workspaces = listed(&stream);
        let member = find(&workspaces, &payload.workspace).and_then(|workspace| {
            workspace
                .panels
                .iter()
                .any(|panel| panel.panel == payload.panel)
                .then_some(())
                .ok_or_else(|| format!("`{}` isn't in that workspace", payload.panel))
        });
        if let Err(value) = member {
            return Ok(Answer::Now(RemovePanelReply::Err { value }));
        }
        let removed = PanelRemoved {
            workspace: payload.workspace,
            panel: payload.panel,
        };
        mozaic_reactor::emit(&stream, &removed, Some(&id))?;
        Ok(Answer::Now(RemovePanelReply::Ok { value: () }))
    }

    fn make_group(&mut self, event: Event<MakeGroup>) -> Result<Answer<MakeGroupReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let made = find(&listed(&stream), &payload.workspace).and_then(|workspace| {
            Ok(GroupMade {
                group: Group {
                    group: format!("group:{id}"),
                    name: payload
                        .name
                        .clone()
                        .unwrap_or_else(|| group_name(workspace)),
                    color: String::new(),
                    panels: members(workspace, payload.panels)?,
                },
                workspace: payload.workspace,
            })
        });
        let group = made
            .as_ref()
            .map(|made| made.group.group.clone())
            .unwrap_or_default();
        mozaic_reactor::record(&stream, &id, made, group)
    }

    fn join_group(&mut self, event: Event<JoinGroup>) -> Result<Answer<JoinGroupReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let fact = find(&listed(&stream), &payload.workspace).and_then(|workspace| {
            group_in(workspace, &payload.group)?;
            Ok(GroupJoined {
                panels: members(workspace, payload.panels)?,
                workspace: payload.workspace,
                group: payload.group,
            })
        });
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn leave_group(&mut self, event: Event<LeaveGroup>) -> Result<Answer<LeaveGroupReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let fact = find(&listed(&stream), &payload.workspace).and_then(|workspace| {
            workspace
                .groups
                .iter()
                .any(|group| group.panels.contains(&payload.panel))
                .then_some(())
                .ok_or_else(|| format!("`{}` isn't in a group", payload.panel))?;
            Ok(GroupLeft {
                workspace: payload.workspace,
                panel: payload.panel,
            })
        });
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn rename_panel(
        &mut self,
        event: Event<RenamePanel>,
    ) -> Result<Answer<RenamePanelReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let name = payload
            .name
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        let fact = if listed(&stream).iter().any(|workspace| {
            workspace
                .panels
                .iter()
                .any(|panel| panel.panel == payload.panel)
        }) {
            Ok(PanelRenamed {
                panel: payload.panel,
                name,
            })
        } else {
            Err(format!("there's no panel `{}`", payload.panel))
        };
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn rename_group(
        &mut self,
        event: Event<RenameGroup>,
    ) -> Result<Answer<RenameGroupReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let fact = find(&listed(&stream), &payload.workspace).and_then(|workspace| {
            group_in(workspace, &payload.group)?;
            Ok(GroupRenamed {
                name: named(&payload.name, "group")?,
                workspace: payload.workspace,
                group: payload.group,
            })
        });
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn color_group(&mut self, event: Event<ColorGroup>) -> Result<Answer<ColorGroupReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let fact = find(&listed(&stream), &payload.workspace).and_then(|workspace| {
            group_in(workspace, &payload.group)?;
            if payload.color.trim().is_empty() {
                return Err("a group's color needs a name, such as one of the theme's".to_owned());
            }
            Ok(GroupRecolored {
                workspace: payload.workspace,
                group: payload.group,
                color: payload.color,
            })
        });
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn unlink_group(
        &mut self,
        event: Event<UnlinkGroup>,
    ) -> Result<Answer<UnlinkGroupReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let fact = find(&listed(&stream), &payload.workspace).and_then(|workspace| {
            group_in(workspace, &payload.group)?;
            Ok(GroupUnlinked {
                workspace: payload.workspace,
                group: payload.group,
            })
        });
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn link_panel(&mut self, event: Event<LinkPanel>) -> Result<Answer<LinkPanelReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let workspaces = listed(&stream);
        let held = |wanted: &str| {
            workspaces
                .iter()
                .flat_map(|workspace| &workspace.panels)
                .find(|panel| panel.panel == wanted)
        };
        let fact = match (held(&payload.panel), held(&payload.terminal)) {
            (None, _) => Err(format!("`{}` isn't in a workspace", payload.panel)),
            (_, Some(terminal)) if terminal.kind == TERMINAL => Ok(PanelLinked {
                link: Link {
                    panel: payload.panel,
                    terminal: payload.terminal,
                },
            }),
            _ => Err(format!("`{}` isn't a terminal", payload.terminal)),
        };
        mozaic_reactor::record(&stream, &id, fact, ())
    }

    fn dismiss_suggestion(
        &mut self,
        event: Event<DismissSuggestion>,
    ) -> Result<Answer<DismissSuggestionReply>, String> {
        let Event {
            id,
            stream,
            payload,
            ..
        } = event;
        let dismissed = find(&listed(&stream), &payload.workspace).map(|_| SuggestionDismissed {
            workspace: payload.workspace,
            key: payload.key,
        });
        mozaic_reactor::record(&stream, &id, dismissed, ())
    }

    fn list_templates(
        &mut self,
        _event: Event<ListTemplates>,
    ) -> Result<Answer<ListTemplatesReply>, String> {
        Ok(Answer::Now(
            templates_folder()
                .map(|folder| templates::list(&folder))
                .into(),
        ))
    }

    fn read_template(
        &mut self,
        event: Event<ReadTemplate>,
    ) -> Result<Answer<ReadTemplateReply>, String> {
        let read = templates_folder()
            .and_then(|folder| templates::read(&folder, &event.payload.file, &home()))
            .map(|(template, _)| template);
        Ok(Answer::Now(read.into()))
    }

    fn save_template(
        &mut self,
        event: Event<SaveTemplate>,
    ) -> Result<Answer<SaveTemplateReply>, String> {
        let SaveTemplate {
            file,
            template,
            replace,
        } = event.payload;
        let saved = templates_folder().and_then(|folder| {
            let saved = templates::Saved {
                template: &template,
                folders: &[],
            };
            templates::save(&folder, &file, &saved, &home(), replace)
        });
        Ok(Answer::Now(saved.into()))
    }

    fn new_workspace(
        &mut self,
        event: Event<NewWorkspace>,
    ) -> Result<Answer<NewWorkspaceReply>, String> {
        let Event {
            stream, payload, ..
        } = event;
        let name = payload.name.trim();
        if name.is_empty() {
            let value = "A workspace needs a name".to_owned();
            return Ok(Answer::Now(NewWorkspaceReply::Err { value }));
        }
        let with_terminal =
            mozaic_reactor::settings_or(Settings::defaults).starts_with == StartsWith::Terminal;
        let panels = with_terminal
            .then(|| TemplatePanel {
                id: "terminal".to_owned(),
                kind: TERMINAL.to_owned(),
                cwd: payload.here.as_ref().and_then(front_folder),
                run: None,
                path: None,
                view: None,
            })
            .into_iter()
            .collect();
        let template = Template {
            name: name.to_owned(),
            glyph: None,
            color: None,
            panels,
            groups: Vec::new(),
            places: Vec::new(),
            collapsed: Vec::new(),
            collapsed_groups: Vec::new(),
            view: None,
        };
        let asked = TemplateAsked {
            template,
            folders: Vec::new(),
        };
        mozaic_reactor::live(&stream, &asked)?;
        Ok(Answer::Now(NewWorkspaceReply::Ok { value: () }))
    }

    fn template_menu(
        &mut self,
        _event: Event<TemplateMenu>,
    ) -> Result<Answer<TemplateMenuReply>, String> {
        let entries = templates_folder().and_then(|folder| {
            let saved: Vec<Entry> = templates::list(&folder)
                .into_iter()
                .map(|file| Entry {
                    label: format!("From {}", file.name),
                    description: Some(format!("{}.toml", file.file)),
                    current: false,
                    does: Does::Request(Sent {
                        request: "open-template-file".to_owned(),
                        payload: serde_json::json!({ "file": file.file }).to_string(),
                    }),
                    fold: None,
                })
                .collect();
            if saved.is_empty() {
                save_the_first()
            } else {
                Ok(saved)
            }
        });
        Ok(Answer::Now(entries.into()))
    }

    fn open_template_file(
        &mut self,
        event: Event<OpenTemplateFile>,
    ) -> Result<Answer<OpenTemplateFileReply>, String> {
        let Event {
            stream, payload, ..
        } = event;
        let read =
            templates_folder().and_then(|folder| templates::read(&folder, &payload.file, &home()));
        match read {
            Ok((template, folders)) => {
                mozaic_reactor::live(&stream, &TemplateAsked { template, folders })?;
                Ok(Answer::Now(OpenTemplateFileReply::Ok { value: () }))
            }
            Err(value) => Ok(Answer::Now(OpenTemplateFileReply::Err { value })),
        }
    }

    fn save_workspace_template(
        &mut self,
        event: Event<SaveWorkspaceTemplate>,
    ) -> Result<Answer<SaveWorkspaceTemplateReply>, String> {
        let Event {
            stream, payload, ..
        } = event;
        let workspaces = listed(&stream);
        let saved = find(&workspaces, &payload.workspace).and_then(|workspace| {
            let arrangement = mozaic_reactor::query(&workspace.workspace, &Layout {}).ok();
            let described = workspace
                .panels
                .iter()
                .map(|panel| (panel.panel.clone(), described(panel)))
                .collect();
            let template = compose::compose(workspace, &described, arrangement.as_ref());
            templates_folder().and_then(|folder| {
                let saved = templates::Saved {
                    template: &template,
                    folders: &workspace.folders,
                };
                templates::save(&folder, &payload.file, &saved, &home(), false)
            })
        });
        Ok(Answer::Now(saved.into()))
    }

    fn open_template(
        &mut self,
        event: Event<OpenTemplate>,
    ) -> Result<Answer<OpenTemplateReply>, String> {
        let Event {
            stream, payload, ..
        } = event;
        if payload.template.name.trim().is_empty() {
            let value = "A workspace needs a name".to_owned();
            return Ok(Answer::Now(OpenTemplateReply::Err { value }));
        }
        let asked = TemplateAsked {
            template: payload.template,
            folders: Vec::new(),
        };
        mozaic_reactor::live(&stream, &asked)?;
        Ok(Answer::Now(OpenTemplateReply::Ok { value: () }))
    }
}

fn front_folder(here: &Here) -> Option<String> {
    let terminals: Vec<&NearbyPanel> = here
        .panels
        .iter()
        .filter(|panel| panel.kind == TERMINAL && panel.folder.is_some())
        .collect();
    terminals
        .iter()
        .find(|panel| panel.front)
        .or_else(|| terminals.first())
        .and_then(|panel| panel.folder.clone())
}

fn listed_panel(panel: &Panel, asked_on: &str) -> ListedPanel {
    let session = (panel.kind == TERMINAL)
        .then(|| mozaic_reactor::query(&panel.panel, &CurrentSession {}).ok())
        .flatten()
        .flatten();
    let file = (panel.kind == FILE)
        .then(|| mozaic_reactor::query(&panel.panel, &File {}).ok())
        .flatten()
        .flatten();
    ListedPanel {
        panel: panel.panel.clone(),
        kind: panel.kind.clone(),
        running: session.as_ref().is_some_and(|session| session.busy),
        folder: session.map(|session| session.cwd),
        path: file.map(|opened| opened.path),
        yours: panel.panel == asked_on,
    }
}

fn described(panel: &Panel) -> Described {
    match panel.kind.as_str() {
        TERMINAL => Described {
            cwd: mozaic_reactor::query(&panel.panel, &CurrentSession {})
                .ok()
                .flatten()
                .map(|session| session.cwd),
            ..Described::default()
        },
        FILE => mozaic_reactor::query(&panel.panel, &File {})
            .ok()
            .flatten()
            .map_or_else(Described::default, |opened| Described {
                cwd: None,
                path: Some(opened.path),
                view: Some(
                    match opened.view {
                        FileView::Read => "read",
                        FileView::Edit => "edit",
                    }
                    .to_owned(),
                ),
            }),
        _ => Described::default(),
    }
}

fn save_the_first() -> Result<Vec<Entry>, String> {
    let opened = mozaic_reactor::query(WORKSPACES, &Opened {})?;
    Ok(listed(WORKSPACES)
        .into_iter()
        .filter(|workspace| opened.as_deref() == Some(workspace.workspace.as_str()))
        .map(|workspace| {
            save_as_template(
                &workspace.workspace,
                format!("Save {} as a template…", workspace.name),
            )
        })
        .collect())
}

fn templates_folder() -> Result<PathBuf, String> {
    std::env::var_os("MOZAIC_CONFIG_DIR")
        .map(|config| PathBuf::from(config).join("workspaces"))
        .ok_or_else(|| "Mozaic didn't say where your settings are (MOZAIC_CONFIG_DIR)".to_owned())
}

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
}

impl Restarted for Pool {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        let folderless = mozaic_reactor::query(WORKSPACES, &Folderless {})?;
        for (workspace, terminal) in first_terminals(&listed(WORKSPACES), &folderless) {
            if let Some(folder) = first_of(&terminal, None) {
                let added = FolderAdded {
                    workspace,
                    folder,
                    why: FolderWhy::FirstTerminal,
                };
                mozaic_reactor::emit(WORKSPACES, &added, None)?;
            }
        }
        Ok(())
    }
}
