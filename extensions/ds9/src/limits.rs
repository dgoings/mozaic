use std::rc::Rc;

use futures::channel::oneshot;
use futures::future::{self, Either};
use futures::pin_mut;
use mozaic_attention::{Action, Clear, Raise, Severity};
use serde_json::json;

use crate::moves::{self, limit_key, limit_title};
use crate::mozaic_ds9::{PACKAGE, Sandbox, Side};
use crate::reactor::pick;
use crate::reactor::{Shared, list, now_ms, refresh_state};

const ATTENTION: &str = mozaic_attention::PACKAGE;
const LONGEST_SLEEP_MS: i64 = 24 * 60 * 60_000;

pub fn arm(shared: &Rc<Shared>, found: &[(String, i64)], sandboxes: &[Sandbox]) {
    let gone: Vec<String> = shared
        .limits
        .borrow()
        .keys()
        .filter(|name| !found.iter().any(|(each, _)| each == *name))
        .cloned()
        .collect();
    for name in gone {
        shared.limits.borrow_mut().remove(&name);
        let in_cloud = sandboxes
            .iter()
            .any(|sandbox| sandbox.name == name && sandbox.side == Side::Cloud);
        if !in_cloud {
            mozaic_reactor::spawn(clear(name));
        }
    }
    for (name, at) in found {
        if shared
            .limits
            .borrow()
            .get(name)
            .is_some_and(|(was, _)| was == at)
        {
            continue;
        }
        let (stop, stopped) = oneshot::channel();
        shared.limits.borrow_mut().insert(name.clone(), (*at, stop));
        let stops_at = sandboxes
            .iter()
            .find(|sandbox| &sandbox.name == name && sandbox.side == Side::Cloud)
            .and_then(|sandbox| sandbox.stops_at.clone());
        mozaic_reactor::spawn(watch(
            Rc::clone(shared),
            name.clone(),
            *at,
            stops_at,
            stopped,
        ));
    }
}

pub async fn clear(name: String) {
    let clear = Clear {
        key: limit_key(&name),
    };
    drop(mozaic_reactor::request(ATTENTION, &clear).await);
}

async fn waited(ms: i64, stopped: &mut oneshot::Receiver<()>) -> bool {
    let until = now_ms() + ms;
    loop {
        let left = until - now_ms();
        if left <= 0 {
            return true;
        }
        let step = u32::try_from(left.min(LONGEST_SLEEP_MS)).unwrap_or(u32::MAX);
        let sleeping = mozaic_reactor::sleep(step);
        pin_mut!(sleeping);
        if let Either::Right(_) = future::select(sleeping, &mut *stopped).await {
            return false;
        }
    }
}

async fn warn(name: &str, at: Option<&str>) {
    let raise = Raise {
        key: limit_key(name),
        severity: Severity::Warn,
        title: limit_title(name, at),
        panel: None,
        workspace: None,
        actions: vec![Action {
            label: "Move to the laptop".to_owned(),
            strm: PACKAGE.to_owned(),
            request: format!("{PACKAGE}/move-from-row"),
            payload: json!({
                "name": name, "to": "laptop", "now": false, "backup": true, "asked": null
            })
            .to_string(),
        }],
    };
    drop(mozaic_reactor::request(ATTENTION, &raise).await);
}

async fn watch(
    shared: Rc<Shared>,
    name: String,
    at: i64,
    stops_at: Option<String>,
    mut stopped: oneshot::Receiver<()>,
) {
    let (warn_in, stop_in) = moves::limit_waits(at, now_ms());
    if let Some(warn_in) = warn_in {
        if !waited(warn_in, &mut stopped).await {
            return;
        }
        warn(&name, stops_at.as_deref()).await;
    }
    if !waited(stop_in, &mut stopped).await {
        return;
    }
    let network = crate::reactor::listed()
        .and_then(|sandboxes| pick(&sandboxes, &name).and_then(|sandbox| sandbox.network.clone()));
    if let Err(reason) = refresh_state(&shared, &name, &moves::stopped_file(network.as_deref())) {
        eprintln!("couldn't say {name} stopped at its time limit: {reason}");
    }
    list(Rc::clone(&shared)).await;
}
