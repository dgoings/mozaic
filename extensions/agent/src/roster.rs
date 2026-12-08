use mozaic_wit_json::U64;
use serde::{Deserialize, Serialize};

use crate::mozaic_agent::{SessionDownHow, SessionRow, SessionState};

pub const KEPT: usize = 200;

#[derive(Default, Serialize, Deserialize)]
pub struct Roster(Vec<SessionRow>);

fn state_of(how: SessionDownHow) -> SessionState {
    match how {
        SessionDownHow::Ended => SessionState::Ended,
        SessionDownHow::Stopped => SessionState::Stopped,
        SessionDownHow::Failed => SessionState::Failed,
    }
}

fn is_live(row: &SessionRow) -> bool {
    row.state == SessionState::Live
}

impl Roster {
    pub fn live(&mut self, row: SessionRow) {
        self.0.retain(|each| each.strm != row.strm);
        self.0.insert(0, row);
        self.trim();
    }

    pub fn down(&mut self, strm: &str, how: SessionDownHow, reason: String, at: u64) {
        let Some(at_index) = self.0.iter().position(|each| each.strm == strm) else {
            return;
        };
        let mut row = self.0.remove(at_index);
        row.state = state_of(how);
        row.reason = Some(reason).filter(|reason| !reason.is_empty());
        row.since = U64(at);
        self.0.insert(0, row);
    }

    pub fn rows(&self) -> Vec<SessionRow> {
        self.0.clone()
    }

    fn trim(&mut self) {
        while self.0.len() > KEPT {
            match self.0.iter().rposition(|row| !is_live(row)) {
                Some(oldest) => {
                    self.0.remove(oldest);
                }
                None => return,
            }
        }
    }
}
