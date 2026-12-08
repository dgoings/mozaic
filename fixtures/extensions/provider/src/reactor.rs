use mozaic_agent::{
    Provider as Offered, ProviderReady, ProviderWanted, SessionFailed, StreamProvider, Variable,
};
use mozaic_reactor::Restarted;
use mozaic_wit_json::{Answer, Event};

use crate::fixture_provider::{
    OfferCodex, OfferCodexReply, OfferLimits, OfferLimitsReply, Provide, ProvideReply, Provided,
    Reactor,
};

const PROVIDERS: &str = mozaic_agent::PACKAGE;
const STREAM: &str = crate::fixture_provider::PACKAGE;
const SECOND: &str = "fixture-b";

#[derive(Default)]
pub struct Provider {
    fallback: Option<ProviderReady>,
}

fn ready(ready: &ProviderReady, caused_by: &str) -> Result<(), String> {
    mozaic_reactor::emit(PROVIDERS, ready, Some(caused_by))?;
    let provided = Provided {
        provider: ready.provider.provider.clone(),
        fallback: ready.provider.fallback,
    };
    mozaic_reactor::emit(STREAM, &provided, Some(caused_by))
}

fn scripted(sdk: &str) -> ProviderReady {
    ProviderReady {
        provider: Offered {
            provider: "limits".into(),
            name: "Claude".into(),
            program: "node".into(),
            args: vec![format!("{sdk}/fixtures/agents/limits.mjs")],
            env: Vec::new(),
            agent_version: "scripted".into(),
            adapter_version: None,
            adapter: None,
            meta: None,
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: None,
            place: None,
        },
    }
}

fn fake_codex(sdk: &str) -> ProviderReady {
    ProviderReady {
        provider: Offered {
            provider: "codex".into(),
            name: "Codex".into(),
            program: "node".into(),
            args: vec![format!("{sdk}/fixtures/agents/codex.mjs")],
            env: vec![Variable {
                name: "NO_BROWSER".into(),
                value: "1".into(),
            }],
            agent_version: "fake".into(),
            adapter_version: None,
            adapter: None,
            meta: None,
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: None,
            place: None,
        },
    }
}

fn sdk() -> Result<String, String> {
    std::env::var("MOZAIC_SDK").map_err(|_| "Mozaic didn't say where its source is".to_owned())
}

fn second() -> ProviderReady {
    ProviderReady {
        provider: Offered {
            provider: SECOND.into(),
            name: "Fixture B".into(),
            program: SECOND.into(),
            args: Vec::new(),
            env: Vec::new(),
            agent_version: "1.0.0".into(),
            adapter_version: None,
            adapter: None,
            meta: None,
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: None,
            place: None,
        },
    }
}

fn parse(text: &str) -> Result<ProviderReady, String> {
    serde_json::from_str(text)
        .map(|provider| ProviderReady { provider })
        .map_err(|error| error.to_string())
}

impl Reactor for Provider {
    fn provide(&mut self, event: Event<Provide>) -> Result<Answer<ProvideReply>, String> {
        let Event { id, payload, .. } = event;
        let first = parse(&payload.ready)?;
        self.fallback = payload.fallback.as_deref().map(parse).transpose()?;
        ready(&first, &id)?;
        Ok(Answer::Now(ProvideReply::Ok { value: () }))
    }

    fn offer_limits(
        &mut self,
        event: Event<OfferLimits>,
    ) -> Result<Answer<OfferLimitsReply>, String> {
        ready(&scripted(&sdk()?), &event.id)?;
        Ok(Answer::Now(OfferLimitsReply::Ok { value: () }))
    }

    fn offer_codex(&mut self, event: Event<OfferCodex>) -> Result<Answer<OfferCodexReply>, String> {
        ready(&fake_codex(&sdk()?), &event.id)?;
        Ok(Answer::Now(OfferCodexReply::Ok { value: () }))
    }

    fn provider_wanted(&mut self, event: Event<ProviderWanted>) -> Result<(), String> {
        let wanted = mozaic_reactor::query(&event.payload.strm, &StreamProvider {})?;
        if wanted != SECOND {
            return Ok(());
        }
        ready(&second(), &event.id)
    }

    fn session_failed(&mut self, event: Event<SessionFailed>) -> Result<(), String> {
        if event.payload.fallback {
            return Ok(());
        }
        match self.fallback.take() {
            Some(fallback) => ready(&fallback, &event.id),
            None => Ok(()),
        }
    }
}

impl Restarted for Provider {}
