use std::path::Path;

use mozaic_ui::{Does, Entry, Item, Placing, Quiet, Sent};
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::mozaic_containers::{
    ChipReply, Container, Fold, PlacementReply, ShellPlaced, Upcasters,
};

#[derive(Default, Serialize, Deserialize)]
pub struct Placed {
    container: Option<Container>,
}

fn entry(label: &str, description: String, current: bool, request: &str) -> Entry {
    Entry {
        label: label.to_owned(),
        description: Some(description),
        current,
        does: Does::Request(Sent {
            request: request.to_owned(),
            payload: "{}".to_owned(),
        }),
        fold: None,
    }
}

impl Fold for Placed {
    fn shell_placed(&mut self, event: Event<ShellPlaced>) -> Result<(), String> {
        self.container = event.payload.container;
        Ok(())
    }

    fn placement(&self) -> PlacementReply {
        self.container.clone()
    }

    fn chip(&self) -> ChipReply {
        let docker = self.container.is_some();
        let folder = self
            .container
            .as_ref()
            .and_then(|container| Path::new(&container.folder).file_name())
            .map_or_else(
                || "This folder".to_owned(),
                |name| name.to_string_lossy().into_owned(),
            );
        let mut menu = vec![
            entry(
                "This Mac",
                "A shell on your Mac".to_owned(),
                !docker,
                "use-mac",
            ),
            entry(
                "Docker",
                if docker {
                    format!("{folder} in its own container")
                } else {
                    format!(
                        "{folder} in its own container, after downloading its image if Docker doesn't have it yet"
                    )
                },
                docker,
                "use-docker",
            ),
        ];
        if docker {
            menu.push(entry(
                "Rebuild container",
                "Start it fresh, with the current image and ports".to_owned(),
                false,
                "rebuild",
            ));
        }
        Some(Item {
            text: if docker { "Docker" } else { "This Mac" }.to_owned(),
            detail: None,
            tone: None,
            menu,
            more: None,
            placing: Some(Placing {
                quiet: (!docker).then_some(Quiet::MenuOnly),
                section: Some("Runs on".to_owned()),
                inline: true,
                hover: None,
            }),
        })
    }
}

impl Upcasters for Placed {}
