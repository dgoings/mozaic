use crate::mozaic_catalog::{
    AboutRead, AboutReply, ChangedFile, Checkout, CheckoutNoted, CoreChangesNoted, Extension,
    ExtensionsLoaded, Fold, InstalledReply, NoteProgress, Offered, Outcome, Preview, PreviewNoted,
    Progress, ProgressDropped, ProgressNoted, SectionReply, Shown, ShowsRead, Source, Store,
    StoreAboutRead, StoresFetched, Template, TemplatesFound, Upcasters, Upstream, Used, v0_1_0,
    v0_2_0, v0_3_0, v0_4_0, v0_5_0, v0_6_0,
};
use mozaic_ui::Here;
use mozaic_wit_json::Event;
use serde::{Deserialize, Serialize};

use crate::page;
use crate::store_page;

const KEPT_ABOUTS: usize = 20;

const DEVTOOLS: &str = "mozaic:devtools";

#[derive(Default, Serialize, Deserialize)]
pub struct Catalog {
    extensions: Vec<Extension>,
    shown: Option<String>,
    #[serde(default)]
    progress: Vec<Progress>,
    #[serde(default)]
    templates: Vec<Template>,
    #[serde(default)]
    preview: Option<Preview>,
    #[serde(default)]
    checkout: Option<Checkout>,
    #[serde(default)]
    core_changes: Option<String>,
    #[serde(default)]
    abouts: Vec<AboutRead>,
    #[serde(default)]
    shows: Vec<ShowsRead>,
    #[serde(default)]
    stores: Vec<Store>,
    #[serde(default)]
    fetched: Option<String>,
    #[serde(default)]
    store_abouts: Vec<StoreAboutRead>,
}

impl Fold for Catalog {
    fn extensions_loaded(&mut self, event: Event<ExtensionsLoaded>) -> Result<(), String> {
        self.extensions = event.payload.extensions;
        Ok(())
    }

    fn shown(&mut self, event: Event<Shown>) -> Result<(), String> {
        self.shown = event.payload.pkg;
        Ok(())
    }

    fn progress_noted(&mut self, event: Event<ProgressNoted>) -> Result<(), String> {
        let progress = event.payload.progress;
        self.progress.retain(|each| each.folder != progress.folder);
        self.progress.push(progress);
        Ok(())
    }

    fn progress_dropped(&mut self, event: Event<ProgressDropped>) -> Result<(), String> {
        let folder = event.payload.folder;
        self.progress.retain(|each| each.folder != folder);
        Ok(())
    }

    fn preview_noted(&mut self, event: Event<PreviewNoted>) -> Result<(), String> {
        self.preview = Some(event.payload.preview);
        Ok(())
    }

    fn checkout_noted(&mut self, event: Event<CheckoutNoted>) -> Result<(), String> {
        self.checkout = event.payload.checkout;
        Ok(())
    }

    fn core_changes_noted(&mut self, event: Event<CoreChangesNoted>) -> Result<(), String> {
        self.core_changes = event.payload.checkout;
        Ok(())
    }

    fn templates_found(&mut self, event: Event<TemplatesFound>) -> Result<(), String> {
        self.templates = event.payload.templates;
        Ok(())
    }

    fn about_read(&mut self, event: Event<AboutRead>) -> Result<(), String> {
        let about = event.payload;
        self.abouts.retain(|each| each.pkg != about.pkg);
        self.abouts.push(about);
        Ok(())
    }

    fn shows_read(&mut self, event: Event<ShowsRead>) -> Result<(), String> {
        let shows = event.payload;
        self.shows.retain(|each| each.pkg != shows.pkg);
        self.shows.push(shows);
        Ok(())
    }

    fn stores_fetched(&mut self, event: Event<StoresFetched>) -> Result<(), String> {
        let StoresFetched { stores, fetched } = event.payload;
        self.stores = crate::store::settled(&self.stores, stores);
        self.fetched = Some(fetched);
        Ok(())
    }

    fn store_about_read(&mut self, event: Event<StoreAboutRead>) -> Result<(), String> {
        let about = event.payload;
        self.store_abouts.retain(|each| each.link != about.link);
        self.store_abouts.push(about);
        let surplus = self.store_abouts.len().saturating_sub(KEPT_ABOUTS);
        self.store_abouts.drain(..surplus);
        Ok(())
    }

    fn installed(&self) -> InstalledReply {
        self.extensions.clone()
    }

    fn about(&self, name: String) -> AboutReply {
        let wanted = name.trim();
        self.extensions
            .iter()
            .find(|extension| {
                extension.pkg == wanted || extension.pkg.rsplit(':').next() == Some(wanted)
            })
            .cloned()
    }

    fn section(&self, here: Here) -> SectionReply {
        let customizable = self
            .extensions
            .iter()
            .any(|extension| extension.pkg == DEVTOOLS);
        let known = page::Known {
            extensions: &self.extensions,
            progress: &self.progress,
            templates: &self.templates,
            preview: self.preview.as_ref(),
            checkout: self.checkout.as_ref(),
            core_changes: self.core_changes.as_deref(),
            abouts: &self.abouts,
            shows: &self.shows,
            store: store_page::Known {
                stores: &self.stores,
                fetched: self.fetched.as_deref(),
                abouts: &self.store_abouts,
                customizable,
            },
            customizable,
        };
        let shown = page::shown(self.shown.as_deref(), &self.extensions, customizable);
        page::section(&known, shown, here.chosen.as_deref())
    }
}

impl Upcasters for Catalog {
    fn extensions_loaded_0_1_0(old: v0_1_0::ExtensionsLoaded) -> v0_2_0::ExtensionsLoaded {
        v0_2_0::ExtensionsLoaded {
            extensions: old
                .extensions
                .into_iter()
                .map(|old| v0_2_0::Extension {
                    id: old.id,
                    pkg: old.pkg,
                    version: old.version,
                    description: None,
                    source: v0_2_0::Source::Shipped,
                    replaces_shipped: false,
                    folder: String::new(),
                    reactor: false,
                    facts: Vec::new(),
                    requests: Vec::new(),
                    queries: Vec::new(),
                    hears: Vec::new(),
                    settings: old.settings,
                    apps: old.apps,
                    scratches: Vec::new(),
                    tools: Vec::new(),
                })
                .collect(),
        }
    }

    fn extensions_loaded_0_2_0(old: v0_2_0::ExtensionsLoaded) -> v0_3_0::ExtensionsLoaded {
        v0_3_0::ExtensionsLoaded {
            extensions: old
                .extensions
                .into_iter()
                .map(|old| v0_3_0::Extension {
                    id: old.id,
                    pkg: old.pkg,
                    version: old.version,
                    description: old.description,
                    source: match old.source {
                        v0_2_0::Source::Shipped => v0_3_0::Source::Shipped,
                        v0_2_0::Source::Yours => v0_3_0::Source::Yours,
                        v0_2_0::Source::Linked => v0_3_0::Source::Linked,
                    },
                    replaces_shipped: old.replaces_shipped,
                    folder: old.folder,
                    reactor: old.reactor,
                    facts: old.facts.into_iter().map(offered).collect(),
                    requests: old.requests.into_iter().map(offered).collect(),
                    queries: old.queries.into_iter().map(offered).collect(),
                    hears: old.hears,
                    settings: old.settings,
                    apps: old.apps,
                    scratches: Vec::new(),
                    tools: old.tools,
                })
                .collect(),
        }
    }

    fn extensions_loaded_0_3_0(old: v0_3_0::ExtensionsLoaded) -> v0_4_0::ExtensionsLoaded {
        v0_4_0::ExtensionsLoaded {
            extensions: old
                .extensions
                .into_iter()
                .map(|old| v0_4_0::Extension {
                    id: old.id,
                    pkg: old.pkg,
                    version: old.version,
                    description: old.description,
                    source: match old.source {
                        v0_3_0::Source::Shipped => v0_4_0::Source::Shipped,
                        v0_3_0::Source::Yours => v0_4_0::Source::Yours,
                        v0_3_0::Source::Linked => v0_4_0::Source::Linked,
                    },
                    replaces_shipped: old.replaces_shipped,
                    folder: old.folder,
                    reactor: old.reactor,
                    facts: old.facts.into_iter().map(offered_0_4_0).collect(),
                    requests: old.requests.into_iter().map(offered_0_4_0).collect(),
                    queries: old.queries.into_iter().map(offered_0_4_0).collect(),
                    hears: old.hears,
                    settings: old.settings,
                    apps: old.apps,
                    scratches: old.scratches,
                    tools: old.tools,
                    uses: Vec::new(),
                })
                .collect(),
        }
    }

    fn extensions_loaded_0_4_0(old: v0_4_0::ExtensionsLoaded) -> v0_5_0::ExtensionsLoaded {
        v0_5_0::ExtensionsLoaded {
            extensions: old
                .extensions
                .into_iter()
                .map(|old| v0_5_0::Extension {
                    pkg: old.pkg,
                    version: old.version,
                    description: old.description,
                    source: match old.source {
                        v0_4_0::Source::Shipped => v0_5_0::Source::Shipped,
                        v0_4_0::Source::Yours => v0_5_0::Source::Yours,
                        v0_4_0::Source::Linked => v0_5_0::Source::Linked,
                    },
                    replaces_shipped: old.replaces_shipped,
                    folder: old.folder,
                    reactor: old.reactor,
                    facts: old.facts.into_iter().map(offered_0_5_0).collect(),
                    requests: old.requests.into_iter().map(offered_0_5_0).collect(),
                    queries: old.queries.into_iter().map(offered_0_5_0).collect(),
                    hears: old.hears,
                    settings: old.settings,
                    apps: old.apps,
                    scratches: old.scratches,
                    tools: old.tools,
                    uses: old
                        .uses
                        .into_iter()
                        .map(|used| v0_5_0::Used {
                            pkg: used.pkg,
                            optional: used.optional,
                            installed: used.installed,
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    fn extensions_loaded_0_5_0(old: v0_5_0::ExtensionsLoaded) -> ExtensionsLoaded {
        ExtensionsLoaded {
            extensions: old
                .extensions
                .into_iter()
                .map(|old| Extension {
                    pkg: old.pkg,
                    version: old.version,
                    description: old.description,
                    source: match old.source {
                        v0_5_0::Source::Shipped => Source::Shipped,
                        v0_5_0::Source::Yours => Source::Yours,
                        v0_5_0::Source::Linked => Source::Linked,
                    },
                    replaces_shipped: old.replaces_shipped,
                    folder: old.folder,
                    reactor: old.reactor,
                    facts: old.facts.into_iter().map(current).collect(),
                    requests: old.requests.into_iter().map(current).collect(),
                    queries: old.queries.into_iter().map(current).collect(),
                    hears: old.hears,
                    settings: old.settings,
                    apps: old.apps,
                    scratches: old.scratches,
                    tools: old.tools,
                    uses: old
                        .uses
                        .into_iter()
                        .map(|used| Used {
                            pkg: used.pkg,
                            optional: used.optional,
                            installed: used.installed,
                        })
                        .collect(),
                    icon: None,
                    color: None,
                })
                .collect(),
        }
    }

    fn note_progress_0_6_0(old: v0_6_0::NoteProgress) -> NoteProgress {
        NoteProgress {
            progress: progress_0_6_0(old.progress),
        }
    }

    fn progress_noted_0_6_0(old: v0_6_0::ProgressNoted) -> ProgressNoted {
        ProgressNoted {
            progress: progress_0_6_0(old.progress),
        }
    }
}

fn outcome_0_7_0(old: v0_6_0::Outcome) -> Outcome {
    Outcome {
        ok: old.ok,
        said: old.said,
        output: old.output,
    }
}

fn changed_files_0_7_0(old: Vec<v0_6_0::ChangedFile>) -> Vec<ChangedFile> {
    old.into_iter()
        .map(|file| ChangedFile {
            path: file.path,
            patch: file.patch,
            added: file.added,
            removed: file.removed,
        })
        .collect()
}

fn progress_0_6_0(old: v0_6_0::Progress) -> Progress {
    Progress {
        folder: old.folder,
        building: old.building,
        built: old.built.map(outcome_0_7_0),
        tested: old.tested.map(outcome_0_7_0),
        changes: old.changes.map(changed_files_0_7_0),
        newer: old.newer.map(changed_files_0_7_0),
        upstream: old.upstream.map(|upstream| Upstream {
            url: upstream.url,
            said: upstream.said,
        }),
        kept: None,
    }
}

fn current(old: v0_5_0::Offered) -> Offered {
    Offered {
        name: old.name,
        doc: old.doc,
    }
}

fn offered_0_5_0(old: v0_4_0::Offered) -> v0_5_0::Offered {
    v0_5_0::Offered {
        name: old.name,
        doc: old.doc,
    }
}

fn offered_0_4_0(old: v0_3_0::Offered) -> v0_4_0::Offered {
    v0_4_0::Offered {
        name: old.name,
        doc: old.doc,
    }
}

fn offered(old: v0_2_0::Offered) -> v0_3_0::Offered {
    v0_3_0::Offered {
        name: old.name,
        doc: old.doc,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    use mozaic_fold::testing::Folded;

    fn folded() -> Folded<Catalog> {
        mozaic_fold::folded!(Catalog, crate::mozaic_catalog)
    }

    fn loaded(pkg: &str) -> Value {
        json!({"pkg": pkg, "version": "0.2.0", "description": "Does a thing.", "source": "shipped", "replacesShipped": false, "folder": "/x", "reactor": true, "facts": [{"name": "seen", "doc": null}], "requests": [], "queries": [], "hears": [], "settings": false, "apps": [], "scratches": [], "tools": [], "uses": []})
    }

    #[test]
    fn the_catalog_holds_the_extensions_last_loaded_in_either_shape() {
        let mut folded = folded();
        let old = |pkg: &str| json!({"id": "dev.x", "pkg": pkg, "version": "0.1.0", "facts": 1, "requests": 0, "queries": 1, "settings": false, "apps": []});
        folded.fold_at(
            "extensions-loaded",
            "0.1.0",
            json!({"extensions": [old("mozaic:terminal"), old("mozaic:agent")]}),
        );
        assert_eq!(folded.state.installed().len(), 2);
        folded.fold(
            "extensions-loaded",
            json!({"extensions": [loaded("mozaic:terminal")]}),
        );
        let installed: Vec<String> = folded
            .state
            .installed()
            .into_iter()
            .map(|extension| extension.pkg)
            .collect();
        assert_eq!(installed, ["mozaic:terminal"]);
        let mut before_uses = loaded("mozaic:git");
        before_uses.as_object_mut().unwrap().remove("uses");
        before_uses["id"] = json!("dev.mozaic.git");
        folded.fold_at(
            "extensions-loaded",
            "0.3.0",
            json!({"extensions": [before_uses]}),
        );
        assert!(folded.state.installed()[0].uses.is_empty());
        let mut named_twice = loaded("mozaic:git");
        named_twice["id"] = json!("dev.mozaic.git");
        folded.fold_at(
            "extensions-loaded",
            "0.4.0",
            json!({"extensions": [named_twice]}),
        );
        assert_eq!(folded.state.installed()[0].pkg, "mozaic:git");
        folded.fold_at(
            "extensions-loaded",
            "0.5.0",
            json!({"extensions": [loaded("mozaic:web")]}),
        );
        let web = &folded.state.installed()[0];
        assert_eq!(
            (web.pkg.as_str(), &web.icon, &web.color),
            ("mozaic:web", &None, &None)
        );
    }

    #[test]
    fn claude_asks_about_an_extension_by_its_package_or_its_name() {
        let mut folded = folded();
        folded.fold(
            "extensions-loaded",
            json!({"extensions": [loaded("mozaic:git"), loaded("acme:slots")]}),
        );
        assert_eq!(
            folded.ask("about", json!({"name": "git"}))["pkg"],
            "mozaic:git"
        );
        assert_eq!(
            folded.ask("about", json!({"name": " acme:slots "}))["pkg"],
            "acme:slots"
        );
        assert_eq!(
            folded.ask("about", json!({"name": "slots"}))["pkg"],
            "acme:slots"
        );
        assert_eq!(
            folded.ask("about", json!({"name": "mozaic:gone"})),
            Value::Null
        );
    }

    #[test]
    fn the_store_view_lists_what_was_fetched_and_keeps_a_stores_list_when_it_cannot_be_read() {
        let mut folded = folded();
        folded.fold(
            "extensions-loaded",
            json!({"extensions": [loaded("mozaic:git")]}),
        );
        let entry = json!({"name": "pr-board", "link": "https://github.com/jlee/pr-board", "summary": "Your pull requests."});
        folded.fold(
            "stores-fetched",
            json!({"stores": [{"url": "a", "entries": [entry], "failed": null}], "fetched": "Dec 5, 14:03"}),
        );
        folded.fold(
            "stores-fetched",
            json!({"stores": [{"url": "a", "entries": [], "failed": "offline"}], "fetched": "Dec 5, 14:10"}),
        );
        folded.fold("shown", json!({"pkg": ":store"}));
        let here =
            json!({"here": {"workspace": null, "panels": [], "chosen": null, "home": "/Users/me"}});
        let section = folded.ask("section", here);
        let blocks = section.as_array().unwrap();
        let tags: Vec<_> = blocks.iter().map(|block| block["_tag"].clone()).collect();
        assert!(tags.contains(&json!("banner")));
        let listing = blocks
            .iter()
            .find(|block| block["_tag"] == "listing")
            .unwrap();
        assert_eq!(listing["entries"][0]["row"]["label"], "pr-board");
        assert!(
            blocks
                .iter()
                .any(|block| block["value"] == "Updated Dec 5, 14:10")
        );
    }

    #[test]
    fn the_list_groups_an_extension_by_what_its_manifest_was_read_to_add() {
        let mut folded = folded();
        folded.fold(
            "extensions-loaded",
            json!({"extensions": [loaded("mozaic:web"), loaded("mozaic:git")]}),
        );
        folded.fold(
            "shows-read",
            json!({"pkg": "mozaic:web", "panels": 1, "promptLine": 0, "rail": 0, "palette": 0}),
        );
        let here =
            json!({"here": {"workspace": null, "panels": [], "chosen": null, "home": "/Users/me"}});
        let section = folded.ask("section", here);
        let blocks = section.as_array().unwrap();
        let listing = blocks
            .iter()
            .find(|block| block["_tag"] == "listing")
            .unwrap();
        let groups: Vec<_> = listing["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| (entry["row"]["label"].clone(), entry["group"].clone()))
            .collect();
        assert_eq!(
            groups,
            [
                (json!("web"), json!("Panels")),
                (json!("git"), json!("Behind the scenes")),
            ]
        );
    }

    #[test]
    fn the_app_shows_how_they_fit_together_until_an_extension_is_shown_beside_the_list() {
        let mut folded = folded();
        folded.fold(
            "extensions-loaded",
            json!({"extensions": [loaded("mozaic:git")]}),
        );
        let detail = |folded: &Folded<Catalog>| {
            let here = json!({"here": {"workspace": null, "panels": [], "chosen": null, "home": "/Users/me"}});
            let section = folded.ask("section", here);
            let blocks = section.as_array().unwrap();
            let split = blocks
                .iter()
                .position(|block| block["_tag"] == "split")
                .unwrap();
            (blocks[split]["chosen"].clone(), blocks[split + 1].clone())
        };
        let (chosen, overview) = detail(&folded);
        assert_eq!(
            (chosen, overview["value"].clone()),
            (json!(false), json!("How they fit together"))
        );
        folded.fold("shown", json!({"pkg": "mozaic:git"}));
        let (chosen, back) = detail(&folded);
        assert_eq!(
            (chosen, back["_tag"].clone(), back["label"].clone()),
            (json!(true), json!("back"), json!("All extensions"))
        );
        folded.fold("shown", json!({"pkg": "mozaic:gone"}));
        assert_eq!(detail(&folded).0, json!(false));
        folded.fold("shown", json!({"pkg": null}));
        assert_eq!(detail(&folded).0, json!(false));
    }

    #[test]
    fn a_shipped_page_follows_where_devtools_says_core_changes_go() {
        let mut folded = folded();
        folded.fold(
            "extensions-loaded",
            json!({"extensions": [loaded("mozaic:git"), loaded("mozaic:devtools")]}),
        );
        folded.fold("shown", json!({"pkg": "mozaic:git"}));
        let asked = |folded: &Folded<Catalog>| {
            let here = json!({"here": {"workspace": null, "panels": [], "chosen": null, "home": "/Users/me"}});
            let section = folded.ask("section", here);
            let header = section
                .as_array()
                .unwrap()
                .iter()
                .find(|block| block["_tag"] == "header")
                .unwrap()
                .clone();
            header["primary"]["request"].clone()
        };
        assert_eq!(asked(&folded), json!("mozaic:devtools/customize"));
        folded.fold(
            "core-changes-noted",
            json!({"checkout": "/Users/me/source/mozaic"}),
        );
        assert_eq!(asked(&folded), json!("mozaic:devtools/change-core"));
        folded.fold("core-changes-noted", json!({"checkout": null}));
        assert_eq!(asked(&folded), json!("mozaic:devtools/customize"));
    }
}
