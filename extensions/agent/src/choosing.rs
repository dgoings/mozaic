use std::collections::{HashMap, VecDeque};

use crate::mozaic_agent::{Provider, ProviderPick};

const ASKED: usize = 32;
const AUTOMATIC: &str = "Automatic";

#[derive(Default)]
pub struct Offers {
    offered: HashMap<String, Provider>,
    automatic: Option<String>,
    logged: Option<String>,
    asked: VecDeque<(String, String)>,
}

pub fn wanted(open: Option<&str>, chosen: &str, setting: &str) -> String {
    open.or_else(|| (!chosen.is_empty()).then_some(chosen))
        .unwrap_or(setting)
        .to_owned()
}

pub fn provider_for(
    open: Option<&str>,
    chosen: &str,
    setting: &str,
    offers: &Offers,
) -> Option<Provider> {
    offers.get(&wanted(open, chosen, setting))
}

pub fn session_cwd(provider: &Provider, terminal: &str) -> String {
    provider
        .folder
        .clone()
        .unwrap_or_else(|| terminal.to_owned())
}

impl Offers {
    pub fn get(&self, id: &str) -> Option<Provider> {
        let id = if id.is_empty() {
            self.automatic.as_deref()?
        } else {
            id
        };
        self.offered.get(id).cloned()
    }

    pub fn name(&self, id: &str) -> String {
        self.get(id).map_or_else(
            || {
                if id.is_empty() {
                    AUTOMATIC.to_owned()
                } else {
                    id.to_owned()
                }
            },
            |provider| provider.name,
        )
    }

    pub fn listing(&self) -> (Vec<ProviderPick>, Option<String>) {
        let mut picks: Vec<ProviderPick> = self
            .offered
            .values()
            .map(|provider| ProviderPick {
                provider: provider.provider.clone(),
                name: provider.name.clone(),
                place: provider.place.clone(),
            })
            .collect();
        picks.sort_by(|a, b| a.provider.cmp(&b.provider));
        (picks, self.automatic.clone())
    }

    pub fn seed(
        &mut self,
        providers: Vec<Provider>,
        logged: Option<String>,
        current: Option<String>,
    ) {
        for provider in providers {
            self.offered
                .entry(provider.provider.clone())
                .or_insert(provider);
        }
        self.logged.clone_from(&logged);
        if self.automatic.is_some() {
            return;
        }
        self.automatic = logged
            .or(current)
            .filter(|automatic| self.offered.contains_key(automatic))
            .or_else(|| {
                (self.offered.len() == 1)
                    .then(|| self.offered.keys().next().cloned())
                    .flatten()
            });
    }

    pub fn asked(&mut self, want: String, wanted: String) {
        if self.asked.len() == ASKED {
            self.asked.pop_front();
        }
        self.asked.push_back((want, wanted));
    }

    pub fn offer(&mut self, provider: Provider, caused_by: Option<&str>) {
        let asker = caused_by.and_then(|cause| {
            self.asked
                .iter()
                .find(|(want, _)| want == cause)
                .map(|(_, wanted)| wanted.as_str())
        });
        if asker != Some(provider.provider.as_str()) {
            self.automatic = Some(provider.provider.clone());
        }
        self.offered.insert(provider.provider.clone(), provider);
    }

    pub fn unlogged(&mut self) -> Option<String> {
        if self.automatic == self.logged {
            return None;
        }
        self.logged.clone_from(&self.automatic);
        self.automatic.clone()
    }

    pub fn switches(&self, current: &str, wanted: &str) -> bool {
        let next = if wanted.is_empty() {
            self.automatic.as_deref()
        } else {
            Some(wanted)
        };
        next.is_some_and(|next| next != current)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(provider: &str) -> Provider {
        Provider {
            provider: provider.to_owned(),
            name: provider.to_uppercase(),
            program: "node".to_owned(),
            args: Vec::new(),
            env: Vec::new(),
            agent_version: "1".to_owned(),
            adapter_version: None,
            adapter: None,
            meta: None,
            sign_in: None,
            start_mode: None,
            fallback: false,
            folder: None,
            place: None,
        }
    }

    fn both() -> Offers {
        let mut offers = Offers::default();
        offers.offer(offered("claude"), None);
        offers.offer(offered("codex"), None);
        offers
    }

    fn picked(open: Option<&str>, chosen: &str, setting: &str, offers: &Offers) -> Option<String> {
        provider_for(open, chosen, setting, offers).map(|provider| provider.provider)
    }

    #[test]
    fn an_open_session_keeps_the_provider_that_started_it_whatever_was_chosen_since() {
        let offers = both();
        assert_eq!(
            picked(Some("claude"), "codex", "codex", &offers).as_deref(),
            Some("claude")
        );
    }

    #[test]
    fn a_terminals_choice_comes_before_the_setting() {
        let offers = both();
        assert_eq!(
            picked(None, "claude", "codex", &offers).as_deref(),
            Some("claude")
        );
    }

    #[test]
    fn with_no_choice_the_setting_picks_by_id() {
        let offers = both();
        assert_eq!(
            picked(None, "", "claude", &offers).as_deref(),
            Some("claude")
        );
        assert_eq!(picked(None, "", "gemini", &offers), None);
    }

    #[test]
    fn automatic_takes_the_provider_offered_last() {
        let offers = both();
        assert_eq!(picked(None, "", "", &offers).as_deref(), Some("codex"));
        assert_eq!(wanted(None, "", ""), "");
    }

    #[test]
    fn an_offer_made_for_a_terminal_that_named_it_leaves_automatic_alone() {
        let mut offers = Offers::default();
        offers.asked("want-1".into(), "codex".into());
        offers.asked("want-2".into(), String::new());
        offers.offer(offered("claude"), Some("want-2"));
        offers.offer(offered("codex"), Some("want-1"));
        offers.offer(offered("claude"), Some("want-1"));
        assert_eq!(picked(None, "", "", &offers).as_deref(), Some("claude"));
        assert_eq!(picked(None, "codex", "", &offers).as_deref(), Some("codex"));
    }

    #[test]
    fn the_listing_names_each_offered_provider_by_id_and_says_what_automatic_picks() {
        let mut offers = Offers::default();
        assert_eq!(offers.listing(), (Vec::new(), None));
        offers.offer(
            Provider {
                place: Some("sandbox".to_owned()),
                ..offered("codex")
            },
            None,
        );
        offers.offer(offered("claude"), Some("nobody"));
        let (picks, automatic) = offers.listing();
        let seen: Vec<(&str, &str, Option<&str>)> = picks
            .iter()
            .map(|pick| {
                (
                    pick.provider.as_str(),
                    pick.name.as_str(),
                    pick.place.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            seen,
            [
                ("claude", "CLAUDE", None),
                ("codex", "CODEX", Some("sandbox"))
            ]
        );
        assert_eq!(automatic.as_deref(), Some("claude"));
    }

    #[test]
    fn a_choice_no_one_offered_yet_waits_and_is_named_by_its_id() {
        let offers = both();
        assert_eq!(picked(None, "ds9/box", "", &offers), None);
        assert_eq!(offers.name("ds9/box"), "ds9/box");
        assert_eq!(offers.name("claude"), "CLAUDE");
        assert_eq!(Offers::default().name(""), "Automatic");
    }

    #[test]
    fn offers_read_back_after_a_restart_fill_in_and_one_alone_is_automatic() {
        let mut offers = Offers::default();
        offers.seed(vec![offered("claude")], None, None);
        assert_eq!(picked(None, "", "", &offers).as_deref(), Some("claude"));
        let mut several = Offers::default();
        several.seed(vec![offered("claude"), offered("codex")], None, None);
        assert_eq!(picked(None, "", "", &several), None);
        assert_eq!(
            picked(None, "codex", "", &several).as_deref(),
            Some("codex")
        );
    }

    #[test]
    fn after_a_restart_with_several_offered_automatic_takes_the_one_offered_last() {
        let mut offers = Offers::default();
        offers.seed(
            vec![offered("claude"), offered("codex")],
            None,
            Some("claude".into()),
        );
        assert_eq!(picked(None, "", "", &offers).as_deref(), Some("claude"));
        let mut unknown = Offers::default();
        unknown.seed(
            vec![offered("claude"), offered("codex")],
            None,
            Some("gone".into()),
        );
        assert_eq!(picked(None, "", "", &unknown), None);
    }

    #[test]
    fn after_a_restart_automatic_takes_the_logged_pick_not_an_offer_made_for_a_terminal_that_named_it()
     {
        let mut offers = Offers::default();
        offers.seed(
            vec![offered("claude"), offered("codex")],
            Some("claude".into()),
            Some("codex".into()),
        );
        assert_eq!(picked(None, "", "", &offers).as_deref(), Some("claude"));
        assert_eq!(offers.unlogged(), None);
    }

    #[test]
    fn the_automatic_pick_is_logged_once_each_time_it_changes() {
        let mut offers = Offers::default();
        offers.seed(vec![offered("claude")], None, Some("claude".into()));
        assert_eq!(offers.unlogged().as_deref(), Some("claude"));
        offers.asked("want-1".into(), "codex".into());
        offers.offer(offered("codex"), Some("want-1"));
        offers.offer(offered("claude"), None);
        assert_eq!(offers.unlogged(), None);
        offers.offer(offered("codex"), None);
        assert_eq!(offers.unlogged().as_deref(), Some("codex"));
    }

    #[test]
    fn a_provider_that_names_a_folder_works_there_and_any_other_in_the_terminals() {
        let mut remote = offered("remote");
        remote.folder = Some("/sandbox/repo".to_owned());
        assert_eq!(session_cwd(&remote, "/Users/a/repo"), "/sandbox/repo");
        assert_eq!(
            session_cwd(&offered("claude"), "/Users/a/repo"),
            "/Users/a/repo"
        );
    }

    #[test]
    fn only_the_latest_asks_are_kept() {
        let mut offers = Offers::default();
        offers.asked("first".into(), "codex".into());
        for want in 0..ASKED {
            offers.asked(format!("want-{want}"), String::new());
        }
        assert_eq!(offers.asked.len(), ASKED);
        offers.offer(offered("codex"), Some("first"));
        assert_eq!(picked(None, "", "", &offers).as_deref(), Some("codex"));
    }

    #[test]
    fn a_session_switches_only_when_the_choice_resolves_to_another_provider() {
        let offers = both();
        assert!(offers.switches("claude", "codex"));
        assert!(!offers.switches("codex", "codex"));
        assert!(!offers.switches("codex", ""));
        assert!(offers.switches("claude", ""));
        assert!(!Offers::default().switches("claude", ""));
    }
}
