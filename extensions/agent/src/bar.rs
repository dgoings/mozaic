use crate::mozaic_agent::{
    ConfigOption, ConfigSelect, ConfigSet, ConfigValue, Cost, PACKAGE, Session, Usage,
};
use mozaic_ui::{
    Action, BarItem, Block, CostLine, Does, Entry, Item, Meter, Money, Progress, RunState, Sent,
    SubEntry,
};
use mozaic_wit_json::U64;
use serde_json::json;

const SET_OPTION: &str = "set-option";
const METER: &str = "context-meter";
const COST: &str = "cost";
const CLAUDE: &str = "claude";
const PROVIDER: &str = "provider";
const PROVIDER_PICKS: &str = "provider-picks";
const AUTOMATIC: &str = "Automatic";
const STATUS: [&str; 4] = [OPENED, PROGRESS, "running", STOP];
const PROGRESS: &str = "progress";
const OPENED: &str = "opened";
const STOP: &str = "stop";
const MODE: &str = "mode";
const MODEL: &str = "model";
const CONTEXT: &str = "Context and cost";

fn set(id: &str, value: &ConfigSet) -> Sent {
    Sent {
        request: SET_OPTION.to_owned(),
        payload: json!({ "id": id, "value": value }).to_string(),
    }
}

fn choice_name(option: &ConfigOption) -> String {
    match &option.value {
        ConfigValue::Boolean { value: true } => "On".to_owned(),
        ConfigValue::Boolean { value: false } => "Off".to_owned(),
        ConfigValue::Select(select) => select
            .choices
            .iter()
            .find(|choice| choice.value == select.current)
            .map_or_else(|| select.current.clone(), |choice| choice.name.clone()),
    }
}

fn in_category(option: &ConfigOption, category: &str) -> bool {
    option.category.as_deref() == Some(category)
}

fn choose(option: &ConfigOption, value: &str) -> Sent {
    set(
        &option.id,
        &ConfigSet::Choice {
            value: value.to_owned(),
        },
    )
}

fn heading(option: &ConfigOption) -> Entry {
    Entry {
        label: option.name.clone(),
        description: None,
        current: false,
        does: Does::Heading,
        fold: None,
    }
}

fn inline(option: &ConfigOption, select: &ConfigSelect) -> Vec<Entry> {
    std::iter::once(heading(option))
        .chain(select.choices.iter().map(|choice| Entry {
            label: choice.name.clone(),
            description: choice.description.clone(),
            current: choice.value == select.current,
            does: Does::Request(choose(option, &choice.value)),
            fold: None,
        }))
        .collect()
}

fn nested(option: &ConfigOption, select: &ConfigSelect) -> Entry {
    Entry {
        label: option.name.clone(),
        description: Some(choice_name(option)),
        current: false,
        does: Does::Submenu {
            value: select
                .choices
                .iter()
                .map(|choice| SubEntry {
                    label: choice.name.clone(),
                    description: choice.description.clone(),
                    current: choice.value == select.current,
                    sent: choose(option, &choice.value),
                })
                .collect(),
        },
        fold: None,
    }
}

fn entries(option: &ConfigOption) -> Vec<Entry> {
    match &option.value {
        ConfigValue::Boolean { value } => vec![Entry {
            label: option.name.clone(),
            description: option.description.clone(),
            current: *value,
            does: Does::Request(set(&option.id, &ConfigSet::Boolean { value: !value })),
            fold: None,
        }],
        ConfigValue::Select(select) if in_category(option, MODE) => inline(option, select),
        ConfigValue::Select(select) => vec![nested(option, select)],
    }
}

fn claude_menu(options: &[ConfigOption], whole: Option<Meter>) -> Option<BarItem> {
    let named = |category: &str| {
        options
            .iter()
            .find(|option| in_category(option, category))
            .map(choice_name)
    };
    let (text, shown) = match (named(MODE), named(MODEL)) {
        (Some(mode), model) => (mode, model),
        (None, Some(model)) => (model, None),
        (None, None) => (choice_name(options.first()?), None),
    };
    let context = whole.map(|meter| Entry {
        label: CONTEXT.to_owned(),
        description: None,
        current: false,
        does: Does::Detail(meter),
        fold: None,
    });
    let picks = options.iter().flat_map(entries).chain(context).collect();
    Some(menu(text, shown, picks))
}

fn menu(text: String, detail: Option<String>, menu: Vec<Entry>) -> BarItem {
    BarItem {
        key: CLAUDE.to_owned(),
        block: Block::Menu(Item {
            text,
            detail,
            tone: None,
            menu,
            more: None,
            placing: None,
        }),
    }
}

fn money(cost: &Cost) -> Money {
    Money {
        amount: cost.amount,
        currency: cost.currency.clone(),
    }
}

fn meter(usage: &Usage, lines: Vec<(String, Cost)>) -> Meter {
    Meter {
        used: usage.used,
        size: usage.size,
        cost: usage.cost.as_ref().map(money),
        breakdown: (!lines.is_empty()).then(|| {
            lines
                .into_iter()
                .map(|(label, cost)| CostLine {
                    label,
                    cost: money(&cost),
                })
                .collect()
        }),
    }
}

fn stop() -> BarItem {
    BarItem {
        key: STOP.to_owned(),
        block: Block::Action(Action {
            label: "Stop".to_owned(),
            request: format!("{PACKAGE}/cancel"),
            payload: json!({}).to_string(),
            strm: None,
            confirm: None,
        }),
    }
}

fn gauges(whole: &Meter) -> [Option<BarItem>; 2] {
    let context = BarItem {
        key: METER.to_owned(),
        block: Block::Meter(Meter {
            cost: None,
            breakdown: None,
            ..whole.clone()
        }),
    };
    let cost = whole.cost.is_some().then(|| BarItem {
        key: COST.to_owned(),
        block: Block::Meter(Meter {
            used: U64(0),
            size: U64(0),
            ..whole.clone()
        }),
    });
    [Some(context), cost]
}

pub fn provider(name: Option<&str>, place: Option<&str>, offered: usize) -> Option<BarItem> {
    (offered > 1).then(|| BarItem {
        key: PROVIDER.to_owned(),
        block: Block::Menu(Item {
            text: name.unwrap_or(AUTOMATIC).to_owned(),
            detail: place.map(ToOwned::to_owned),
            tone: None,
            menu: Vec::new(),
            more: Some(PROVIDER_PICKS.to_owned()),
            placing: None,
        }),
    })
}

pub fn led_by(provider: Option<BarItem>, mut items: Vec<BarItem>) -> Vec<BarItem> {
    if let Some(provider) = provider {
        let at = items
            .iter()
            .take_while(|item| STATUS.contains(&item.key.as_str()))
            .count();
        items.insert(at, provider);
    }
    items
}

pub fn items(
    session: Option<&Session>,
    progress: Option<Progress>,
    running: Option<BarItem>,
    stopping: bool,
    lines: Vec<(String, Cost)>,
    opened: Option<Block>,
) -> Vec<BarItem> {
    let line = opened
        .map(|block| BarItem {
            key: OPENED.to_owned(),
            block,
        })
        .into_iter()
        .chain(
            progress
                .filter(|progress| progress.state != RunState::Idle || progress.counts_to.is_some())
                .map(|progress| BarItem {
                    key: PROGRESS.to_owned(),
                    block: Block::Progress(progress),
                }),
        )
        .collect::<Vec<_>>();
    let Some(session) = session.filter(|session| session.ended.is_none()) else {
        return line;
    };
    let whole = session.usage.as_ref().map(|usage| meter(usage, lines));
    let [context, cost] = whole.as_ref().map_or([None, None], gauges);
    line.into_iter()
        .chain(running)
        .chain(stopping.then(stop))
        .chain(context)
        .chain(claude_menu(&session.options, whole))
        .chain(cost)
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::mozaic_agent::{ConfigChoice, ConfigSelect};
    use mozaic_wit_json::{F64, U64};

    use super::*;

    fn select(id: &str, category: Option<&str>, current: &str) -> ConfigOption {
        let choice = |value: &str, name: &str| ConfigChoice {
            value: value.to_owned(),
            name: name.to_owned(),
            description: None,
            group: None,
        };
        ConfigOption {
            id: id.to_owned(),
            name: if id == "effort" { "Effort" } else { "Model" }.to_owned(),
            description: None,
            category: category.map(ToOwned::to_owned),
            value: ConfigValue::Select(ConfigSelect {
                current: current.to_owned(),
                choices: vec![choice("opus", "Opus 5.5"), choice("high", "High")],
            }),
        }
    }

    fn fast(on: bool) -> ConfigOption {
        ConfigOption {
            id: "fast".to_owned(),
            name: "Fast mode".to_owned(),
            description: Some("Faster output".to_owned()),
            category: Some("model_config".to_owned()),
            value: ConfigValue::Boolean { value: on },
        }
    }

    fn session(options: Vec<ConfigOption>, usage: Option<Usage>) -> Session {
        Session {
            provider: "claude".to_owned(),
            session_id: "s".to_owned(),
            cwd: "/repo".to_owned(),
            agent_version: "2".to_owned(),
            adapter_version: None,
            mode: None,
            modes: Vec::new(),
            steering: true,
            options,
            usage,
            ended: None,
            place: None,
        }
    }

    fn mode() -> ConfigOption {
        let choice = |value: &str, name: &str, description: &str| ConfigChoice {
            value: value.to_owned(),
            name: name.to_owned(),
            description: Some(description.to_owned()),
            group: None,
        };
        ConfigOption {
            id: "mode".to_owned(),
            name: "Mode".to_owned(),
            description: None,
            category: Some("mode".to_owned()),
            value: ConfigValue::Select(ConfigSelect {
                current: "acceptEdits".to_owned(),
                choices: vec![
                    choice("default", "Manual", "Ask before every edit and command"),
                    choice("acceptEdits", "Accept edits", "Edit files without asking"),
                ],
            }),
        }
    }

    fn menu_of(items: &[BarItem]) -> &Item {
        let Some(BarItem {
            block: Block::Menu(menu),
            ..
        }) = items.iter().find(|item| item.key == "claude")
        else {
            panic!("Claude's menu, got {items:?}")
        };
        menu
    }

    fn keys(items: &[BarItem]) -> Vec<&str> {
        items.iter().map(|item| item.key.as_str()).collect()
    }

    fn spent() -> Usage {
        Usage {
            used: U64(580_000),
            size: U64(1_000_000),
            cost: Some(crate::mozaic_agent::Cost {
                amount: F64(0.42),
                currency: "USD".to_owned(),
            }),
        }
    }

    #[test]
    fn claudes_menu_reads_the_mode_and_the_model_and_lists_the_mode_inline_under_a_heading() {
        let open = session(vec![mode(), select("model", Some("model"), "opus")], None);
        let items = items(Some(&open), None, None, false, Vec::new(), None);
        let menu = menu_of(&items);
        assert_eq!(
            (menu.text.as_str(), menu.detail.as_deref()),
            ("Accept edits", Some("Opus 5.5"))
        );
        let labels: Vec<&str> = menu.menu.iter().map(|entry| entry.label.as_str()).collect();
        assert_eq!(labels, ["Mode", "Manual", "Accept edits", "Model"]);
        assert!(matches!(menu.menu[0].does, Does::Heading));
        let current: Vec<bool> = menu.menu[1..3].iter().map(|entry| entry.current).collect();
        assert_eq!(current, [false, true]);
        assert_eq!(
            menu.menu[1].description.as_deref(),
            Some("Ask before every edit and command")
        );
    }

    #[test]
    fn a_model_or_effort_is_a_submenu_marking_the_current_pick_and_showing_it_at_its_end() {
        let open = session(vec![select("effort", Some("thought_level"), "high")], None);
        let items = items(Some(&open), None, None, false, Vec::new(), None);
        let menu = menu_of(&items);
        assert_eq!(menu.text, "High");
        let entry = &menu.menu[0];
        assert_eq!(
            (entry.label.as_str(), entry.description.as_deref()),
            ("Effort", Some("High"))
        );
        let Does::Submenu { value: picks } = &entry.does else {
            panic!("a submenu, got {:?}", entry.does)
        };
        let current: Vec<bool> = picks.iter().map(|pick| pick.current).collect();
        assert_eq!(current, [false, true]);
        assert_eq!(
            picks[0].sent.payload,
            json!({"id": "effort", "value": {"_tag": "choice", "value": "opus"}}).to_string()
        );
    }

    #[test]
    fn a_switch_is_a_checked_entry_that_flips_it() {
        let open = session(vec![mode(), fast(true)], None);
        let items = items(Some(&open), None, None, false, Vec::new(), None);
        let entry = menu_of(&items).menu.last().unwrap();
        assert_eq!((entry.label.as_str(), entry.current), ("Fast mode", true));
        let Does::Request(sent) = &entry.does else {
            panic!("sets the option")
        };
        assert_eq!(
            sent.payload,
            json!({"id": "fast", "value": {"_tag": "boolean", "value": false}}).to_string()
        );
    }

    #[test]
    fn the_context_leads_claudes_menu_and_the_cost_follows_it_with_the_whole_in_the_menu() {
        let open = session(vec![mode()], Some(spent()));
        let lines = vec![(
            "This session".to_owned(),
            crate::mozaic_agent::Cost {
                amount: F64(0.42),
                currency: "USD".to_owned(),
            },
        )];
        let items = items(Some(&open), None, None, false, lines, None);
        assert_eq!(keys(&items), ["context-meter", "claude", "cost"]);
        let Block::Meter(context) = &items[0].block else {
            panic!("a meter, got {:?}", items[0].block)
        };
        assert_eq!((context.used, context.cost.is_none()), (U64(580_000), true));
        let Block::Meter(cost) = &items[2].block else {
            panic!("a meter, got {:?}", items[2].block)
        };
        assert_eq!(
            (cost.size, cost.breakdown.as_ref().map(Vec::len)),
            (U64(0), Some(1))
        );
        let Does::Detail(whole) = &menu_of(&items).menu.last().unwrap().does else {
            panic!("the details")
        };
        assert_eq!((whole.used, whole.cost.is_some()), (U64(580_000), true));
    }

    #[test]
    fn a_session_without_a_price_has_a_context_but_no_cost() {
        let usage = Usage {
            cost: None,
            ..spent()
        };
        let open = session(vec![mode()], Some(usage));
        let items = items(Some(&open), None, None, false, Vec::new(), None);
        assert_eq!(keys(&items), ["context-meter", "claude"]);
    }

    #[test]
    fn an_ended_session_or_none_has_no_menu() {
        let ended = Session {
            ended: Some("the terminal was cleared".to_owned()),
            ..session(vec![fast(false)], None)
        };
        assert!(items(Some(&ended), None, None, false, Vec::new(), None).is_empty());
        assert!(items(None, None, None, false, Vec::new(), None).is_empty());
    }

    fn line() -> Progress {
        Progress {
            state: mozaic_ui::RunState::Working,
            label: "Working".to_owned(),
            reason: None,
            since: None,
            doing: None,
            heard: None,
            quiet_after: None,
            step: None,
            plan: None,
            counts_to: None,
            agent_name: None,
        }
    }

    #[test]
    fn the_status_row_is_the_line_the_chip_and_stop_while_a_turn_runs_and_nothing_idle() {
        let open = session(vec![fast(false)], None);
        let chip = BarItem {
            key: "running".to_owned(),
            block: Block::Text {
                value: "2 running".to_owned(),
            },
        };
        let working = items(
            Some(&open),
            Some(line()),
            Some(chip),
            true,
            Vec::new(),
            None,
        );
        assert_eq!(keys(&working), ["progress", "running", "stop", "claude"]);
        let Block::Action(stop) = &working[2].block else {
            panic!("an action, got {:?}", working[2].block)
        };
        assert_eq!(stop.request, "mozaic:agent/cancel");
        let idle = Progress {
            state: mozaic_ui::RunState::Idle,
            label: "Idle".to_owned(),
            ..line()
        };
        let quiet = items(Some(&open), Some(idle), None, false, Vec::new(), None);
        assert_eq!(keys(&quiet), ["claude"]);
        let counting = Progress {
            state: mozaic_ui::RunState::Idle,
            label: "Restarted".to_owned(),
            counts_to: Some(U64(5_000)),
            ..line()
        };
        let carrying = items(Some(&open), Some(counting), None, false, Vec::new(), None);
        assert_eq!(keys(&carrying), ["progress", "claude"]);
    }

    #[test]
    fn the_provider_leads_the_controls_when_several_are_offered_and_is_answered_with_no_session() {
        let chosen = || provider(Some("Codex"), Some("sandbox ds9-x"), 2);
        let open = session(vec![mode()], Some(spent()));
        let chip = BarItem {
            key: "running".to_owned(),
            block: Block::Text {
                value: "2 running".to_owned(),
            },
        };
        let all = led_by(
            chosen(),
            items(
                Some(&open),
                Some(line()),
                Some(chip),
                true,
                Vec::new(),
                None,
            ),
        );
        assert_eq!(
            keys(&all),
            [
                "progress",
                "running",
                "stop",
                "provider",
                "context-meter",
                "claude",
                "cost"
            ]
        );
        let Block::Menu(menu) = &all[3].block else {
            panic!("a menu, got {:?}", all[3].block)
        };
        assert_eq!(
            (
                menu.text.as_str(),
                menu.detail.as_deref(),
                menu.more.as_deref(),
                menu.menu.len()
            ),
            ("Codex", Some("sandbox ds9-x"), Some("provider-picks"), 0)
        );
        let before = led_by(chosen(), items(None, None, None, false, Vec::new(), None));
        assert_eq!(keys(&before), ["provider"]);
        let automatic = provider(None, None, 2).unwrap();
        let Block::Menu(menu) = &automatic.block else {
            panic!("a menu")
        };
        assert_eq!(menu.text, "Automatic");
    }

    #[test]
    fn the_provider_is_hidden_when_only_one_is_offered() {
        assert!(provider(Some("Claude"), None, 1).is_none());
        assert!(provider(Some("Claude"), None, 0).is_none());
        let open = session(vec![mode()], None);
        let bare = led_by(
            provider(Some("Claude"), None, 1),
            items(Some(&open), None, None, false, Vec::new(), None),
        );
        assert_eq!(keys(&bare), ["claude"]);
    }

    #[test]
    fn the_line_stays_when_the_session_ended() {
        let ended = Session {
            ended: Some("gone".to_owned()),
            ..session(vec![fast(false)], None)
        };
        let kept = items(Some(&ended), Some(line()), None, true, Vec::new(), None);
        assert_eq!(kept.len(), 1);
        assert!(matches!(kept[0].block, Block::Progress(_)));
    }
}
