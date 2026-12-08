#[allow(dead_code)]
mod mozaic_todo {
    include!(concat!(env!("OUT_DIR"), "/package.rs"));
}

use mozaic_test::{Rig, Spawned};
use mozaic_todo::{
    Add, AskAgent, Badge, DayTurned, Digest, DigestSet, PACKAGE, Panel, Rank, Ranked, Remove,
    Reopen, Tick, Todo, TodoAdded, TodoDone, TodoFrom, TodoList, Todos, TodosRanked,
};
use mozaic_ui::Block;
use mozaic_wit_json::WitResult;
use mozaic_workspace::TemplateAsked;

fn answered_date(rig: &Rig) {
    let date: Spawned = rig.spawned();
    assert_eq!(date.program, "/bin/date");
    date.send_line("2026-12-08 12:35:10 -0500");
    date.exit(Some(0));
    rig.wait_for::<DayTurned>(PACKAGE, |turned| turned.date == "2026-12-08");
}

fn added(rig: &Rig, text: &str, due: Option<&str>) -> String {
    let add = Add {
        text: text.to_owned(),
        due: due.map(str::to_owned),
        from: Some(TodoFrom::You),
    };
    match rig.request(PACKAGE, &add) {
        WitResult::Ok { value } => value,
        WitResult::Err { value } => panic!("adding {text}: {value}"),
    }
}

fn ranked(ids: &[&str]) -> Rank {
    Rank {
        order: ids
            .iter()
            .map(|id| Ranked {
                id: (*id).to_owned(),
                why: format!("because {id}"),
            })
            .collect(),
    }
}

fn open_texts(rig: &Rig) -> Vec<String> {
    let list: TodoList = rig.query(PACKAGE, &Todos {});
    list.open.into_iter().map(|todo| todo.text).collect()
}

#[test]
#[ignore = "loads the built todo extension, which the real tier builds"]
fn added_ranked_and_digested_todos_show_in_the_app_in_ranked_order() {
    let rig = Rig::new(&["extensions/todo"]);
    answered_date(&rig);
    let rent = added(&rig, "Pay the rent", Some("2026-12-08"));
    let taxes = added(&rig, "  File\ntaxes ", None);
    let milk = added(&rig, "Buy milk", None);
    assert_eq!(added(&rig, "buy MILK", None), milk);
    assert_eq!(rig.facts::<TodoAdded>(PACKAGE).len(), 3);
    assert_eq!(open_texts(&rig), ["Buy milk", "File taxes", "Pay the rent"]);
    assert_eq!(rig.query(PACKAGE, &Badge {}), 1);

    assert_eq!(
        rig.request(PACKAGE, &ranked(&[&rent, "ghost", &milk])),
        WitResult::Ok { value: 2 }
    );
    assert_eq!(
        rig.request(PACKAGE, &ranked(&[&rent, &milk])),
        WitResult::Ok { value: 2 }
    );
    assert_eq!(rig.facts::<TodosRanked>(PACKAGE).len(), 1);
    assert!(matches!(
        rig.request(PACKAGE, &ranked(&["ghost"])),
        WitResult::Err { .. }
    ));
    let digest = Digest {
        text: "Rent is due today.\nThen milk.".to_owned(),
    };
    assert_eq!(rig.request(PACKAGE, &digest), WitResult::Ok { value: () });
    assert_eq!(rig.request(PACKAGE, &digest), WitResult::Ok { value: () });
    assert_eq!(rig.facts::<DigestSet>(PACKAGE).len(), 1);
    let six = Digest {
        text: "1\n2\n3\n4\n5\n6".to_owned(),
    };
    assert!(matches!(rig.request(PACKAGE, &six), WitResult::Err { .. }));

    assert_eq!(open_texts(&rig), ["Pay the rent", "Buy milk", "File taxes"]);
    let panel = rig.query(PACKAGE, &Panel {});
    let Some(Block::Picks(picks)) = panel.iter().find(|block| matches!(block, Block::Picks(_)))
    else {
        panic!("a pick list: {panel:?}");
    };
    let shown: Vec<(&str, &str)> = picks
        .picks
        .options
        .iter()
        .map(|option| {
            (
                option.label.as_str(),
                option.description.as_deref().unwrap_or(""),
            )
        })
        .collect();
    let rent_why = format!("because {rent} · due today");
    let milk_why = format!("because {milk}");
    assert_eq!(
        shown,
        [
            ("Pay the rent", rent_why.as_str()),
            ("Buy milk", milk_why.as_str()),
            ("File taxes", ""),
        ]
    );

    let tick = Tick {
        done: false,
        values: vec![milk.clone(), taxes.clone(), milk.clone()],
    };
    assert_eq!(rig.request(PACKAGE, &tick), WitResult::Ok { value: () });
    assert_eq!(rig.facts::<TodoDone>(PACKAGE).len(), 2);
    assert_eq!(rig.request(PACKAGE, &tick), WitResult::Ok { value: () });
    assert_eq!(rig.facts::<TodoDone>(PACKAGE).len(), 2);
    assert_eq!(open_texts(&rig), ["Pay the rent"]);
    let untick = Tick {
        done: true,
        values: vec![taxes.clone()],
    };
    assert_eq!(rig.request(PACKAGE, &untick), WitResult::Ok { value: () });
    assert_eq!(open_texts(&rig), ["Pay the rent", "Buy milk"]);

    assert_eq!(
        rig.request(PACKAGE, &Remove { id: milk.clone() }),
        WitResult::Ok { value: () }
    );
    assert_eq!(open_texts(&rig), ["Pay the rent"]);
    assert_eq!(
        rig.request(PACKAGE, &Reopen { id: milk }),
        WitResult::Ok { value: () }
    );
    assert_eq!(open_texts(&rig), ["Pay the rent", "Buy milk"]);
}

#[test]
#[ignore = "loads the built todo extension, which the real tier builds"]
fn a_long_list_still_adds_ranks_ticks_and_draws_inside_a_reactors_fuel() {
    let rig = Rig::new(&["extensions/todo"]);
    answered_date(&rig);
    let ids: Vec<String> = (0..1_900)
        .map(|number| format!("seed-{number:05}"))
        .collect();
    for id in &ids {
        let todo = Todo {
            id: id.clone(),
            text: format!("Task {id}"),
            due: None,
            from: TodoFrom::Workflow,
        };
        rig.log(PACKAGE, &TodoAdded { todo });
    }
    let fresh = added(&rig, "One more", None);
    assert_eq!(rig.query(PACKAGE, &Todos {}).open_count, 1_901);
    let order: Vec<&str> = ids
        .iter()
        .rev()
        .map(String::as_str)
        .chain([fresh.as_str()])
        .collect();
    assert_eq!(
        rig.request(PACKAGE, &ranked(&order)),
        WitResult::Ok { value: 1_901 }
    );
    assert_eq!(rig.facts::<TodosRanked>(PACKAGE).len(), 1);
    let tick = Tick {
        done: false,
        values: ids.iter().take(200).cloned().collect(),
    };
    assert_eq!(rig.request(PACKAGE, &tick), WitResult::Ok { value: () });
    assert_eq!(rig.facts::<TodoDone>(PACKAGE).len(), 200);
    let panel = rig.query(PACKAGE, &Panel {});
    assert!(
        panel
            .iter()
            .any(|block| matches!(block, Block::Picks(picks) if picks.picks.options.len() == 100))
    );
    let list = rig.query(PACKAGE, &Todos {});
    assert_eq!(
        (list.open.len(), list.done.len(), list.open_count),
        (100, 50, 1_701)
    );
}

#[test]
#[ignore = "loads the built todo extension, which the real tier builds"]
fn rank_with_agent_opens_a_daily_workspace_with_a_terminal_in_the_agent_folder() {
    let settings = "[extensions.\"mozaic:todo\"]\nagent-folder = \"/home/you/todos\"\n";
    let rig = Rig::with_settings(&["extensions/todo", "extensions/workspace"], settings);
    answered_date(&rig);
    let reply = rig.request(PACKAGE, &AskAgent {});
    let WitResult::Err { value } = reply else {
        panic!("no terminal starts in the rig: {reply:?}");
    };
    assert!(value.contains("terminal hasn't started yet"), "{value}");
    let [asked]: [TemplateAsked; 1] = rig
        .live(mozaic_workspace::PACKAGE)
        .try_into()
        .expect("one workspace opened");
    assert_eq!(asked.template.name, "Daily");
    let [terminal] = asked.template.panels.as_slice() else {
        panic!("one terminal: {:?}", asked.template.panels);
    };
    assert_eq!(terminal.cwd.as_deref(), Some("/home/you/todos"));
}
