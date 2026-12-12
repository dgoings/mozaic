use std::collections::BTreeSet;

use crate::about;
use crate::adds::{self, Where};
use crate::mozaic_catalog::{
    AboutRead, Checkout, Extension, Offered, Preview, Progress, ShowsRead, Source, Template,
};
use crate::store::{self, View};
use crate::store_page;
use crate::yours;
use mozaic_ui::{
    Action, ActivityLog, ActivityShows, Badge, Banner, Block, Choice, ChoiceOption, Code,
    EdgeStyle, Editor, Fact, Facts, FilterChip, Form, FormField, FormInput, Graph, GraphEdge,
    GraphNode, Grouping, Header, Image, ListEntry, Listing, Row, SectionHeading, Split, TextView,
    Tone,
};

const SHOW: &str = "mozaic:catalog/show";
const CUSTOMIZE: &str = "mozaic:devtools/customize";
const CHANGE_CORE: &str = "mozaic:devtools/change-core";
const OFFERS: &str = "offers";
const SOURCE: &str = "source";
const IMAGE: &str = "image";
const ACTIVITY: &str = "activity";
const LOG: &str = "log";
const YOURS: &str = "yours";
const CUSTOMIZED: &str = "customized";
const CORE: &str = "core";
const NEEDS_YOU: &str = "needs-you";
const NEW: &str = ":new";
const ADD: &str = ":add";
const ADD_FROM: &str = ":add:";
const MAP: &str = ":map";
const NEW_EXTENSION: &str = "mozaic:devtools/make-extension";
const PREVIEW: &str = "mozaic:devtools/preview-extension";
const ADD_EXTENSION: &str = "mozaic:devtools/add-extension";
const FIRST_TEMPLATE: &str = "sidebar-app";
const AUTHORS: &str = ":authors:";
const CHANGED: &str = ":changed:";
const UNDO: &str = ":undo:";
const BUILD: &str = "mozaic:devtools/build";
const PALETTE: [&str; 9] = [
    "purple", "orange", "cyan", "green", "yellow", "pink", "teal", "blue", "red",
];
const LEGEND: &str = "Each arrow points from an extension to one it uses: dashed where it hears that one's facts, solid where it only asks it, faint where it does without it. Click an extension for its page.";

fn name(pkg: &str) -> &str {
    pkg.rsplit(':').next().unwrap_or(pkg)
}

fn heading(value: &str) -> Block {
    Block::Heading {
        value: value.to_owned(),
    }
}

pub(crate) fn text(value: &str) -> Block {
    Block::Text {
        value: value.to_owned(),
    }
}

pub(crate) fn markdown(value: String) -> Block {
    Block::Markdown { value }
}

pub(crate) fn showing(label: String, pkg: Option<&str>) -> Action {
    Action {
        label,
        request: SHOW.to_owned(),
        payload: serde_json::json!({ "pkg": pkg }).to_string(),
        strm: None,
        confirm: None,
    }
}

fn choices(label: &str, options: &[(&str, &str)], chosen: &str) -> Block {
    Block::Tabs(Choice {
        label: label.to_owned(),
        options: options
            .iter()
            .map(|&(value, label)| ChoiceOption {
                value: value.to_owned(),
                label: label.to_owned(),
            })
            .collect(),
        chosen: chosen.to_owned(),
        sent: None,
    })
}

fn edges(extension: &Extension, installed: &BTreeSet<&str>) -> Vec<GraphEdge> {
    let heard: BTreeSet<&str> = extension
        .hears
        .iter()
        .filter_map(|heard| heard.split_once('/').map(|(pkg, _)| pkg))
        .collect();
    let used = extension.uses.iter().map(|used| used.pkg.as_str());
    let others: BTreeSet<&str> = heard
        .iter()
        .copied()
        .chain(used)
        .filter(|pkg| *pkg != extension.pkg && installed.contains(pkg))
        .collect();
    others
        .into_iter()
        .map(|pkg| GraphEdge {
            from: extension.pkg.clone(),
            to: pkg.to_owned(),
            style: if heard.contains(pkg) {
                EdgeStyle::Dashed
            } else {
                EdgeStyle::Solid
            },
            faint: extension
                .uses
                .iter()
                .any(|used| used.pkg == pkg && used.optional),
        })
        .collect()
}

pub fn map(extensions: &[&Extension]) -> Block {
    let installed: BTreeSet<&str> = extensions
        .iter()
        .map(|extension| extension.pkg.as_str())
        .collect();
    Block::Graph(Graph {
        label: "Which extensions use which".to_owned(),
        nodes: extensions
            .iter()
            .map(|extension| GraphNode {
                id: extension.pkg.clone(),
                label: name(&extension.pkg).to_owned(),
                detail: Some(extension.version.clone()),
                tone: source_tone(extension),
                action: Some(showing(
                    format!("More about {}", name(&extension.pkg)),
                    Some(&extension.pkg),
                )),
            })
            .collect(),
        edges: extensions
            .iter()
            .flat_map(|extension| edges(extension, &installed))
            .collect(),
    })
}

fn source_tone(extension: &Extension) -> Option<Tone> {
    match extension.source {
        Source::Shipped => None,
        Source::Yours | Source::Linked => Some(Tone::Info),
    }
}

fn kind(extension: &Extension) -> String {
    let whose = if extension.pkg.starts_with("mozaic:") {
        String::new()
    } else {
        format!(" · {}", extension.pkg)
    };
    match (extension.source, extension.replaces_shipped) {
        (Source::Shipped, _) => format!("Comes with Mozaic{whose}"),
        (Source::Linked, _) => format!("Linked{whose}"),
        (Source::Yours, true) => {
            format!("Your copy of Mozaic's {}", name(&extension.pkg))
        }
        (Source::Yours, false) => format!("Yours{whose}"),
    }
}

pub(crate) fn initials(title: &str) -> String {
    let mut words = title.split(['-', '_']).filter(|word| !word.is_empty());
    match (words.next(), words.next()) {
        (Some(first), Some(second)) => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect(),
        (Some(only), None) => only.chars().take(2).collect(),
        _ => "?".to_owned(),
    }
}

pub(crate) fn color_of(title: &str) -> &'static str {
    let sum: usize = title.bytes().map(usize::from).sum();
    PALETTE[sum % PALETTE.len()]
}

pub(crate) fn badge(text: &str, color: &str) -> Badge {
    Badge {
        text: text.to_owned(),
        tone: None,
        color: Some(color.to_owned()),
    }
}

fn badges(extension: &Extension, progress: Option<&Progress>) -> Vec<Badge> {
    let whose = match extension.source {
        Source::Linked => Some(badge("Linked", "blue")),
        Source::Yours if !extension.replaces_shipped => Some(badge("Yours", "teal")),
        Source::Yours | Source::Shipped => None,
    };
    let offered = progress
        .is_some_and(|progress| progress.upstream.is_some())
        .then(|| badge("Offered", "cyan"));
    extension
        .replaces_shipped
        .then(|| badge("Your copy", "purple"))
        .into_iter()
        .chain(whose)
        .chain(offered)
        .collect()
}

fn tags(extension: &Extension, place: Where) -> Vec<String> {
    let whose: &[&str] = match (extension.source, extension.replaces_shipped) {
        (Source::Shipped, _) => &[CORE],
        (_, true) => &[YOURS, CUSTOMIZED, CORE],
        (_, false) => &[YOURS],
    };
    whose
        .iter()
        .copied()
        .chain([place.tag()])
        .map(str::to_owned)
        .collect()
}

const FIRST_PLACE_RANK: usize = 2;

fn rank(extension: &Extension, progress: Option<&Progress>, place: Where) -> usize {
    match (progress.and_then(yours::needs), extension.source) {
        (Some(_), _) => 0,
        (None, Source::Yours | Source::Linked) => 1,
        (None, Source::Shipped) => FIRST_PLACE_RANK + place.order(),
    }
}

fn group(rank: usize) -> &'static str {
    match rank {
        0 => "Needs you",
        1 => "Yours",
        placed => adds::ALL
            .get(placed - FIRST_PLACE_RANK)
            .map_or("Mozaic's", |place| place.label()),
    }
}

fn plain_line(extension: &Extension, about: Option<&AboutRead>) -> String {
    about
        .and_then(|about| about::first_sentence(&about.text))
        .or_else(|| extension.description.clone())
        .unwrap_or_else(|| "It doesn't say what it does yet.".to_owned())
}

fn entry(known: &Known, extension: &Extension, current: bool) -> ListEntry {
    let title = name(&extension.pkg);
    let progress = known.progress_of(extension);
    let place = known.place_of(extension);
    let needs = progress.and_then(yours::needs);
    let mut tags = tags(extension, place);
    tags.extend(needs.map(|_| NEEDS_YOU.to_owned()));
    let mut badges = badges(extension, progress);
    if progress.is_some_and(|progress| progress.building) {
        badges.push(Badge {
            text: "Building".to_owned(),
            tone: Some(Tone::Info),
            color: None,
        });
    }
    ListEntry {
        row: Row {
            tone: None,
            label: title.to_owned(),
            detail: Some(needs.map_or_else(
                || plain_line(extension, known.about_of(extension)),
                |(_, why)| why.to_owned(),
            )),
            panel: None,
            at: None,
        },
        actions: Vec::new(),
        key: Some(extension.pkg.clone()),
        glyph: Some(initials(title)),
        color: Some(tint(extension)),
        current,
        open: Some(showing(format!("More about {title}"), Some(&extension.pkg))),
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: extension.icon.clone(),
        controls: Vec::new(),
        badges,
        edge: needs.map(|(tone, _)| tone),
        tags,
        group: Some(group(rank(extension, progress, place)).to_owned()),
        mark: None,
    }
}

fn tint(extension: &Extension) -> String {
    extension
        .color
        .clone()
        .unwrap_or_else(|| color_of(name(&extension.pkg)).to_owned())
}

fn checkout_row(checkout: &Checkout) -> ListEntry {
    let (tone, detail) = match (&checkout.built, checkout.building) {
        (_, true) => (Tone::Info, "Building…".to_owned()),
        (Some(built), false) if built.ok => (Tone::Ok, built.said.clone()),
        (Some(built), false) => (Tone::Bad, built.said.clone()),
        (None, false) => (Tone::Idle, format!("From {}", checkout.folder)),
    };
    ListEntry {
        row: Row {
            tone: Some(tone),
            label: "Mozaic's own extensions".to_owned(),
            detail: Some(detail),
            panel: None,
            at: None,
        },
        actions: (!checkout.building)
            .then(|| Action {
                label: "Rebuild".to_owned(),
                request: BUILD.to_owned(),
                payload: "{}".to_owned(),
                strm: None,
                confirm: None,
            })
            .into_iter()
            .collect(),
        key: None,
        glyph: None,
        color: None,
        current: false,
        open: None,
        rename: None,
        menu: Vec::new(),
        workspace: None,
        icon: None,
        controls: Vec::new(),
        badges: Vec::new(),
        edge: None,
        tags: Vec::new(),
        group: Some("This checkout".to_owned()),
        mark: None,
    }
}

fn chip(label: &str, tag: &str, tone: Option<Tone>) -> FilterChip {
    FilterChip {
        label: label.to_owned(),
        tag: tag.to_owned(),
        tone,
        sends: None,
    }
}

pub struct Known<'a> {
    pub extensions: &'a [Extension],
    pub progress: &'a [Progress],
    pub templates: &'a [Template],
    pub preview: Option<&'a Preview>,
    pub checkout: Option<&'a Checkout>,
    pub core_changes: Option<&'a str>,
    pub abouts: &'a [AboutRead],
    pub shows: &'a [ShowsRead],
    pub store: store_page::Known<'a>,
    pub customizable: bool,
}

#[derive(Clone, Copy)]
pub enum Part {
    Authors,
    Changes,
    Undo,
}

impl Part {
    fn prefix(self) -> &'static str {
        match self {
            Part::Authors => AUTHORS,
            Part::Changes => CHANGED,
            Part::Undo => UNDO,
        }
    }

    fn split(pkg: &str) -> (Option<Part>, &str) {
        [Part::Authors, Part::Changes, Part::Undo]
            .into_iter()
            .find_map(|part| {
                pkg.strip_prefix(part.prefix())
                    .map(|rest| (Some(part), rest))
            })
            .unwrap_or((None, pkg))
    }
}

pub fn part_pkg(part: Part, pkg: &str) -> String {
    format!("{}{pkg}", part.prefix())
}

pub enum Shown<'a> {
    Overview,
    Extension(&'a Extension),
    Authors(&'a Extension),
    Changes(&'a Extension),
    Undo(&'a Extension),
    New,
    Add,
    AddFrom(String),
    Map,
    Store,
    StoreEntry(String),
}

pub fn shown<'a>(pkg: Option<&str>, extensions: &'a [Extension], customizable: bool) -> Shown<'a> {
    match store::view_of(pkg) {
        View::Store => return Shown::Store,
        View::Entry(link) => return Shown::StoreEntry(link.to_owned()),
        View::Installed => {}
    }
    match pkg {
        Some(NEW) if customizable => Shown::New,
        Some(ADD) if customizable => Shown::Add,
        Some(from) if customizable && from.starts_with(ADD_FROM) => {
            Shown::AddFrom(from[ADD_FROM.len()..].to_owned())
        }
        Some(MAP) => Shown::Map,
        Some(pkg) => {
            let (part, pkg) = Part::split(pkg);
            match (extensions.iter().find(|each| each.pkg == pkg), part) {
                (Some(found), Some(Part::Authors)) => Shown::Authors(found),
                (Some(found), Some(Part::Changes)) if found.replaces_shipped => {
                    Shown::Changes(found)
                }
                (Some(found), Some(Part::Undo)) if found.replaces_shipped => Shown::Undo(found),
                (Some(found), _) => Shown::Extension(found),
                (None, _) => Shown::Overview,
            }
        }
        None => Shown::Overview,
    }
}

impl Known<'_> {
    fn progress_of(&self, extension: &Extension) -> Option<&Progress> {
        yours::of(extension, self.progress)
    }

    fn about_of(&self, extension: &Extension) -> Option<&AboutRead> {
        self.abouts.iter().find(|about| about.pkg == extension.pkg)
    }

    fn place_of(&self, extension: &Extension) -> Where {
        adds::place(self.shows.iter().find(|shows| shows.pkg == extension.pkg))
    }

    fn rank_of(&self, extension: &Extension) -> usize {
        rank(
            extension,
            self.progress_of(extension),
            self.place_of(extension),
        )
    }
}

fn list(known: &Known, extensions: &[&Extension], current: Option<&str>) -> [Block; 2] {
    [
        store_page::filter(
            &View::Installed,
            "Search extensions",
            vec![
                chip("Needs you", NEEDS_YOU, Some(Tone::Bad)),
                chip("Yours", YOURS, None),
                chip("Your copies", CUSTOMIZED, None),
                chip("Panels", Where::Panels.tag(), None),
                chip("Rail apps", Where::Rail.tag(), None),
                chip("Prompt line", Where::PromptLine.tag(), None),
                chip("Behind the scenes", Where::BehindTheScenes.tag(), None),
            ],
        ),
        Block::Listing(Listing {
            entries: extensions
                .iter()
                .map(|extension| {
                    let current = current == Some(extension.pkg.as_str());
                    entry(known, extension, current)
                })
                .chain(known.checkout.map(checkout_row))
                .collect(),
            grouping: Grouping::ByGroup,
            fold_in_front: false,
            empty: Some("No extension matches.".to_owned()),
            reorder: None,
            stacked: None,
        }),
    ]
}

fn fitting_together(sorted: &[&Extension]) -> [Block; 3] {
    [heading("How they fit together"), text(LEGEND), map(sorted)]
}

fn making() -> [Block; 2] {
    [
        Block::Primary(showing("New extension".to_owned(), Some(NEW))),
        Block::Action(showing("Add from a git URL…".to_owned(), Some(ADD))),
    ]
}

fn titled(template: &str) -> String {
    let words = template.replace('-', " ");
    let mut letters = words.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

fn page_header(title: &str, subtitle: &str, description: &str, glyph: &str) -> Block {
    Block::Header(Header {
        title: title.to_owned(),
        subtitle: Some(subtitle.to_owned()),
        description: Some(description.to_owned()),
        glyph: Some(glyph.to_owned()),
        color: Some("teal".to_owned()),
        icon: None,
        badges: Vec::new(),
        primary: None,
        actions: Vec::new(),
        menu: Vec::new(),
    })
}

pub(crate) fn sending(label: &str, request: &str, payload: serde_json::Value) -> Action {
    Action {
        label: label.to_owned(),
        request: request.to_owned(),
        payload: payload.to_string(),
        strm: None,
        confirm: None,
    }
}

fn new_page(templates: &[Template]) -> Vec<Block> {
    let first = templates
        .iter()
        .find(|template| template.name == FIRST_TEMPLATE)
        .or(templates.first());
    let name = FormField {
        name: "name".to_owned(),
        label: "Name".to_owned(),
        input: FormInput::Line {
            value: "Lowercase words with dashes, like pr-watch".to_owned(),
        },
        value: String::new(),
        segmented: None,
    };
    let template = first.map(|first| FormField {
        name: "template".to_owned(),
        label: "Start from".to_owned(),
        input: FormInput::Choice {
            value: templates
                .iter()
                .map(|template| ChoiceOption {
                    value: template.name.clone(),
                    label: titled(&template.name),
                })
                .collect(),
        },
        value: first.name.clone(),
        segmented: None,
    });
    vec![
        Block::Back(showing("All extensions".to_owned(), None)),
        page_header(
            "New extension",
            "Yours, from a template",
            "Before you make one, look through the list: when one already does the job, change it with your agent instead.",
            "+",
        ),
        Block::Form(Form {
            fields: std::iter::once(name).chain(template).collect(),
            buttons: vec![sending("Create", NEW_EXTENSION, serde_json::json!({}))],
            off: None,
            preview: None,
        }),
        text("Create builds it, then opens it in a workspace of its own with Claude ready."),
    ]
}

fn added(preview: &Preview) -> Banner {
    let (tone, title, primary) = match (preview.ok, preview.added) {
        (true, true) => (Tone::Ok, format!("Added from {}", preview.url), None),
        (true, false) => (
            Tone::Info,
            format!("Ready to add from {}", preview.url),
            Some(sending(
                "Add it",
                ADD_EXTENSION,
                serde_json::json!({ "url": preview.url }),
            )),
        ),
        (false, _) => (Tone::Bad, format!("Couldn't add {}", preview.url), None),
    };
    Banner {
        tone,
        title,
        detail: None,
        output: Some(preview.said.clone()),
        primary,
        actions: Vec::new(),
    }
}

fn add_page(preview: Option<&Preview>, from: Option<&str>) -> Vec<Block> {
    let previewed = preview.filter(|preview| from.is_none_or(|from| preview.url == from));
    let url = FormField {
        name: "url".to_owned(),
        label: "Its git URL".to_owned(),
        input: FormInput::Line {
            value: "https://github.com/…".to_owned(),
        },
        value: from
            .map(str::to_owned)
            .or_else(|| {
                preview
                    .filter(|preview| !preview.added)
                    .map(|preview| preview.url.clone())
            })
            .unwrap_or_default(),
        segmented: None,
    };
    let back = from.map_or_else(
        || showing("All extensions".to_owned(), None),
        |_| showing("Store".to_owned(), Some(&store::store_pkg())),
    );
    vec![
        Block::Back(back),
        page_header(
            "Add an extension",
            "Someone else's, from a git URL",
            "Mozaic clones and builds it in its cache first, and shows what it would add and ask for, so nothing of it runs until you add it.",
            "↓",
        ),
        Block::Form(Form {
            fields: vec![url],
            buttons: vec![sending("Check it", PREVIEW, serde_json::json!({}))],
            off: None,
        preview: None,
        }),
    ]
    .into_iter()
    .chain(previewed.map(|preview| Block::Banner(added(preview))))
    .collect()
}

fn storefront(known: &Known, shown: &Shown) -> Vec<Block> {
    let (view, link) = match shown {
        Shown::StoreEntry(link) => (View::Entry(link), Some(link.as_str())),
        _ => (View::Store, None),
    };
    let mut blocks = vec![store_page::filter(&view, "Search the store", Vec::new())];
    blocks.extend(store_page::list(&known.store, link));
    blocks.push(Block::Split(Split {
        chosen: link.is_some(),
    }));
    blocks.extend(
        link.map(|link| store_page::entry_page(&known.store, link))
            .unwrap_or_default(),
    );
    blocks
}

pub fn section(known: &Known, shown: Shown, chosen: Option<&str>) -> Vec<Block> {
    if known.extensions.is_empty() {
        return vec![text("Mozaic is still loading its extensions.")];
    }
    let mut sorted: Vec<&Extension> = known.extensions.iter().collect();
    sorted.sort_by_key(|extension| (known.rank_of(extension), name(&extension.pkg)));
    let current = match shown {
        Shown::Extension(extension)
        | Shown::Authors(extension)
        | Shown::Changes(extension)
        | Shown::Undo(extension) => Some(extension.pkg.as_str()),
        Shown::Overview
        | Shown::New
        | Shown::Add
        | Shown::AddFrom(_)
        | Shown::Map
        | Shown::Store
        | Shown::StoreEntry(_) => None,
    };
    if let Shown::Store | Shown::StoreEntry(_) = shown {
        return storefront(known, &shown);
    }
    let mut blocks: Vec<Block> = list(known, &sorted, current).into();
    if known.customizable {
        blocks.extend(making());
    }
    blocks.push(Block::Action(showing(
        "How they fit together ›".to_owned(),
        Some(MAP),
    )));
    blocks.push(Block::Split(Split {
        chosen: !matches!(shown, Shown::Overview),
    }));
    match shown {
        Shown::Extension(shown) => blocks.extend(extension(
            shown,
            known.customizable,
            known.progress_of(shown),
            known.about_of(shown),
            known.core_changes,
        )),
        Shown::Authors(shown) => blocks.extend(authors(shown, chosen)),
        Shown::Changes(shown) => blocks.extend(changes_page(shown, known.progress_of(shown))),
        Shown::Undo(shown) => blocks.extend(undo_page(shown, known.progress_of(shown))),
        Shown::New => blocks.extend(new_page(known.templates)),
        Shown::Add => blocks.extend(add_page(known.preview, None)),
        Shown::AddFrom(link) => blocks.extend(add_page(known.preview, Some(&link))),
        Shown::Store | Shown::StoreEntry(_) => {}
        Shown::Map => {
            blocks.push(Block::Back(showing("All extensions".to_owned(), None)));
            blocks.extend(fitting_together(&sorted));
        }
        Shown::Overview => blocks.extend(fitting_together(&sorted)),
    }
    blocks
}

fn customizing(extension: &Extension, checkout: Option<&str>) -> Option<Action> {
    let folder = std::path::Path::new(&extension.folder).file_name()?;
    let request = if checkout.is_some() {
        CHANGE_CORE
    } else {
        CUSTOMIZE
    };
    Some(Action {
        label: "Change it with your agent…".to_owned(),
        request: request.to_owned(),
        payload: serde_json::json!({ "name": folder.to_string_lossy() }).to_string(),
        strm: None,
        confirm: None,
    })
}

fn header(
    extension: &Extension,
    customizable: bool,
    progress: Option<&Progress>,
    about: Option<&AboutRead>,
    checkout: Option<&str>,
) -> Header {
    let title = name(&extension.pkg);
    let (primary, actions) = match progress {
        Some(progress) if customizable => {
            let buttons = yours::buttons(extension, progress);
            (Some(buttons.primary), buttons.beside)
        }
        Some(_) => (None, Vec::new()),
        None => (
            (customizable && extension.source == Source::Shipped)
                .then(|| customizing(extension, checkout))
                .flatten(),
            Vec::new(),
        ),
    };
    Header {
        title: title.to_owned(),
        subtitle: Some(kind(extension)),
        description: about.is_none_or(|about| about.text.is_empty()).then(|| {
            extension
                .description
                .clone()
                .unwrap_or_else(|| "Its WIT package doesn't say what it does yet.".to_owned())
        }),
        glyph: Some(initials(title)),
        color: Some(tint(extension)),
        icon: extension.icon.clone(),
        badges: badges(extension, progress),
        primary,
        actions,
        menu: progress.map_or_else(Vec::new, |progress| yours::menu(extension, progress)),
    }
}

fn fact(label: &str, value: String, tone: Option<Tone>) -> Fact {
    Fact {
        label: label.to_owned(),
        value,
        tone,
        quoted: None,
        detail: None,
        was: None,
        change: None,
    }
}

fn about(extension: &Extension) -> Block {
    Block::Facts(Facts {
        title: "About".to_owned(),
        facts: vec![
            fact("Package", extension.pkg.clone(), None),
            fact("Version", extension.version.clone(), None),
            fact("Folder", extension.folder.clone(), None),
        ],
        rows: None,
    })
}

fn listening(extension: &Extension) -> Option<Block> {
    (!extension.hears.is_empty()).then(|| {
        Block::Facts(Facts {
            title: "What it listens to".to_owned(),
            facts: extension
                .hears
                .iter()
                .map(|heard| {
                    let (pkg, fact_name) = heard.split_once('/').unwrap_or(("", heard));
                    fact(fact_name, format!("from {}", name(pkg)), None)
                })
                .collect(),
            rows: None,
        })
    })
}

fn using(extension: &Extension) -> Option<Block> {
    (!extension.uses.is_empty()).then(|| {
        Block::Facts(Facts {
            title: "What it uses".to_owned(),
            facts: extension
                .uses
                .iter()
                .map(|used| {
                    let (tone, how) = match (used.optional, used.installed) {
                        (false, _) => (None, "Needs it to work"),
                        (true, true) => (None, "Uses it when it's there"),
                        (true, false) => (Some(Tone::Warn), "Does without it: it isn't installed"),
                    };
                    fact(name(&used.pkg), how.to_owned(), tone)
                })
                .collect(),
            rows: None,
        })
    })
}

fn tabs(extension: &Extension, chosen: &str) -> Block {
    let all: Vec<(&str, &str)> = [
        (OFFERS, "Overview"),
        (SOURCE, "WIT"),
        (ACTIVITY, "Activity"),
    ]
    .into_iter()
    .chain(extension.reactor.then_some((LOG, "Log")))
    .collect();
    choices("For extension authors", &all, chosen)
}

fn source(extension: &Extension) -> [Block; 2] {
    let file = extension.pkg.rsplit(':').next().unwrap_or(&extension.pkg);
    [
        text(
            "How other extensions talk to it, written in WIT: the facts it records, the requests it carries out, and the queries it answers, each with what it says about it.",
        ),
        Block::Editor(Editor {
            path: format!("{}/wit/{file}.wit", extension.folder),
            load: "read-wit".to_owned(),
            save: None,
            args: Some(serde_json::json!({ "folder": extension.folder }).to_string()),
            content_kind: "wit".to_owned(),
            changed: None,
            view: TextView::Read,
            set_view: None,
            image: None,
            wrap_lines: None,
            line_numbers: None,
            close_brackets: None,
        }),
    ]
}

fn activity(pkg: &str, shows: ActivityShows, about: &str) -> [Block; 2] {
    [
        text(about),
        Block::Activity(ActivityLog {
            pkg: pkg.to_owned(),
            shows,
        }),
    ]
}

fn changing_in_checkout(title: &str, root: &str) -> String {
    if root.is_empty() {
        format!(
            "Your agent changes {title} on a new branch of your Mozaic checkout, as Core changes says. Set Checkout in Settings first."
        )
    } else {
        format!(
            "Your agent changes {title} in {root}/extensions/{title}, on a new branch of your checkout, as Core changes says."
        )
    }
}

fn back_to(extension: &Extension) -> Block {
    Block::Back(showing(
        name(&extension.pkg).to_owned(),
        Some(&extension.pkg),
    ))
}

pub fn extension(
    extension: &Extension,
    customizable: bool,
    progress: Option<&Progress>,
    about: Option<&AboutRead>,
    checkout: Option<&str>,
) -> Vec<Block> {
    let title = name(&extension.pkg);
    let mut blocks = vec![
        Block::Back(showing("All extensions".to_owned(), None)),
        Block::Header(header(extension, customizable, progress, about, checkout)),
    ];
    if let (None, Some(root), true, Source::Shipped) =
        (progress, checkout, customizable, extension.source)
    {
        blocks.push(text(&changing_in_checkout(title, root)));
    }
    if let Some(progress) = progress {
        if !yours::changed(progress) {
            blocks.push(text(&format!(
                "Your agent works in the terminal of the Extension: {title} workspace. {title} rebuilds each time a file changes, so you can try it as you go."
            )));
        }
        blocks.extend(yours::copy(extension, title, progress));
    }
    blocks.extend(about.and_then(described));
    blocks.extend(adds(extension, title));
    blocks.extend(about.into_iter().flat_map(pictured));
    blocks.push(Block::Action(showing(
        "For extension authors ›".to_owned(),
        Some(&part_pkg(Part::Authors, &extension.pkg)),
    )));
    blocks
}

fn changes_page(extension: &Extension, progress: Option<&Progress>) -> Vec<Block> {
    let title = name(&extension.pkg);
    std::iter::once(back_to(extension))
        .chain(
            progress
                .into_iter()
                .flat_map(|progress| yours::changes(extension, title, progress)),
        )
        .collect()
}

fn undo_page(extension: &Extension, progress: Option<&Progress>) -> Vec<Block> {
    let title = name(&extension.pkg);
    std::iter::once(back_to(extension))
        .chain(
            progress
                .into_iter()
                .flat_map(|_| yours::undo(extension, title)),
        )
        .collect()
}

pub fn authors(extension: &Extension, chosen: Option<&str>) -> Vec<Block> {
    let mut blocks = vec![back_to(extension), heading("For extension authors")];
    match chosen {
        Some(SOURCE) => {
            blocks.push(tabs(extension, SOURCE));
            blocks.extend(source(extension));
        }
        Some(ACTIVITY) => {
            blocks.push(tabs(extension, ACTIVITY));
            blocks.extend(activity(
                &extension.pkg,
                ActivityShows::Records,
                "The facts it logs, the requests it makes and is asked, and how it answers them, as they happen. Click one for its details.",
            ));
        }
        Some(LOG) if extension.reactor => {
            blocks.push(tabs(extension, LOG));
            blocks.extend(activity(
                &extension.pkg,
                ActivityShows::Log,
                "What it prints while it runs, as it prints it.",
            ));
        }
        _ => {
            blocks.push(tabs(extension, OFFERS));
            blocks.extend(offers(extension));
        }
    }
    blocks
}

fn described(about: &AboutRead) -> Option<Block> {
    (!about.text.is_empty()).then(|| markdown(about.text.clone()))
}

fn pictured(about: &AboutRead) -> Vec<Block> {
    about
        .pictures
        .iter()
        .map(|picture| {
            Block::Image(Image {
                alt: picture.alt.clone(),
                caption: picture.caption.clone(),
                width: None,
                content: None,
                format: None,
                path: Some(picture.path.clone()),
                load: Some(IMAGE.to_owned()),
            })
        })
        .collect()
}

fn adds(extension: &Extension, title: &str) -> Vec<Block> {
    let mut rows: Vec<Fact> = Vec::new();
    rows.extend(
        extension
            .apps
            .iter()
            .map(|app| fact("Sidebar app", app.clone(), None)),
    );
    rows.extend(
        extension
            .scratches
            .iter()
            .map(|scratch| fact("Scratch kind", scratch.name.clone(), None)),
    );
    rows.extend(
        extension
            .tools
            .iter()
            .map(|tool| fact("A tool your agent can use", tool.replace('-', " "), None)),
    );
    if extension.settings {
        rows.push(fact("Settings", format!("Press ⌘, and pick {title}"), None));
    }
    if rows.is_empty() {
        return vec![text(
            "Nothing on screen of its own. It works through the extensions that build on it.",
        )];
    }
    vec![Block::Facts(Facts {
        title: "What it adds".to_owned(),
        facts: rows,
        rows: Some(true),
    })]
}

fn hearing(extension: &Extension) -> Option<Block> {
    let facts: Vec<&str> = extension
        .facts
        .iter()
        .map(|fact| fact.name.as_str())
        .collect();
    (!facts.is_empty()).then(|| {
        Block::Code(Code {
            text: format!(
                "interface reacts {{\n  use {}/facts@{}.{{{}}};\n}}",
                extension.pkg,
                extension.version,
                facts.join(", ")
            ),
            language: Some("wit".to_owned()),
        })
    })
}

fn offers(extension: &Extension) -> Vec<Block> {
    let offered = [
        ("What it announces", &extension.facts),
        ("What it does when asked", &extension.requests),
        ("What it answers", &extension.queries),
    ];
    let mut blocks: Vec<Block> = offered
        .iter()
        .filter(|(_, items)| !items.is_empty())
        .flat_map(|(title, items)| {
            let lines: Vec<String> = items
                .iter()
                .map(|item: &Offered| {
                    let doc = item.doc.as_deref().unwrap_or("Not described yet.");
                    format!("- `{}`: {doc}", item.name)
                })
                .collect();
            [
                Block::Section(SectionHeading {
                    title: (*title).to_owned(),
                    count: Some(items.len().to_string()),
                    folds: Some(1),
                    closed: None,
                    sort: None,
                    actions: Vec::new(),
                }),
                markdown(lines.join("\n")),
            ]
        })
        .collect();
    if blocks.is_empty() {
        blocks.push(text("It offers nothing for other extensions yet."));
    }
    blocks.extend(listening(extension));
    blocks.extend(using(extension));
    blocks.push(about(extension));
    if let Some(code) = hearing(extension) {
        blocks.push(text("To hear its facts, add them to your WIT:"));
        blocks.push(code);
    }
    blocks
}

#[cfg(test)]
mod tests {
    use crate::mozaic_catalog::Used;

    use super::*;

    fn git() -> Extension {
        Extension {
            pkg: "mozaic:git".into(),
            version: "0.1.0".into(),
            description: Some("Follows each terminal's repo.".into()),
            source: Source::Yours,
            replaces_shipped: true,
            folder: "/me/extensions/git".into(),
            reactor: true,
            facts: vec![Offered {
                name: "repo-seen".into(),
                doc: Some("A terminal's repo.".into()),
            }],
            requests: Vec::new(),
            queries: vec![Offered {
                name: "current-repo".into(),
                doc: None,
            }],
            hears: vec!["mozaic:terminal/cwd-changed".into()],
            settings: false,
            apps: Vec::new(),
            scratches: Vec::new(),
            tools: vec!["current-repo".into()],
            icon: None,
            color: None,
            uses: vec![
                Used {
                    pkg: "mozaic:terminal".into(),
                    optional: false,
                    installed: true,
                },
                Used {
                    pkg: "mozaic:agent".into(),
                    optional: true,
                    installed: false,
                },
            ],
        }
    }

    fn labels(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .map(|block| match block {
                Block::Heading { value } | Block::Text { value } | Block::Markdown { value } => {
                    value.clone()
                }
                Block::Code(code) => format!(
                    "```{}\n{}",
                    code.language.clone().unwrap_or_default(),
                    code.text
                ),
                Block::Row(row) => {
                    format!("{} | {}", row.label, row.detail.clone().unwrap_or_default())
                }
                Block::Action(action) => format!("[{}] {}", action.label, action.payload),
                Block::Back(action) => format!("[‹ {}] {}", action.label, action.payload),
                Block::Primary(action) => format!("[{}!] {}", action.label, action.payload),
                Block::Bar(bar) => format!("[bar {}: {}%]", bar.label, bar.percent),
                Block::Checklist(checklist) => format!("[checklist: {}]", checklist.checks.len()),
                Block::Empty(empty) => format!("[empty {}]", empty.title),
                Block::Section(section) => format!(
                    "[section {}: {}]",
                    section.title,
                    section.count.clone().unwrap_or_default()
                ),
                Block::Split(split) => format!("[split {}]", split.chosen),
                Block::Pages(pages) => format!("[pages {}]", pages.titles.join(" / ")),
                Block::Header(header) => format!(
                    "[header {}: {} | {}{}]",
                    header.title,
                    header.subtitle.clone().unwrap_or_default(),
                    header
                        .badges
                        .iter()
                        .map(|badge| badge.text.as_str())
                        .collect::<Vec<_>>()
                        .join(", "),
                    header
                        .primary
                        .as_ref()
                        .map(|primary| format!(" | {}!", primary.label))
                        .unwrap_or_default()
                        + &header
                            .actions
                            .iter()
                            .map(|action| format!(" + {}", action.label))
                            .collect::<String>()
                ),
                Block::Banner(banner) => format!("[{:?} {}]", banner.tone, banner.title),
                Block::Facts(facts) => format!(
                    "[{}: {}]",
                    facts.title,
                    facts
                        .facts
                        .iter()
                        .map(|fact| format!("{} {}", fact.label, fact.value))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                Block::Filter(filter) => {
                    let chips: Vec<&str> = filter
                        .chips
                        .iter()
                        .map(|chip| chip.label.as_str())
                        .collect();
                    format!("[{}: {}]", filter.placeholder, chips.join(" / "))
                }
                Block::Ask(ask) => format!("[{}…] {}", ask.label, ask.asked.field),
                Block::Listing(listing) => listing
                    .entries
                    .iter()
                    .map(|entry| entry.row.label.clone())
                    .collect::<Vec<_>>()
                    .join(" | "),
                Block::Tree(tree) => tree.label.clone(),
                Block::FileTree(tree) => tree.label.clone(),
                Block::Choice(choice) => format!("{}: {}", choice.label, choice.chosen),
                Block::Form(form) => {
                    let fields: Vec<&str> = form
                        .fields
                        .iter()
                        .map(|field| field.label.as_str())
                        .collect();
                    format!("[form] {}", fields.join(" / "))
                }
                Block::Menu(item) => format!("[{} ▾]", item.text),
                Block::Tabs(tabs) => {
                    let options: Vec<&str> = tabs
                        .options
                        .iter()
                        .map(|option| option.label.as_str())
                        .collect();
                    format!("{}: {} ({})", tabs.label, options.join(" / "), tabs.chosen)
                }
                Block::Editor(editor) => format!("[editor] {}", editor.path),
                Block::Table(table) => format!("[table] {}", table.columns.join(" | ")),
                Block::Output(output) => format!("[output] {} pages", output.pages.len()),
                Block::Terminal(_) => "[terminal]".to_owned(),
                Block::Prose(prose) => prose.text.clone(),
                Block::Diff(diff) => format!("[diff] {}", diff.path),
                Block::Steps(steps) => format!("[{} {}]", steps.items.len(), steps.many),
                Block::Toggle(toggle) => format!("[{}: {}]", toggle.label, toggle.on),
                Block::Picks(picks) => format!("[picks {}]", picks.chosen.join(", ")),
                Block::Meter(meter) => format!("[{} / {}]", meter.used.0, meter.size.0),
                Block::Activity(activity) => format!("[{:?} of {}]", activity.shows, activity.pkg),
                Block::Web(page) => format!("[web {}]", page.url),
                Block::Stored(stored) => format!("[stored {}]", stored.content),
                Block::Made(made) => {
                    format!("[made {}]", made.label.as_deref().unwrap_or_default())
                }
                Block::Board(board) => format!("[board {}: {}]", board.label, board.columns.len()),
                Block::Popover(popover) => format!("[{} ▾]", popover.text),
                Block::Progress(progress) => format!("[progress {}]", progress.label),
                Block::Image(image) => format!("[image {}]", image.alt),
                Block::Opened(opened) => format!("[opened {}]", opened.panels.len()),
                Block::Headline(headline) => format!("[headline {}]", headline.title),
                Block::Card(card) => format!("[card holding {}]", card.holds),
                Block::Event(event) => format!("[event {}]", event.text),
                Block::Graph(graph) => format!(
                    "[graph {}: {}]",
                    graph.nodes.len(),
                    graph
                        .edges
                        .iter()
                        .map(|edge| format!("{}->{}", name(&edge.from), name(&edge.to)))
                        .collect::<Vec<_>>()
                        .join(" ")
                ),
            })
            .collect()
    }

    #[test]
    fn a_page_leads_with_what_it_does_and_its_pictures_before_what_it_adds() {
        let about = AboutRead {
            pkg: "mozaic:git".into(),
            text: "Shows the branch you're on.".into(),
            pictures: vec![crate::mozaic_catalog::Picture {
                path: "/x/git/screenshots/chip.png".into(),
                alt: "The branch chip".into(),
                caption: Some("The chip".into()),
            }],
        };
        let blocks = extension(&git(), true, None, Some(&about), None);
        let kinds: Vec<&str> = blocks
            .iter()
            .map(|block| match block {
                Block::Markdown { .. } => "markdown",
                Block::Image(_) => "image",
                Block::Facts(_) => "facts",
                _ => "other",
            })
            .collect();
        assert_eq!(
            kinds,
            ["other", "other", "markdown", "facts", "image", "other"]
        );
        let Block::Image(image) = &blocks[4] else {
            panic!("an image")
        };
        assert_eq!(image.path.as_deref(), Some("/x/git/screenshots/chip.png"));
        assert_eq!(image.load.as_deref(), Some("image"));
        assert_eq!(image.caption.as_deref(), Some("The chip"));
    }

    #[test]
    fn an_extensions_page_says_what_it_adds_in_plain_words_and_points_authors_to_their_page() {
        assert_eq!(
            labels(&extension(&git(), true, None, None, None)),
            [
                "[‹ All extensions] {\"pkg\":null}",
                "[header git: Your copy of Mozaic's git | Your copy]",
                "[What it adds: A tool your agent can use current repo]",
                "[For extension authors ›] {\"pkg\":\":authors:mozaic:git\"}",
            ]
        );
        let quiet = Extension {
            tools: Vec::new(),
            ..git()
        };
        assert_eq!(
            labels(&extension(&quiet, true, None, None, None))[2],
            "Nothing on screen of its own. It works through the extensions that build on it."
        );
    }

    #[test]
    fn a_shipped_page_offers_a_change_and_a_copys_page_one_next_step_and_its_own_summary() {
        let shipped = Extension {
            source: Source::Shipped,
            replaces_shipped: false,
            folder: "/Applications/Mozaic.app/extensions/git".into(),
            ..git()
        };
        assert_eq!(
            labels(&extension(&shipped, true, None, None, None))[1],
            "[header git: Comes with Mozaic |  | Change it with your agent…!]"
        );
        let copied = labels(&extension(&git(), true, Some(&unchanged()), None, None));
        assert_eq!(
            copied[1],
            "[header git: Your copy of Mozaic's git | Your copy | Change it with your agent…!]"
        );
        assert_eq!(
            copied[2],
            "Your agent works in the terminal of the Extension: git workspace. git rebuilds each time a file changes, so you can try it as you go."
        );
        assert_eq!(
            copied[3],
            "[Your copy: Build Built in 219 ms, Tests test result: ok. 5 passed, Changes None yet]"
        );
        assert_eq!(copied[4], "[Test] {\"name\":\"git\"}");
        let changed = labels(&extension(&git(), true, Some(&with_changes()), None, None));
        assert_eq!(
            changed[1],
            "[header git: Your copy of Mozaic's git | Your copy | Change it with your agent…! + Offer it back…]"
        );
        let kept = Progress {
            kept: Some("8 days".into()),
            ..with_changes()
        };
        assert_eq!(
            labels(&extension(&git(), true, Some(&kept), None, None))[1],
            "[header git: Your copy of Mozaic's git | Your copy | Offer it back…! + Change it with your agent…]"
        );
        assert_eq!(
            changed[2..],
            [
                "[Your copy: Build Built in 219 ms, Tests test result: ok. 5 passed, Changes 1 file, +9 −3]",
                "[Test] {\"name\":\"git\"}",
                "[See your changes] {\"pkg\":\":changed:mozaic:git\"}",
                "[What it adds: A tool your agent can use current repo]",
                "[For extension authors ›] {\"pkg\":\":authors:mozaic:git\"}",
            ]
        );
    }

    #[test]
    fn an_offered_copy_wears_the_offered_badge_on_its_page_as_in_the_list() {
        let offered = Progress {
            upstream: Some(crate::mozaic_catalog::Upstream {
                url: "https://github.com/autumn-air/mozaic/pull/142".into(),
                said: Some("Waiting for review".into()),
            }),
            ..with_changes()
        };
        assert_eq!(
            labels(&extension(&git(), true, Some(&offered), None, None))[1],
            "[header git: Your copy of Mozaic's git | Your copy, Offered | Change it with your agent…!]"
        );
    }

    fn outcome(said: &str) -> Option<crate::mozaic_catalog::Outcome> {
        Some(crate::mozaic_catalog::Outcome {
            ok: true,
            said: said.into(),
            output: None,
        })
    }

    fn unchanged() -> Progress {
        Progress {
            folder: "/me/extensions/git".into(),
            building: false,
            built: outcome("Built in 219 ms"),
            tested: outcome("test result: ok. 5 passed"),
            changes: Some(Vec::new()),
            newer: Some(Vec::new()),
            upstream: None,
            kept: None,
        }
    }

    fn with_changes() -> Progress {
        Progress {
            changes: Some(vec![crate::mozaic_catalog::ChangedFile {
                path: "src/prompt.rs".into(),
                patch: mozaic_common::ContentRef {
                    hash: "patch".into(),
                    bytes: mozaic_wit_json::U64(1),
                },
                added: 9,
                removed: 3,
            }]),
            ..unchanged()
        }
    }

    #[test]
    fn the_authors_page_has_plain_headings_and_the_interface_activity_and_log_behind_tabs() {
        let tabs = "For extension authors: Overview / WIT / Activity / Log";
        assert_eq!(
            labels(&authors(&git(), None)),
            [
                "[‹ git] {\"pkg\":\"mozaic:git\"}".to_owned(),
                "For extension authors".to_owned(),
                format!("{tabs} (offers)"),
                "[section What it announces: 1]".to_owned(),
                "- `repo-seen`: A terminal's repo.".to_owned(),
                "[section What it answers: 1]".to_owned(),
                "- `current-repo`: Not described yet.".to_owned(),
                "[What it listens to: cwd-changed from terminal]".to_owned(),
                "[What it uses: terminal Needs it to work, agent Does without it: it isn't installed]".to_owned(),
                "[About: Package mozaic:git, Version 0.1.0, Folder /me/extensions/git]".to_owned(),
                "To hear its facts, add them to your WIT:".to_owned(),
                "```wit\ninterface reacts {\n  use mozaic:git/facts@0.1.0.{repo-seen};\n}".to_owned(),
            ]
        );
        assert_eq!(
            labels(&authors(&git(), Some("elsewhere"))),
            labels(&authors(&git(), None))
        );
        let quiet = Extension {
            facts: Vec::new(),
            queries: Vec::new(),
            ..git()
        };
        assert_eq!(
            labels(&authors(&quiet, None))[3],
            "It offers nothing for other extensions yet."
        );
        assert_eq!(
            labels(&authors(&git(), Some(ACTIVITY)))[2..],
            [
                format!("{tabs} (activity)"),
                "The facts it logs, the requests it makes and is asked, and how it answers them, as they happen. Click one for its details.".to_owned(),
                "[Records of mozaic:git]".to_owned(),
            ]
        );
        assert_eq!(
            labels(&authors(&git(), Some(LOG)))[2..],
            [
                format!("{tabs} (log)"),
                "What it prints while it runs, as it prints it.".to_owned(),
                "[Log of mozaic:git]".to_owned(),
            ]
        );
        assert_eq!(
            labels(&authors(&git(), Some(SOURCE)))[2..],
            [
                format!("{tabs} (source)"),
                "How other extensions talk to it, written in WIT: the facts it records, the requests it carries out, and the queries it answers, each with what it says about it.".to_owned(),
                "[editor] /me/extensions/git/wit/git.wit".to_owned(),
            ]
        );
        let folds_only = Extension {
            reactor: false,
            ..git()
        };
        assert_eq!(
            labels(&authors(&folds_only, Some(LOG)))[2],
            "For extension authors: Overview / WIT / Activity (offers)"
        );
    }

    #[test]
    fn changes_and_undo_are_pages_of_a_copy_only_and_authors_are_a_page_of_any_extension() {
        let all = [git()];
        assert!(matches!(
            shown(Some(":authors:mozaic:git"), &all, false),
            Shown::Authors(_)
        ));
        assert!(matches!(
            shown(Some(":changed:mozaic:git"), &all, false),
            Shown::Changes(_)
        ));
        assert!(matches!(
            shown(Some(":undo:mozaic:git"), &all, false),
            Shown::Undo(_)
        ));
        let shipped = [Extension {
            replaces_shipped: false,
            ..git()
        }];
        assert!(matches!(
            shown(Some(":undo:mozaic:git"), &shipped, false),
            Shown::Extension(_)
        ));
        assert!(matches!(
            shown(Some(":authors:mozaic:gone"), &all, false),
            Shown::Overview
        ));
        let undo = undo_page(&git(), Some(&unchanged()));
        assert_eq!(
            labels(&undo),
            [
                "[‹ git] {\"pkg\":\"mozaic:git\"}",
                "Undo your changes to git",
                "Your copy of git, with the changes you made, moves to the Trash, and Mozaic's git runs again. You can take it back out of the Trash.",
                "[Move my copy to the Trash] {\"name\":\"git\"}",
            ]
        );
    }

    #[test]
    fn a_shipped_extension_can_be_changed_when_the_extension_builder_is_installed() {
        let shipped = Extension {
            source: Source::Shipped,
            replaces_shipped: false,
            folder: "/Applications/Mozaic.app/extensions/git".into(),
            ..git()
        };
        let primary = |extension: &Extension, customizable: bool| {
            header(extension, customizable, None, None, None)
                .primary
                .map(|action| format!("{} {}", action.label, action.payload))
        };
        assert_eq!(
            primary(&shipped, true).as_deref(),
            Some(r#"Change it with your agent… {"name":"git"}"#)
        );
        assert_eq!(primary(&shipped, false), None);
        assert_eq!(primary(&git(), true), None);
    }

    #[test]
    fn with_core_changes_on_checkout_a_shipped_page_changes_it_there_and_says_where() {
        let shipped = Extension {
            source: Source::Shipped,
            replaces_shipped: false,
            folder: "/Applications/Mozaic.app/extensions/git".into(),
            ..git()
        };
        let asked = |checkout: Option<&str>| {
            header(&shipped, true, None, None, checkout)
                .primary
                .map(|action| format!("{} {} {}", action.label, action.request, action.payload))
        };
        assert_eq!(
            asked(None).as_deref(),
            Some(r#"Change it with your agent… mozaic:devtools/customize {"name":"git"}"#)
        );
        assert_eq!(
            asked(Some("/Users/me/source/mozaic")).as_deref(),
            Some(r#"Change it with your agent… mozaic:devtools/change-core {"name":"git"}"#)
        );
        let said = |checkout: Option<&str>| {
            labels(&extension(&shipped, true, None, None, checkout))[2].clone()
        };
        assert_eq!(
            said(Some("/Users/me/source/mozaic")),
            "Your agent changes git in /Users/me/source/mozaic/extensions/git, on a new branch of your checkout, as Core changes says."
        );
        assert_eq!(
            said(Some("")),
            "Your agent changes git on a new branch of your Mozaic checkout, as Core changes says. Set Checkout in Settings first."
        );
        assert!(
            !labels(&extension(&shipped, true, None, None, None))
                .iter()
                .any(|line| line.contains("Core changes"))
        );
        assert_eq!(
            header(
                &git(),
                true,
                Some(&unchanged()),
                None,
                Some("/Users/me/source/mozaic")
            )
            .primary
            .map(|action| action.request)
            .as_deref(),
            Some("mozaic:devtools/change-copy")
        );
    }

    #[test]
    fn the_map_points_from_each_extension_to_the_installed_ones_it_uses() {
        let terminal = Extension {
            pkg: "mozaic:terminal".into(),
            hears: Vec::new(),
            uses: Vec::new(),
            ..git()
        };
        let agent = Extension {
            pkg: "mozaic:agent".into(),
            hears: Vec::new(),
            uses: vec![Used {
                pkg: "mozaic:terminal".into(),
                optional: false,
                installed: true,
            }],
            ..git()
        };
        let all = [git(), terminal, agent];
        let Block::Graph(graph) = map(&all.iter().collect::<Vec<_>>()) else {
            panic!("a graph")
        };
        let arrows: Vec<(&str, &str, EdgeStyle, bool)> = graph
            .edges
            .iter()
            .map(|edge| (edge.from.as_str(), edge.to.as_str(), edge.style, edge.faint))
            .collect();
        assert_eq!(
            arrows,
            [
                ("mozaic:git", "mozaic:agent", EdgeStyle::Solid, true),
                ("mozaic:git", "mozaic:terminal", EdgeStyle::Dashed, false),
                ("mozaic:agent", "mozaic:terminal", EdgeStyle::Solid, false),
            ]
        );
        assert_eq!(graph.nodes[0].label, "git");
        let shown = &graph.nodes[2].action.as_ref().unwrap().payload;
        assert_eq!(shown, r#"{"pkg":"mozaic:agent"}"#);
        let listed = labels(&section(&known(&all), Shown::Overview, None));
        assert!(
            listed
                .last()
                .is_some_and(|last| last.starts_with("[graph 3:"))
        );
    }

    #[test]
    fn the_list_puts_yours_first_with_what_they_are_then_core_each_opening_its_page() {
        let shipped = |pkg: &str| Extension {
            pkg: pkg.into(),
            source: Source::Shipped,
            replaces_shipped: false,
            ..git()
        };
        let own = Extension {
            pkg: "me:pr-watch".into(),
            replaces_shipped: false,
            ..git()
        };
        let linked = Extension {
            pkg: "me:failed-commands".into(),
            source: Source::Linked,
            replaces_shipped: false,
            ..git()
        };
        let all = [
            shipped("mozaic:terminal"),
            git(),
            own,
            shipped("mozaic:agent"),
            linked,
        ];
        let blocks = section(&known(&all), Shown::Overview, None);
        let Some(listing) = blocks.iter().find_map(|block| match block {
            Block::Listing(listing) => Some(listing),
            _ => None,
        }) else {
            panic!("a listing")
        };
        type Listed<'a> = (
            &'a str,
            Option<&'a str>,
            Vec<&'a str>,
            Vec<&'a str>,
            &'a str,
        );
        let rows: Vec<Listed> = listing
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.row.label.as_str(),
                    entry.group.as_deref(),
                    entry
                        .badges
                        .iter()
                        .map(|badge| badge.text.as_str())
                        .collect(),
                    entry.tags.iter().map(String::as_str).collect(),
                    entry.open.as_ref().map_or("", |open| open.payload.as_str()),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "failed-commands",
                    Some("Yours"),
                    vec!["Linked"],
                    vec!["yours", "behind-the-scenes"],
                    r#"{"pkg":"me:failed-commands"}"#
                ),
                (
                    "git",
                    Some("Yours"),
                    vec!["Your copy"],
                    vec!["yours", "customized", "core", "behind-the-scenes"],
                    r#"{"pkg":"mozaic:git"}"#
                ),
                (
                    "pr-watch",
                    Some("Yours"),
                    vec!["Yours"],
                    vec!["yours", "behind-the-scenes"],
                    r#"{"pkg":"me:pr-watch"}"#
                ),
                (
                    "agent",
                    Some("Behind the scenes"),
                    vec![],
                    vec!["core", "behind-the-scenes"],
                    r#"{"pkg":"mozaic:agent"}"#
                ),
                (
                    "terminal",
                    Some("Behind the scenes"),
                    vec![],
                    vec!["core", "behind-the-scenes"],
                    r#"{"pkg":"mozaic:terminal"}"#
                ),
            ]
        );
        assert_eq!(listing.entries[0].glyph.as_deref(), Some("fc"));
        assert_eq!(listing.entries[1].glyph.as_deref(), Some("gi"));
        assert!(matches!(blocks[0], Block::Filter(_)));
        assert!(matches!(blocks[3], Block::Split(Split { chosen: false })));
        assert!(listing.entries.iter().all(|entry| !entry.current));
    }

    fn shipped(pkg: &str) -> Extension {
        Extension {
            pkg: pkg.into(),
            source: Source::Shipped,
            replaces_shipped: false,
            description: Some("From its WIT.".into()),
            ..git()
        }
    }

    fn shows(pkg: &str, panels: u32, prompt_line: u32, rail: u32, palette: u32) -> ShowsRead {
        ShowsRead {
            pkg: pkg.into(),
            panels,
            prompt_line,
            rail,
            palette,
        }
    }

    fn the_listing(blocks: &[Block]) -> &Listing {
        blocks
            .iter()
            .find_map(|block| match block {
                Block::Listing(listing) => Some(listing),
                _ => None,
            })
            .expect("a listing")
    }

    #[test]
    fn core_extensions_are_grouped_by_where_you_see_them_after_yours_and_those_needing_you() {
        let own = Extension {
            pkg: "me:pr-watch".into(),
            replaces_shipped: false,
            folder: "/me/extensions/pr-watch".into(),
            ..git()
        };
        let all = [
            shipped("mozaic:claude"),
            shipped("mozaic:git"),
            own,
            shipped("mozaic:web"),
            shipped("mozaic:attention"),
            shipped("mozaic:terminal"),
        ];
        let seen = [
            shows("mozaic:terminal", 1, 3, 0, 1),
            shows("mozaic:web", 1, 0, 0, 0),
            shows("mozaic:git", 0, 2, 0, 0),
            shows("mozaic:attention", 0, 0, 1, 0),
            shows("mozaic:claude", 0, 0, 0, 0),
        ];
        let known = Known {
            shows: &seen,
            ..known(&all)
        };
        let blocks = section(&known, Shown::Overview, None);
        let rows: Vec<(&str, &str)> = the_listing(&blocks)
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.row.label.as_str(),
                    entry.group.as_deref().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("pr-watch", "Yours"),
                ("terminal", "Panels"),
                ("web", "Panels"),
                ("attention", "Apps on the rail"),
                ("git", "Prompt line and ⌘P"),
                ("claude", "Behind the scenes"),
            ]
        );
    }

    #[test]
    fn a_row_says_the_first_sentence_of_its_about_and_falls_back_to_its_description() {
        let all = [shipped("mozaic:web"), shipped("mozaic:git")];
        let abouts = [AboutRead {
            pkg: "mozaic:web".into(),
            text: "Shows a web page in a panel. Click a chip.\n\nMore.".into(),
            pictures: Vec::new(),
        }];
        let known = Known {
            abouts: &abouts,
            ..known(&all)
        };
        let blocks = section(&known, Shown::Overview, None);
        let lines: Vec<(&str, &str)> = the_listing(&blocks)
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.row.label.as_str(),
                    entry.row.detail.as_deref().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            lines,
            [
                ("git", "From its WIT."),
                ("web", "Shows a web page in a panel."),
            ]
        );
    }

    #[test]
    fn the_filter_offers_yours_problems_and_each_place_to_look() {
        let all = [shipped("mozaic:web")];
        let blocks = section(&known(&all), Shown::Overview, None);
        assert_eq!(
            labels(&blocks)[0],
            "[Search extensions: Needs you / Yours / Your copies / Panels / Rail apps / Prompt line / Behind the scenes / Store]"
        );
    }

    fn known(extensions: &[Extension]) -> Known<'_> {
        Known {
            extensions,
            progress: &[],
            templates: &[],
            preview: None,
            checkout: None,
            core_changes: None,
            abouts: &[],
            shows: &[],
            store: no_store(),
            customizable: false,
        }
    }

    fn no_store() -> store_page::Known<'static> {
        store_page::Known {
            stores: &[],
            fetched: None,
            abouts: &[],
            customizable: false,
        }
    }

    #[test]
    fn one_of_yours_that_needs_you_comes_first_saying_why() {
        let shipped = Extension {
            pkg: "mozaic:agent".into(),
            source: Source::Shipped,
            replaces_shipped: false,
            ..git()
        };
        let own = Extension {
            pkg: "me:pr-watch".into(),
            replaces_shipped: false,
            folder: "/me/extensions/pr-watch".into(),
            ..git()
        };
        let failing = Progress {
            folder: "/me/extensions/git".into(),
            building: false,
            built: None,
            tested: Some(crate::mozaic_catalog::Outcome {
                ok: false,
                said: "1 failed".into(),
                output: None,
            }),
            changes: None,
            newer: None,
            upstream: None,
            kept: None,
        };
        let all = [shipped, own, git()];
        let known = Known {
            extensions: &all,
            progress: std::slice::from_ref(&failing),
            templates: &[],
            preview: None,
            checkout: None,
            core_changes: None,
            abouts: &[],
            shows: &[],
            store: no_store(),
            customizable: true,
        };
        let blocks = section(&known, Shown::Overview, None);
        let Some(listing) = blocks.iter().find_map(|block| match block {
            Block::Listing(listing) => Some(listing),
            _ => None,
        }) else {
            panic!("a listing")
        };
        let rows: Vec<(&str, &str, Option<Tone>, &str)> = listing
            .entries
            .iter()
            .map(|entry| {
                (
                    entry.row.label.as_str(),
                    entry.group.as_deref().unwrap_or_default(),
                    entry.edge,
                    entry.row.detail.as_deref().unwrap_or_default(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                ("git", "Needs you", Some(Tone::Bad), "Tests failed"),
                ("pr-watch", "Yours", None, "Follows each terminal's repo."),
                (
                    "agent",
                    "Behind the scenes",
                    None,
                    "Follows each terminal's repo."
                ),
            ]
        );
        assert!(listing.entries[0].tags.iter().any(|tag| tag == NEEDS_YOU));
    }

    #[test]
    fn new_and_add_are_pages_only_where_extensions_can_be_built() {
        let all = [git()];
        assert!(matches!(shown(Some(NEW), &all, true), Shown::New));
        assert!(matches!(shown(Some(ADD), &all, true), Shown::Add));
        assert!(matches!(shown(Some(NEW), &all, false), Shown::Overview));
        assert!(matches!(
            shown(Some("mozaic:git"), &all, false),
            Shown::Extension(_)
        ));
        assert!(matches!(
            shown(Some("mozaic:gone"), &all, true),
            Shown::Overview
        ));
        let customizing = Known {
            customizable: true,
            ..known(&all)
        };
        let listed = labels(&section(&customizing, Shown::Overview, None));
        assert_eq!(
            listed[2..6],
            [
                r#"[New extension!] {"pkg":":new"}"#,
                r#"[Add from a git URL…] {"pkg":":add"}"#,
                r#"[How they fit together ›] {"pkg":":map"}"#,
                "[split false]",
            ]
        );
        assert!(
            !labels(&section(&known(&all), Shown::Overview, None))
                .iter()
                .any(|label| label.starts_with("[New extension"))
        );
    }

    #[test]
    fn how_they_fit_together_opens_from_under_the_list_as_its_own_page() {
        let all = [git()];
        let listed = labels(&section(&known(&all), Shown::Overview, None));
        assert_eq!(
            listed[2..4],
            [
                r#"[How they fit together ›] {"pkg":":map"}"#,
                "[split false]"
            ]
        );
        assert!(matches!(shown(Some(MAP), &all, false), Shown::Map));
        let page = labels(&section(&known(&all), Shown::Map, None));
        let split = page.iter().position(|label| label == "[split true]");
        let after = &page[split.expect("a chosen split") + 1..];
        assert_eq!(
            after[..2],
            [
                r#"[‹ All extensions] {"pkg":null}"#,
                "How they fit together"
            ]
        );
        assert!(
            after
                .last()
                .is_some_and(|last| last.starts_with("[graph 1:"))
        );
    }

    #[test]
    fn a_new_extension_is_named_and_starts_from_the_sidebar_app_unless_you_pick_another() {
        let templates = [
            Template {
                name: "data-panel".into(),
            },
            Template {
                name: "sidebar-app".into(),
            },
        ];
        let page = new_page(&templates);
        let Some(Block::Form(form)) = page.iter().find(|block| matches!(block, Block::Form(_)))
        else {
            panic!("a form")
        };
        let fields: Vec<(&str, &str)> = form
            .fields
            .iter()
            .map(|field| (field.name.as_str(), field.value.as_str()))
            .collect();
        assert_eq!(fields, [("name", ""), ("template", "sidebar-app")]);
        let FormInput::Choice { value: options } = &form.fields[1].input else {
            panic!("a choice")
        };
        let options: Vec<&str> = options.iter().map(|option| option.label.as_str()).collect();
        assert_eq!(options, ["Data panel", "Sidebar app"]);
        assert_eq!(form.buttons[0].request, NEW_EXTENSION);
        let Some(Block::Form(bare)) = new_page(&[])
            .into_iter()
            .find(|block| matches!(block, Block::Form(_)))
        else {
            panic!("a form")
        };
        assert_eq!(bare.fields.len(), 1);
    }

    #[test]
    fn adding_checks_the_url_first_then_offers_to_add_what_it_found() {
        let preview = |ok: bool, added: bool| Preview {
            url: "https://github.com/kim/github-prs".into(),
            ok,
            added,
            said: "github-prs 0.3.0".into(),
        };
        let banner = |page: Vec<Block>| {
            page.into_iter().find_map(|block| match block {
                Block::Banner(banner) => Some((
                    banner.tone,
                    banner.title,
                    banner.primary.map(|primary| primary.payload),
                )),
                _ => None,
            })
        };
        assert_eq!(banner(add_page(None, None)), None);
        assert_eq!(
            banner(add_page(Some(&preview(true, false)), None)),
            Some((
                Tone::Info,
                "Ready to add from https://github.com/kim/github-prs".into(),
                Some(r#"{"url":"https://github.com/kim/github-prs"}"#.into())
            ))
        );
        assert_eq!(
            banner(add_page(Some(&preview(true, true)), None)),
            Some((
                Tone::Ok,
                "Added from https://github.com/kim/github-prs".into(),
                None
            ))
        );
        assert_eq!(
            banner(add_page(Some(&preview(false, false)), None))
                .unwrap()
                .0,
            Tone::Bad
        );
        let Some(Block::Form(form)) = add_page(Some(&preview(true, false)), None)
            .into_iter()
            .find(|block| matches!(block, Block::Form(_)))
        else {
            panic!("a form")
        };
        assert_eq!(form.fields[0].value, "https://github.com/kim/github-prs");
        assert_eq!(form.buttons[0].request, PREVIEW);
    }

    #[test]
    fn adding_from_the_store_fills_in_the_link_and_shows_only_that_links_check() {
        let link = "https://github.com/jlee/pr-board";
        let other = Preview {
            url: "https://github.com/kim/github-prs".into(),
            ok: true,
            added: false,
            said: "github-prs 0.3.0".into(),
        };
        let blocks = add_page(Some(&other), Some(link));
        let Some(Block::Form(form)) = blocks.iter().find(|block| matches!(block, Block::Form(_)))
        else {
            panic!("a form")
        };
        assert_eq!(form.fields[0].value, link);
        assert!(!blocks.iter().any(|block| matches!(block, Block::Banner(_))));
        let all = [git()];
        let customizable = |pkg: &str| shown(Some(pkg), &all, true);
        assert!(
            matches!(customizable(&format!(":add:{link}")), Shown::AddFrom(from) if from == link)
        );
        assert!(matches!(
            shown(Some(&format!(":add:{link}")), &all, false),
            Shown::Overview
        ));
        assert!(matches!(customizable(":store"), Shown::Store));
        assert!(
            matches!(customizable(&format!(":store:{link}")), Shown::StoreEntry(from) if from == link)
        );
    }

    #[test]
    fn the_app_leads_with_a_view_dropdown_and_the_store_replaces_the_installed_list() {
        let all = [git()];
        let stores = [crate::mozaic_catalog::Store {
            url: "a".into(),
            entries: vec![crate::mozaic_catalog::StoreEntry {
                name: "pr-board".into(),
                link: "https://github.com/jlee/pr-board".into(),
                summary: "Your pull requests.".into(),
            }],
            failed: None,
        }];
        let with_store = Known {
            store: store_page::Known {
                stores: &stores,
                fetched: Some("Dec 5, 14:03"),
                abouts: &[],
                customizable: false,
            },
            ..known(&all)
        };
        let installed = section(&with_store, Shown::Overview, None);
        let filtering = |blocks: &[Block]| match &blocks[0] {
            Block::Filter(filter) => (
                filter.current.clone(),
                filter
                    .chips
                    .iter()
                    .filter_map(|chip| chip.sends.as_ref().map(|sent| sent.payload.clone()))
                    .collect::<Vec<_>>(),
            ),
            _ => panic!("a filter"),
        };
        assert_eq!(
            filtering(&installed),
            (None, vec![r#"{"chosen":"store"}"#.to_owned()])
        );
        let store = section(&with_store, Shown::Store, None);
        assert_eq!(
            filtering(&store),
            (
                Some("Store".to_owned()),
                vec![
                    r#"{"chosen":"installed"}"#.to_owned(),
                    r#"{"chosen":"store"}"#.to_owned()
                ]
            )
        );
        assert!(store.iter().any(|block| matches!(
            block,
            Block::Listing(listing) if listing.entries[0].row.label == "pr-board"
        )));
        assert!(!store.iter().any(|block| matches!(
            block,
            Block::Listing(listing) if listing.entries[0].row.label == "git"
        )));
        assert!(labels(&store).contains(&"[split false]".to_owned()));
        let opened = section(
            &with_store,
            Shown::StoreEntry("https://github.com/jlee/pr-board".into()),
            None,
        );
        assert!(labels(&opened).contains(&"[split true]".to_owned()));
        assert!(opened.iter().any(|block| matches!(block, Block::Header(_))));
    }

    #[test]
    fn an_extension_can_name_its_icon_and_color_and_the_checkout_lists_last() {
        let tuned = Extension {
            icon: Some("bolt".into()),
            color: Some("pink".into()),
            ..git()
        };
        let checkout = Checkout {
            folder: "/me/mozaic".into(),
            building: false,
            built: Some(crate::mozaic_catalog::Outcome {
                ok: false,
                said: "Failed: error[E0425]".into(),
                output: None,
            }),
        };
        let all = [tuned];
        let known = Known {
            checkout: Some(&checkout),
            ..known(&all)
        };
        let blocks = section(&known, Shown::Overview, None);
        let Some(listing) = blocks.iter().find_map(|block| match block {
            Block::Listing(listing) => Some(listing),
            _ => None,
        }) else {
            panic!("a listing")
        };
        let first = &listing.entries[0];
        assert_eq!(
            (first.icon.as_deref(), first.color.as_deref()),
            (Some("bolt"), Some("pink"))
        );
        let last = listing.entries.last().unwrap();
        assert_eq!(
            (
                last.row.label.as_str(),
                last.row.tone,
                last.row.detail.as_deref(),
                last.group.as_deref(),
                last.actions[0].request.as_str()
            ),
            (
                "Mozaic's own extensions",
                Some(Tone::Bad),
                Some("Failed: error[E0425]"),
                Some("This checkout"),
                BUILD
            )
        );
        let building = Checkout {
            building: true,
            ..checkout
        };
        assert!(checkout_row(&building).actions.is_empty());
    }

    #[test]
    fn a_list_of_nothing_says_mozaic_is_still_loading() {
        assert_eq!(
            labels(&section(&known(&[]), Shown::Overview, None)),
            ["Mozaic is still loading its extensions."]
        );
    }
}
