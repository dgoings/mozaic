use mozaic_catalog::Extension;

use crate::mozaic_control::ActionsKnown;

const AGENT: &str = mozaic_agent::PACKAGE;
const DS9: &str = "mozaic:ds9";

fn offers(installed: &[Extension], pkg: &str, request: &str) -> bool {
    installed.iter().any(|extension| {
        extension.pkg == pkg && extension.requests.iter().any(|each| each.name == request)
    })
}

pub fn known(installed: &[Extension]) -> ActionsKnown {
    ActionsKnown {
        stop: offers(installed, AGENT, "stop-session"),
        resume: offers(installed, AGENT, "resume-wanted"),
        end: offers(installed, AGENT, "end-session"),
        r#move: offers(installed, DS9, "move-sandbox"),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn offering(pkg: &str, requests: &[&str]) -> Extension {
        let requests: Vec<_> = requests
            .iter()
            .map(|name| json!({"name": name, "doc": null}))
            .collect();
        serde_json::from_value(json!({
            "pkg": pkg, "version": "0.1.0", "description": null, "source": "shipped",
            "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [],
            "requests": requests, "queries": [], "hears": [], "settings": false,
            "apps": [], "scratches": [], "tools": [], "uses": [], "icon": null, "color": null
        }))
        .unwrap()
    }

    #[test]
    fn a_button_is_known_only_when_the_extension_behind_it_offers_the_request() {
        let agent = offering(AGENT, &["stop-session", "end-session"]);
        let known = known(std::slice::from_ref(&agent));
        assert_eq!(
            (known.stop, known.resume, known.end, known.r#move),
            (true, false, true, false)
        );
        let other = offering("mozaic:other", &["move-sandbox", "resume-wanted"]);
        assert!(!super::known(&[agent.clone(), other]).r#move);
        let ds9 = offering(DS9, &["move-sandbox"]);
        assert!(super::known(&[agent, ds9]).r#move);
    }
}
