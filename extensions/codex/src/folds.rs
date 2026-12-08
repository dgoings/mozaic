use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::mozaic_codex::{AdapterInstalled, CurrentStatusReply, Fold, Status, Upcasters};

#[derive(Serialize, Deserialize)]
pub struct Codex {
    status: Status,
}

impl Default for Codex {
    fn default() -> Self {
        Codex {
            status: Status {
                adapter: None,
                codex: None,
            },
        }
    }
}

impl Fold for Codex {
    fn adapter_installed(&mut self, event: Event<AdapterInstalled>) -> Result<(), String> {
        let installed = event.payload;
        self.status = Status {
            adapter: Some(installed.adapter),
            codex: Some(installed.codex),
        };
        Ok(())
    }

    fn current_status(&self) -> CurrentStatusReply {
        self.status.clone()
    }
}

impl Upcasters for Codex {}
