use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures::future::{self, Either};
use futures::{StreamExt, pin_mut};
use mozaic_agent::{
    Adapter, Provider, ProviderChanged, ProviderReady, ProviderState, ProviderStatus,
    ProviderStatuses, ProviderWanted, Providers, SessionFailed, StreamProvider, Variable,
};
use mozaic_reactor::{Command, Output, Process, Restarted};
use mozaic_wit_json::Event;

use crate::keyed::{self, KEYED, NO_KEY, Recheck};
use crate::mozaic_codex::{AdapterInstalled, Reactor};

const PROVIDERS: &str = mozaic_agent::PACKAGE;
const STREAM: &str = crate::mozaic_codex::PACKAGE;
const PROVIDER: &str = "codex";
const NAME: &str = "Codex";
const ADAPTER_PACKAGE: &str = "@agentclientprotocol/codex-acp";
const ADAPTER_VERSION: &str = "2.13.0";
const ENTRY: &str = "node_modules/@agentclientprotocol/codex-acp/dist/index.js";
const BUNDLED: &str = "node_modules/@openai/codex/package.json";
const INSTALLED: &str = ".installed";
const SIGN_IN: &str = "Codex isn't signed in: run codex login in a terminal, then ask again";
const SIGN_IN_WITHOUT_CODEX: &str = "Codex isn't signed in: install the codex command with npm install -g @openai/codex, run codex login in a terminal, then ask again";
const FIRST_USE: &str = "sets itself up the first time a terminal uses it";
const SIGNED_OUT: &str = "authentication required";
const PROBE_LIMIT: Duration = Duration::from_secs(30);
const INSTALL_LIMIT: Duration = Duration::from_secs(300);
const RETRY_AFTER: Duration = Duration::from_secs(60);
const PROBE: &str = r#"printf 'node\t%s\n' "$(command -v node)"
printf 'codex\t%s\n' "$(command -v codex)"
"#;

#[derive(Debug, Default, PartialEq, Eq)]
struct Probe {
    node: Option<String>,
    codex: Option<String>,
}

impl Probe {
    fn parse(text: &str) -> Self {
        let mut probe = Probe::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('\t') else {
                continue;
            };
            let value = Some(value.trim().to_owned()).filter(|value| !value.is_empty());
            match key {
                "node" => probe.node = value,
                "codex" => probe.codex = value,
                _ => {}
            }
        }
        probe
    }
}

#[derive(Default)]
struct State {
    preparing: bool,
    prepared: Option<ProviderReady>,
    missing_codex: bool,
    failed: Option<(Instant, String)>,
    plain_wanted: Option<String>,
    keyed_wanted: Option<String>,
    recheck: Recheck,
    probing: bool,
}

impl State {
    fn wait(&mut self, wanted: &str, cause: &str) {
        let slot = if wanted == KEYED {
            &mut self.keyed_wanted
        } else {
            &mut self.plain_wanted
        };
        *slot = Some(cause.to_owned());
    }

    fn held_back(&self, now: Instant) -> Option<String> {
        self.failed
            .as_ref()
            .filter(|(at, _)| now.duration_since(*at) < RETRY_AFTER)
            .map(|(_, reason)| reason.clone())
    }
}

#[derive(Default)]
pub struct Codex {
    announced: bool,
    state: Rc<RefCell<State>>,
}

impl Reactor for Codex {
    fn provider_wanted(&mut self, event: Event<ProviderWanted>) -> Result<(), String> {
        if !self.announced {
            self.announced = true;
            if status().is_none() {
                changed(ProviderState::Ready, Some(FIRST_USE.into()), &event.id);
            }
        }
        let Ok(wanted) = mozaic_reactor::query(&event.payload.strm, &StreamProvider {}) else {
            return Ok(());
        };
        if wanted != KEYED {
            check_key(&self.state, &event.id);
        }
        if !answers(&wanted) {
            return Ok(());
        }
        let mut state = self.state.borrow_mut();
        if state.preparing {
            state.wait(&wanted, &event.id);
            return Ok(());
        }
        if let Some(ready) = state.prepared.clone().filter(installed) {
            drop(state);
            answer(&wanted, ready, event.id);
            return Ok(());
        }
        if let Some(reason) = state.held_back(Instant::now()) {
            drop(state);
            unavailable_as(&wanted, reason, &event.id);
            return Ok(());
        }
        state.preparing = true;
        state.wait(&wanted, &event.id);
        drop(state);
        if status().is_none_or(|(state, _)| state == ProviderState::Unavailable) {
            changed(ProviderState::Preparing, None, &event.id);
        }
        let state = Rc::clone(&self.state);
        mozaic_reactor::spawn(async move {
            let prepared = prepare(&event.id).await;
            let mut kept = state.borrow_mut();
            kept.preparing = false;
            let waiting = [
                (PROVIDER, kept.plain_wanted.take()),
                (KEYED, kept.keyed_wanted.take()),
            ];
            match prepared {
                Ok((ready, missing_codex)) => {
                    kept.prepared = Some(ready.clone());
                    kept.missing_codex = missing_codex;
                    kept.failed = None;
                    drop(kept);
                    for (id, asked) in waiting {
                        if let Some(asked) = asked {
                            answer(id, ready.clone(), asked);
                        }
                    }
                }
                Err(reason) => {
                    kept.failed = Some((Instant::now(), reason.clone()));
                    drop(kept);
                    for (id, asked) in waiting {
                        if let Some(asked) = asked {
                            unavailable_as(id, reason.clone(), &asked);
                        }
                    }
                }
            }
        });
        Ok(())
    }

    fn session_failed(&mut self, event: Event<SessionFailed>) -> Result<(), String> {
        if event.payload.provider == KEYED {
            if keyed::missing_key(&event.payload.reason) {
                unavailable_as(KEYED, NO_KEY.into(), &event.id);
            }
            return Ok(());
        }
        let missing_codex = self.state.borrow().missing_codex;
        if let Some(hint) = sign_in_after(&event.payload, missing_codex) {
            unavailable(hint.to_owned(), &event.id);
        }
        Ok(())
    }
}

impl Restarted for Codex {}

fn answers(wanted: &str) -> bool {
    wanted == PROVIDER || wanted == KEYED
}

fn answer(wanted: &str, ready: ProviderReady, cause: String) {
    if wanted == PROVIDER {
        offer(&ready, &cause);
        return;
    }
    mozaic_reactor::spawn(async move {
        match with_key(&ready).await {
            Ok(Some(keyed)) => offer(&keyed, &cause),
            Ok(None) => unavailable_as(KEYED, NO_KEY.into(), &cause),
            Err(reason) => unavailable_as(KEYED, reason, &cause),
        }
    });
}

async fn with_key(ready: &ProviderReady) -> Result<Option<ProviderReady>, String> {
    let cache = cache()?;
    if !keyed::stored(&cache)
        .await
        .map_err(|reason| format!("couldn't check the Keychain: {reason}"))?
    {
        return Ok(None);
    }
    let home = keyed_home(&cache, &ready.provider).await?;
    Ok(Some(ProviderReady {
        provider: keyed::keyed(&ready.provider, &home),
    }))
}

async fn keyed_home(cache: &str, plain: &Provider) -> Result<String, String> {
    let home = format!("{cache}/{}", keyed::HOME);
    let dir = plain
        .args
        .first()
        .and_then(|entry| entry.strip_suffix(ENTRY))
        .map(|dir| dir.trim_end_matches('/'))
        .ok_or("Codex's adapter isn't installed")?;
    std::fs::create_dir_all(&home).map_err(|error| format!("creating {home}: {error}"))?;
    let wrapper = format!("{home}/codex");
    let content = keyed::codex_wrapper(&plain.program, dir);
    if std::fs::read_to_string(&wrapper).ok().as_deref() != Some(content.as_str()) {
        std::fs::write(&wrapper, content).map_err(|error| format!("writing {wrapper}: {error}"))?;
    }
    shell(&keyed::home_script(&home), cache, PROBE_LIMIT).await?;
    Ok(home)
}

fn check_key(state: &Rc<RefCell<State>>, cause: &str) {
    {
        let mut kept = state.borrow_mut();
        if kept.probing || !kept.recheck.due(Instant::now()) {
            return;
        }
        kept.probing = true;
    }
    let (state, cause) = (Rc::clone(state), cause.to_owned());
    mozaic_reactor::spawn(async move {
        let found = match cache() {
            Ok(cache) => keyed::stored(&cache).await,
            Err(reason) => Err(reason),
        };
        state.borrow_mut().probing = false;
        match found {
            Ok(true) => changed_as(KEYED, keyed::NAME, ProviderState::Ready, None, &cause),
            Ok(false) => unavailable_as(KEYED, NO_KEY.into(), &cause),
            Err(reason) => unavailable_as(
                KEYED,
                format!("couldn't check the Keychain: {reason}"),
                &cause,
            ),
        }
    });
}

fn sign_in_after(failed: &SessionFailed, missing_codex: bool) -> Option<&'static str> {
    let signed_out =
        failed.provider == PROVIDER && failed.reason.to_lowercase().contains(SIGNED_OUT);
    signed_out.then_some(if missing_codex {
        SIGN_IN_WITHOUT_CODEX
    } else {
        SIGN_IN
    })
}

fn offered(node: &str, entry: &str, codex: &str) -> ProviderReady {
    ProviderReady {
        provider: Provider {
            provider: PROVIDER.into(),
            name: NAME.into(),
            program: node.into(),
            args: vec![entry.into()],
            env: vec![Variable {
                name: "NO_BROWSER".into(),
                value: "1".into(),
            }],
            agent_version: codex.into(),
            adapter_version: Some(ADAPTER_VERSION.into()),
            adapter: Some(Adapter {
                npm: ADAPTER_PACKAGE.into(),
                version: ADAPTER_VERSION.into(),
                entry: ENTRY.into(),
            }),
            meta: None,
            sign_in: Some(SIGN_IN.into()),
            start_mode: None,
            fallback: false,
            folder: None,
            place: None,
        },
    }
}

fn installed(ready: &ProviderReady) -> bool {
    ready
        .provider
        .args
        .first()
        .and_then(|entry| entry.strip_suffix(ENTRY))
        .is_some_and(|dir| Path::new(&format!("{dir}{INSTALLED}")).exists())
}

fn status() -> Option<(ProviderState, Option<String>)> {
    status_of(PROVIDER)
}

fn status_of(id: &str) -> Option<(ProviderState, Option<String>)> {
    mozaic_reactor::query(PROVIDERS, &ProviderStatuses {})
        .ok()?
        .into_iter()
        .find(|status| status.provider == id)
        .map(|status| (status.state, status.detail))
}

fn changed(state: ProviderState, detail: Option<String>, cause: &str) {
    changed_as(PROVIDER, NAME, state, detail, cause);
}

fn changed_as(id: &str, name: &str, state: ProviderState, detail: Option<String>, cause: &str) {
    if status_of(id) == Some((state, detail.clone())) {
        return;
    }
    let changed = ProviderChanged {
        status: ProviderStatus {
            provider: id.to_owned(),
            name: name.to_owned(),
            state,
            detail,
        },
    };
    if let Err(reason) = mozaic_reactor::emit(PROVIDERS, &changed, Some(cause)) {
        eprintln!("couldn't say how {name} is: {reason}");
    }
}

fn offer(ready: &ProviderReady, cause: &str) {
    let provider = &ready.provider;
    changed_as(
        &provider.provider,
        &provider.name,
        ProviderState::Ready,
        None,
        cause,
    );
    let latest = mozaic_reactor::query(PROVIDERS, &Providers {})
        .unwrap_or_default()
        .into_iter()
        .find(|offered| offered.provider == provider.provider);
    if latest.as_ref() == Some(provider) {
        return;
    }
    if let Err(reason) = mozaic_reactor::emit(PROVIDERS, ready, Some(cause)) {
        eprintln!("couldn't offer {}: {reason}", provider.name);
    }
}

fn unavailable(reason: String, cause: &str) {
    changed(ProviderState::Unavailable, Some(reason), cause);
}

fn unavailable_as(id: &str, reason: String, cause: &str) {
    let name = if id == KEYED { keyed::NAME } else { NAME };
    changed_as(id, name, ProviderState::Unavailable, Some(reason), cause);
}

fn cache() -> Result<String, String> {
    std::env::var("MOZAIC_EXTENSION_CACHE")
        .map_err(|_| "the daemon gave this extension no cache folder".to_owned())
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn adapter_dir(cache: &str) -> String {
    format!("{cache}/adapters/{ADAPTER_VERSION}")
}

fn bundled(dir: &str) -> String {
    std::fs::read_to_string(format!("{dir}/{BUNDLED}"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
        .and_then(|package| package["version"].as_str().map(str::to_owned))
        .unwrap_or_else(|| "unknown".to_owned())
}

async fn shell(script: &str, cwd: &str, limit: Duration) -> Result<String, String> {
    let process = Process::start(&Command::new("/bin/sh", &["-c", script], cwd));
    let finished = async {
        let lines = process.lines().collect().await;
        let code = process.exited().await;
        Output { code, lines }
    };
    let deadline = mozaic_reactor::sleep(u32::try_from(limit.as_millis()).unwrap_or(u32::MAX));
    pin_mut!(finished, deadline);
    let command = script.lines().next().unwrap_or_default();
    match future::select(finished, deadline).await {
        Either::Left((output, _)) if output.succeeded() => Ok(output.text()),
        Either::Left((output, _)) => Err(format!(
            "`{command}` failed ({:?}): {}",
            output.code,
            output.tail(3)
        )),
        Either::Right(_) => {
            process.kill();
            Err(format!(
                "`{command}` was stopped after {} seconds",
                limit.as_secs()
            ))
        }
    }
}

async fn install(cache: &str, dir: &str, cause: &str) -> Result<(), String> {
    let done = format!("{dir}/{INSTALLED}");
    if Path::new(&done).exists() {
        return Ok(());
    }
    std::fs::create_dir_all(dir).map_err(|error| format!("creating {dir}: {error}"))?;
    std::fs::write(format!("{dir}/package.json"), r#"{"private":true}"#)
        .map_err(|error| format!("writing {dir}/package.json: {error}"))?;
    shell(
        &format!(
            "npm install --silent --no-audit --no-fund --prefix {} '{ADAPTER_PACKAGE}@{ADAPTER_VERSION}' 2>&1",
            quoted(dir)
        ),
        cache,
        INSTALL_LIMIT,
    )
    .await?;
    if !Path::new(&format!("{dir}/{ENTRY}")).exists() {
        return Err(format!(
            "installing {ADAPTER_PACKAGE}@{ADAPTER_VERSION} left no {ENTRY}"
        ));
    }
    std::fs::write(&done, ADAPTER_VERSION).map_err(|error| format!("writing {done}: {error}"))?;
    let installed = AdapterInstalled {
        adapter: ADAPTER_VERSION.into(),
        codex: bundled(dir),
    };
    mozaic_reactor::emit(STREAM, &installed, Some(cause))
}

async fn prepare(cause: &str) -> Result<(ProviderReady, bool), String> {
    let cache = cache()?;
    let probe = Probe::parse(&shell(PROBE, &cache, PROBE_LIMIT).await?);
    let node = probe.node.ok_or("node isn't on your login shell's PATH")?;
    let dir = adapter_dir(&cache);
    install(&cache, &dir, cause).await?;
    let ready = offered(&node, &format!("{dir}/{ENTRY}"), &bundled(&dir));
    Ok((ready, probe.codex.is_none()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(provider: &str, reason: &str) -> SessionFailed {
        SessionFailed {
            provider: provider.into(),
            fallback: false,
            reason: reason.into(),
            name: Some("Codex".into()),
        }
    }

    #[test]
    fn the_offer_runs_the_pinned_adapter_with_node_and_no_claude_meta() {
        let ready = offered(
            "/opt/homebrew/bin/node",
            "/cache/adapters/2.13.0/node_modules/@agentclientprotocol/codex-acp/dist/index.js",
            "0.172.0",
        );
        let provider = ready.provider;
        assert_eq!(
            (
                provider.provider.as_str(),
                provider.name.as_str(),
                provider.program.as_str()
            ),
            ("codex", "Codex", "/opt/homebrew/bin/node")
        );
        assert_eq!(
            provider.args,
            ["/cache/adapters/2.13.0/node_modules/@agentclientprotocol/codex-acp/dist/index.js"]
        );
        assert_eq!(
            provider.adapter,
            Some(Adapter {
                npm: "@agentclientprotocol/codex-acp".into(),
                version: "2.13.0".into(),
                entry: "node_modules/@agentclientprotocol/codex-acp/dist/index.js".into(),
            })
        );
        assert_eq!(provider.agent_version, "0.172.0");
        assert_eq!(provider.meta, None);
        assert_eq!(provider.start_mode, None);
        assert_eq!((provider.folder, provider.place), (None, None));
        assert!(!provider.fallback);
        assert_eq!(
            provider.sign_in.as_deref(),
            Some("Codex isn't signed in: run codex login in a terminal, then ask again")
        );
    }

    #[test]
    fn the_offer_carries_nothing_in_its_environment_but_no_browser() {
        let ready = offered("node", "entry", "0.172.0");
        assert_eq!(
            ready.provider.env,
            [Variable {
                name: "NO_BROWSER".into(),
                value: "1".into(),
            }]
        );
    }

    #[test]
    fn codex_answers_only_a_terminal_whose_provider_is_codex() {
        assert!(answers("codex"));
        assert!(answers("codex-key"));
        assert!(!answers(""));
        assert!(!answers("claude"));
        assert!(!answers("codex-b"));
    }

    #[test]
    fn a_codex_session_refused_for_authentication_says_to_run_codex_login() {
        assert_eq!(
            sign_in_after(&failed("codex", "Authentication required"), false),
            Some("Codex isn't signed in: run codex login in a terminal, then ask again")
        );
        assert_eq!(
            sign_in_after(&failed("codex", "Authentication required"), true),
            Some(
                "Codex isn't signed in: install the codex command with npm install -g @openai/codex, run codex login in a terminal, then ask again"
            )
        );
        assert_eq!(sign_in_after(&failed("codex", "overloaded"), true), None);
        assert_eq!(
            sign_in_after(&failed("claude", "Authentication required"), true),
            None
        );
    }

    #[test]
    fn the_probe_reads_node_and_says_whether_codex_is_installed() {
        assert_eq!(
            Probe::parse("node\t/opt/homebrew/bin/node\ncodex\t\n"),
            Probe {
                node: Some("/opt/homebrew/bin/node".into()),
                codex: None,
            }
        );
    }

    #[test]
    fn a_failed_preparation_holds_back_the_next_for_a_minute() {
        let at = Instant::now();
        let state = State {
            failed: Some((at, "npm failed".into())),
            ..State::default()
        };
        assert_eq!(
            state.held_back(at + Duration::from_secs(5)),
            Some("npm failed".into())
        );
        assert_eq!(state.held_back(at + RETRY_AFTER), None);
    }
}
