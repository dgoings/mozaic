use mozaic_agent::{
    PermissionAnswered, PermissionAsked, QuestionAnswered, QuestionAsked, SessionDown,
    SessionFailed, SessionLive, SessionStopped, TurnFinished, TurnInterrupted, TurnStarted,
};
use mozaic_attention::{SignalCleared, SignalRaised};
use mozaic_catalog::ExtensionsLoaded;
use mozaic_reactor::Restarted;
use mozaic_wit_json::Event;

use crate::gather;
use crate::mozaic_control::Reactor;

#[derive(Default)]
pub struct Control;

impl Restarted for Control {
    fn restarted(&mut self, _reason: &str) -> Result<(), String> {
        gather::read_buttons();
        gather::restart();
        Ok(())
    }
}

fn heard() -> Result<(), String> {
    gather::hear();
    Ok(())
}

impl Reactor for Control {
    fn session_live(&mut self, _event: Event<SessionLive>) -> Result<(), String> {
        heard()
    }

    fn session_down(&mut self, _event: Event<SessionDown>) -> Result<(), String> {
        heard()
    }

    fn session_stopped(&mut self, _event: Event<SessionStopped>) -> Result<(), String> {
        heard()
    }

    fn turn_started(&mut self, _event: Event<TurnStarted>) -> Result<(), String> {
        heard()
    }

    fn turn_finished(&mut self, _event: Event<TurnFinished>) -> Result<(), String> {
        heard()
    }

    fn turn_interrupted(&mut self, _event: Event<TurnInterrupted>) -> Result<(), String> {
        heard()
    }

    fn permission_asked(&mut self, _event: Event<PermissionAsked>) -> Result<(), String> {
        heard()
    }

    fn permission_answered(&mut self, _event: Event<PermissionAnswered>) -> Result<(), String> {
        heard()
    }

    fn question_asked(&mut self, _event: Event<QuestionAsked>) -> Result<(), String> {
        heard()
    }

    fn question_answered(&mut self, _event: Event<QuestionAnswered>) -> Result<(), String> {
        heard()
    }

    fn session_failed(&mut self, _event: Event<SessionFailed>) -> Result<(), String> {
        heard()
    }

    fn signal_raised(&mut self, _event: Event<SignalRaised>) -> Result<(), String> {
        heard()
    }

    fn signal_cleared(&mut self, _event: Event<SignalCleared>) -> Result<(), String> {
        heard()
    }

    fn extensions_loaded(&mut self, event: Event<ExtensionsLoaded>) -> Result<(), String> {
        gather::note_buttons(&event.payload.extensions, Some(&event.id));
        heard()
    }
}
