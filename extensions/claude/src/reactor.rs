use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

use mozaic_agent::{
    Adapter as Installed, CurrentProvider, Provider, ProviderChanged, ProviderReady, ProviderState,
    ProviderStatus, ProviderStatuses, ProviderWanted, Providers, SessionFailed, SessionMeta,
    StreamProvider, Variable,
};
use mozaic_reactor::{Command, Process, Restarted};
use mozaic_wit_json::Event;
use serde_json::{Value, json};

use crate::keyed::{self, KEYED, Keyed, NO_KEY};
use crate::matching::{Adapter, Probe, SDK_DEPENDENCY, Version, adapters, newest_for, start_mode};
use crate::mozaic_claude::{AdapterInstalled, Reactor};

const PROVIDERS: &str = mozaic_agent::PACKAGE;
const STREAM: &str = crate::mozaic_claude::PACKAGE;
const PROVIDER: &str = "claude";
const NAME: &str = "Claude";
const SIGN_IN: &str = "Claude isn't signed in inside containers yet: run claude in this terminal, sign in, then ask again";
const ADAPTER_PACKAGE: &str = "@agentclientprotocol/claude-agent-acp";
const SDK_PACKAGE: &str = "@anthropic-ai/claude-agent-sdk";
const OLDEST_ADAPTER: &str = "0.24.0";
const OLDEST_SDK: &str = "0.2.6";
const ENTRY: &str = "node_modules/@agentclientprotocol/claude-agent-acp/dist/index.js";
const PROBE: &str = r#"claude=
IFS=:
for dir in $PATH; do
  case $dir in *cmux-cli-shims*) continue ;; esac
  if [ -x "$dir/claude" ]; then claude=$dir/claude; break; fi
done
unset IFS
printf 'home\t%s\n' "$HOME"
printf 'node\t%s\n' "$(command -v node)"
printf 'claude\t%s\n' "$claude"
if [ -n "$claude" ]; then printf 'version\t%s\n' "$("$claude" --version 2>/dev/null)"; fi
printf 'settings\t%s\n' "$(tr '\n' ' ' < "${CLAUDE_CONFIG_DIR:-$HOME/.claude}/settings.json" 2>/dev/null)"
"#;

#[derive(Clone)]
struct Prepared {
    node: String,
    adapter: Adapter,
    start_mode: Option<String>,
}

#[derive(Default)]
pub struct Claude {
    preparing: Rc<Cell<bool>>,
    falling_back: Rc<Cell<bool>>,
    prepared: Rc<RefCell<Option<Prepared>>>,
    keyed: Rc<RefCell<Keyed>>,
}

impl Reactor for Claude {
    fn provider_wanted(&mut self, event: Event<ProviderWanted>) -> Result<(), String> {
        if mozaic_reactor::query(&event.payload.strm, &StreamProvider {})
            .is_ok_and(|id| id == KEYED)
        {
            self.keyed.borrow_mut().wanted = Some(event.id.clone());
        }
        if self.preparing.replace(true) {
            return Ok(());
        }
        let (preparing, prepared, keyed) = (
            Rc::clone(&self.preparing),
            Rc::clone(&self.prepared),
            Rc::clone(&self.keyed),
        );
        if status().is_none_or(|(state, _)| state == ProviderState::Unavailable) {
            changed(ProviderState::Preparing, None, &event.id);
        }
        mozaic_reactor::spawn(async move {
            match prepare(&event.id).await {
                Ok((ready, made)) => {
                    *prepared.borrow_mut() = Some(made);
                    offer(&ready, &event.id);
                    with_key(&keyed, &ready.provider, &event.id).await;
                }
                Err(reason) => {
                    if keyed.borrow_mut().wanted.take().is_some() {
                        keyed_changed(ProviderState::Unavailable, Some(reason.clone()), &event.id);
                    }
                    unavailable(reason, &event.id);
                }
            }
            preparing.set(false);
        });
        Ok(())
    }

    fn session_failed(&mut self, event: Event<SessionFailed>) -> Result<(), String> {
        let failed = event.payload;
        if failed.provider == KEYED {
            if keyed::missing_key(&failed.reason) {
                keyed_changed(ProviderState::Unavailable, Some(NO_KEY.into()), &event.id);
            }
            return Ok(());
        }
        if failed.fallback || failed.provider != PROVIDER || self.falling_back.replace(true) {
            return Ok(());
        }
        let (falling_back, prepared) = (Rc::clone(&self.falling_back), Rc::clone(&self.prepared));
        mozaic_reactor::spawn(async move {
            let known = prepared.borrow().clone();
            let made = match known {
                Some(made) => Ok(made),
                None => prepare(&event.id).await.map(|(_, made)| made),
            };
            match made {
                Ok(made) => match fallback(&made, &event.id).await {
                    Ok(ready) => offer(&ready, &event.id),
                    Err(reason) => unavailable(reason, &event.id),
                },
                Err(reason) => unavailable(reason, &event.id),
            }
            falling_back.set(false);
        });
        Ok(())
    }
}

impl Restarted for Claude {}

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

fn keyed_changed(state: ProviderState, detail: Option<String>, cause: &str) {
    changed_as(KEYED, keyed::NAME, state, detail, cause);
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

async fn with_key(keyed: &Rc<RefCell<Keyed>>, plain: &Provider, cause: &str) {
    if !keyed.borrow_mut().due(Instant::now()) {
        return;
    }
    let found = match cache() {
        Ok(cache) => keyed::stored(&cache).await,
        Err(reason) => Err(reason),
    };
    let wanted = keyed.borrow_mut().wanted.take();
    match (found, wanted) {
        (Ok(true), Some(asked)) => offer_keyed(&keyed::keyed(plain), &asked),
        (Ok(true), None) => keyed_changed(ProviderState::Ready, None, cause),
        (Ok(false), _) => keyed_changed(ProviderState::Unavailable, Some(NO_KEY.into()), cause),
        (Err(reason), _) => keyed_changed(
            ProviderState::Unavailable,
            Some(format!("couldn't check the Keychain: {reason}")),
            cause,
        ),
    }
}

fn offer_keyed(provider: &Provider, cause: &str) {
    keyed_changed(ProviderState::Ready, None, cause);
    let latest = mozaic_reactor::query(PROVIDERS, &Providers {})
        .unwrap_or_default()
        .into_iter()
        .find(|offered| offered.provider == KEYED);
    if latest.as_ref() == Some(provider) {
        return;
    }
    let ready = ProviderReady {
        provider: provider.clone(),
    };
    if let Err(reason) = mozaic_reactor::emit(PROVIDERS, &ready, Some(cause)) {
        eprintln!("couldn't offer Claude with an API key: {reason}");
    }
}

fn offer(ready: &ProviderReady, cause: &str) {
    changed(ProviderState::Ready, None, cause);
    let current = mozaic_reactor::query(PROVIDERS, &CurrentProvider {})
        .ok()
        .flatten()
        .and_then(|provider| serde_json::to_value(provider).ok());
    if current == serde_json::to_value(&ready.provider).ok() {
        return;
    }
    if let Err(reason) = mozaic_reactor::emit(PROVIDERS, ready, Some(cause)) {
        eprintln!("couldn't offer Claude: {reason}");
    }
}

fn unavailable(reason: String, cause: &str) {
    changed(ProviderState::Unavailable, Some(reason), cause);
}

fn ready(
    node: String,
    args: Vec<String>,
    env: Vec<Variable>,
    agent_version: String,
    adapter: Adapter,
    start_mode: Option<String>,
    fallback: bool,
) -> ProviderReady {
    let keys = |path: &[&str]| path.iter().map(|key| (*key).to_owned()).collect();
    ProviderReady {
        provider: Provider {
            provider: PROVIDER.into(),
            name: NAME.into(),
            program: node,
            args,
            env,
            agent_version,
            adapter_version: Some(adapter.version.to_string()),
            adapter: Some(Installed {
                npm: ADAPTER_PACKAGE.into(),
                version: adapter.version.to_string(),
                entry: ENTRY.into(),
            }),
            meta: Some(SessionMeta {
                allowed_tools: keys(&["claudeCode", "options", "allowedTools"]),
                tool_response: keys(&["claudeCode", "toolResponse"]),
            }),
            sign_in: Some(SIGN_IN.into()),
            start_mode,
            fallback,
            folder: None,
            place: None,
        },
    }
}

fn cache() -> Result<String, String> {
    std::env::var("MOZAIC_EXTENSION_CACHE")
        .map_err(|_| "the daemon gave this extension no cache folder".to_owned())
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn adapter_dir(cache: &str, adapter: Adapter, bundled: bool) -> String {
    let suffix = if bundled { "-bundled" } else { "" };
    format!("{cache}/adapters/{}{suffix}", adapter.version)
}

fn entry(cache: &str, adapter: Adapter, bundled: bool) -> String {
    format!("{}/{ENTRY}", adapter_dir(cache, adapter, bundled))
}

async fn shell(script: &str, cwd: &str) -> Result<String, String> {
    let output = Process::run(&Command::new("/bin/sh", &["-c", script], cwd)).await;
    if output.succeeded() {
        return Ok(output.text());
    }
    let command = script.lines().next().unwrap_or_default();
    Err(format!(
        "`{command}` failed ({:?}): {}",
        output.code,
        output.tail(3)
    ))
}

fn remembered(cache: &str, claude: Version) -> Option<Adapter> {
    let matches: Value =
        serde_json::from_str(&std::fs::read_to_string(format!("{cache}/matches.json")).ok()?)
            .ok()?;
    let found = &matches[claude.to_string()];
    let adapter = Adapter {
        version: Version::parse(found["adapter"].as_str()?)?,
        claude: Version::parse(found["claude"].as_str()?)?,
    };
    Path::new(&entry(cache, adapter, false))
        .exists()
        .then_some(adapter)
}

fn remember(cache: &str, claude: Version, adapter: Adapter) {
    let path = format!("{cache}/matches.json");
    let mut matches: Value = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_else(|| json!({}));
    matches[claude.to_string()] = json!({
        "adapter": adapter.version.to_string(),
        "claude": adapter.claude.to_string(),
    });
    if let Err(error) = std::fs::write(&path, matches.to_string()) {
        eprintln!("couldn't remember Claude's adapter: {error}");
    }
}

async fn lookup(cache: &str, claude: Version) -> Result<Adapter, String> {
    let adapters_json = shell(
        &format!(
            "npm view '{ADAPTER_PACKAGE}@>={OLDEST_ADAPTER}' version '{SDK_DEPENDENCY}' --json"
        ),
        cache,
    )
    .await?;
    let sdks_json = shell(
        &format!("npm view '{SDK_PACKAGE}@>={OLDEST_SDK}' version claudeCodeVersion --json"),
        cache,
    )
    .await?;
    newest_for(&adapters(&adapters_json, &sdks_json)?, claude).ok_or_else(|| {
        format!("no claude-agent-acp release is built for Claude Code {claude} or older")
    })
}

async fn install(cache: &str, adapter: Adapter, bundled: bool, cause: &str) -> Result<(), String> {
    if Path::new(&entry(cache, adapter, bundled)).exists() {
        return Ok(());
    }
    let dir = adapter_dir(cache, adapter, bundled);
    std::fs::create_dir_all(&dir).map_err(|error| format!("creating {dir}: {error}"))?;
    std::fs::write(format!("{dir}/package.json"), r#"{"private":true}"#)
        .map_err(|error| format!("writing {dir}/package.json: {error}"))?;
    let omit = if bundled { "" } else { " --omit=optional" };
    shell(
        &format!(
            "npm install --silent --no-audit --no-fund{omit} --prefix {} '{ADAPTER_PACKAGE}@{}' 2>&1",
            quoted(&dir),
            adapter.version
        ),
        cache,
    )
    .await?;
    if !Path::new(&entry(cache, adapter, bundled)).exists() {
        return Err(format!(
            "installing {ADAPTER_PACKAGE}@{} left no {ENTRY}",
            adapter.version
        ));
    }
    let installed = AdapterInstalled {
        adapter: adapter.version.to_string(),
        claude: adapter.claude.to_string(),
        bundled,
    };
    mozaic_reactor::emit(STREAM, &installed, Some(cause))
}

async fn prepare(cause: &str) -> Result<(ProviderReady, Prepared), String> {
    let cache = cache()?;
    let probe = Probe::parse(&shell(PROBE, &cache).await?);
    let node = probe
        .node
        .clone()
        .ok_or("node isn't on your login shell's PATH")?;
    let claude = probe
        .claude
        .clone()
        .ok_or("claude isn't on your login shell's PATH")?;
    let version = probe
        .version
        .ok_or_else(|| format!("`{claude} --version` printed no version"))?;
    let adapter = match remembered(&cache, version) {
        Some(adapter) => adapter,
        None => {
            let adapter = lookup(&cache, version).await?;
            install(&cache, adapter, false, cause).await?;
            remember(&cache, version, adapter);
            adapter
        }
    };
    let start_mode = start_mode(adapter.version, probe.settings.as_deref());
    let ready = ready(
        node.clone(),
        vec![entry(&cache, adapter, false)],
        vec![Variable {
            name: "CLAUDE_CODE_EXECUTABLE".into(),
            value: claude,
        }],
        version.to_string(),
        adapter,
        start_mode.clone(),
        false,
    );
    Ok((
        ready,
        Prepared {
            node,
            adapter,
            start_mode,
        },
    ))
}

async fn fallback(prepared: &Prepared, cause: &str) -> Result<ProviderReady, String> {
    let cache = cache()?;
    install(&cache, prepared.adapter, true, cause).await?;
    Ok(ready(
        prepared.node.clone(),
        vec![entry(&cache, prepared.adapter, true)],
        Vec::new(),
        prepared.adapter.claude.to_string(),
        prepared.adapter,
        prepared.start_mode.clone(),
        true,
    ))
}
