use mozaic_agent::{
    Provider, ProviderChanged, ProviderReady, ProviderState, ProviderStatus, ProviderWanted,
    SessionMeta, Variable,
};
use mozaic_reactor::Restarted;
use mozaic_wit_json::Event;

use crate::mozaic_ds9::{CurrentOffer, Offer, Reactor, SandboxOffered, Settings};

const PROVIDERS: &str = mozaic_agent::PACKAGE;
const STREAM: &str = crate::mozaic_ds9::PACKAGE;
const PROVIDER: &str = "ds9";
const NAME: &str = "Claude";
const CARRIER: &str = "extensions/ds9/carrier/carrier.mjs";

#[derive(Default)]
pub struct Ds9;

fn carrier(settings: &Settings) -> Result<String, String> {
    if !settings.carrier.is_empty() {
        return Ok(settings.carrier.clone());
    }
    std::env::var("MOZAIC_SDK")
        .map(|sdk| format!("{sdk}/{CARRIER}"))
        .map_err(|_| "set the carrier's path in Settings, DS9".to_owned())
}

fn status(state: ProviderState, detail: Option<String>) -> ProviderChanged {
    ProviderChanged {
        status: ProviderStatus {
            provider: PROVIDER.to_owned(),
            name: NAME.to_owned(),
            state,
            detail,
        },
    }
}

fn provider(settings: &Settings, carrier: String) -> ProviderReady {
    let keys = |path: &[&str]| path.iter().map(|key| (*key).to_owned()).collect();
    let side = if settings.cloud { "cloud" } else { "local" };
    ProviderReady {
        provider: Provider {
            provider: PROVIDER.to_owned(),
            name: NAME.to_owned(),
            program: "node".to_owned(),
            args: vec![carrier, settings.sandbox.clone(), side.to_owned()],
            env: vec![Variable {
                name: "MOZAIC_DS9_TOOLS".to_owned(),
                value: settings.tools.clone(),
            }],
            agent_version: format!("in {}", settings.sandbox),
            adapter_version: None,
            adapter: None,
            meta: Some(SessionMeta {
                allowed_tools: keys(&["claudeCode", "options", "allowedTools"]),
                tool_response: keys(&["claudeCode", "toolResponse"]),
            }),
            sign_in: None,
            start_mode: None,
            fallback: false,
        },
    }
}

fn offered(settings: &Settings) -> bool {
    let offer = mozaic_reactor::query(STREAM, &CurrentOffer {})
        .ok()
        .flatten();
    offer.is_some_and(|Offer { sandbox, cloud }| {
        sandbox == settings.sandbox && cloud == settings.cloud
    })
}

impl Reactor for Ds9 {
    fn provider_wanted(&mut self, event: Event<ProviderWanted>) -> Result<(), String> {
        let settings = mozaic_reactor::settings::<Settings>()?;
        if settings.sandbox.is_empty() {
            let detail = "name a sandbox in Settings, DS9".to_owned();
            let unavailable = status(ProviderState::Unavailable, Some(detail));
            return mozaic_reactor::emit(PROVIDERS, &unavailable, Some(&event.id));
        }
        if offered(&settings) {
            return Ok(());
        }
        let ready = provider(&settings, carrier(&settings)?);
        let now = status(ProviderState::Ready, None);
        mozaic_reactor::emit(PROVIDERS, &now, Some(&event.id))?;
        mozaic_reactor::emit(PROVIDERS, &ready, Some(&event.id))?;
        let offered = SandboxOffered {
            sandbox: settings.sandbox,
            cloud: settings.cloud,
        };
        mozaic_reactor::emit(STREAM, &offered, Some(&event.id))
    }
}

impl Restarted for Ds9 {}
