use crate::common;

use common::{Client, Daemon, answer_where, ask, built, watch};
use serde_json::{Value, json};

const POOL: &str = "mozaic:workspace";

fn start() -> Daemon {
    let dir = tempfile::tempdir().unwrap();
    let builtins = dir.path().join("builtins");
    std::fs::create_dir_all(&builtins).unwrap();
    for name in ["terminal", "workspace", "canvas"] {
        std::os::unix::fs::symlink(built("extensions").join(name), builtins.join(name)).unwrap();
    }
    Daemon::start_with(dir, |paths| paths.builtins = builtins)
}

fn ok(reply: &Value) -> Value {
    assert_eq!(reply["_tag"], "ok", "{reply}");
    reply["value"].clone()
}

#[tokio::test]
#[ignore = "loads the built workspace and canvas extensions, which the real tier builds"]
async fn a_window_creates_workspaces_fills_them_with_panels_and_reopens_the_last_one() {
    let daemon = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let finance = ok(&ask(
        &mut client,
        1,
        POOL,
        "mozaic:workspace/create-workspace",
        json!({"name": "Finance UI", "glyph": null, "color": null}),
    )
    .await);
    let forms = ok(&ask(
        &mut client,
        2,
        POOL,
        "mozaic:workspace/create-workspace",
        json!({"name": " Forms UI ", "glyph": "F", "color": "teal"}),
    )
    .await);
    for (id, workspace) in [(3, &finance), (4, &forms)] {
        ok(&ask(
            &mut client,
            id,
            POOL,
            "mozaic:workspace/add-panel",
            json!({"workspace": workspace, "panel": "terminal:acme", "kind": "mozaic:terminal"}),
        )
        .await);
    }
    ok(&ask(
        &mut client,
        5,
        POOL,
        "mozaic:workspace/open-workspace",
        json!({"workspace": forms}),
    )
    .await);
    ok(&ask(
        &mut client,
        8,
        POOL,
        "mozaic:workspace/arrange-workspaces",
        json!({"order": [forms, finance]}),
    )
    .await);
    watch(
        &mut client,
        6,
        POOL,
        "mozaic:workspace/workspaces",
        json!({}),
    )
    .await;
    let workspaces = answer_where(&mut client, 6, |_| true).await;
    let names: Vec<(&Value, &Value, &Value)> = workspaces
        .as_array()
        .unwrap()
        .iter()
        .map(|workspace| (&workspace["name"], &workspace["glyph"], &workspace["color"]))
        .collect();
    assert_eq!(
        names,
        [
            (&json!("Forms UI"), &json!("F"), &json!("teal")),
            (&json!("Finance UI"), &json!("◆"), &json!("")),
        ]
    );
    assert_eq!(workspaces[0]["panels"], workspaces[1]["panels"]);
    watch(&mut client, 7, POOL, "mozaic:workspace/opened", json!({})).await;
    assert_eq!(answer_where(&mut client, 7, |_| true).await, forms);
}

#[tokio::test]
#[ignore = "loads the built workspace and canvas extensions, which the real tier builds"]
async fn a_request_that_makes_no_sense_is_refused_and_logs_nothing() {
    let daemon = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let refused = [
        (
            "create-workspace",
            json!({"name": "  ", "glyph": null, "color": null}),
        ),
        ("open-workspace", json!({"workspace": "workspace:nope"})),
        ("arrange-workspaces", json!({"order": ["workspace:nope"]})),
        (
            "remove-panel",
            json!({"workspace": "workspace:nope", "panel": "terminal:1"}),
        ),
    ];
    for (id, (request, payload)) in (1..).zip(refused) {
        let reply = ask(
            &mut client,
            id,
            POOL,
            &format!("mozaic:workspace/{request}"),
            payload,
        )
        .await;
        assert_eq!(reply["_tag"], "err", "{request}: {reply}");
    }
    watch(
        &mut client,
        9,
        POOL,
        "mozaic:workspace/workspaces",
        json!({}),
    )
    .await;
    assert_eq!(answer_where(&mut client, 9, |_| true).await, json!([]));
}

#[tokio::test]
#[ignore = "loads the built workspace and canvas extensions, which the real tier builds"]
async fn a_workspace_canvas_keeps_where_its_panels_camera_and_tabs_were_left() {
    let daemon = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let workspace = "workspace:a";
    ok(&ask(
        &mut client,
        1,
        workspace,
        "mozaic:canvas/place-panel",
        json!({"panel": "terminal:1", "x": -40, "y": 20, "w": 640, "h": 420}),
    )
    .await);
    ok(&ask(
        &mut client,
        2,
        workspace,
        "mozaic:canvas/move-camera",
        json!({"x": 120, "y": -60, "zoom": 80}),
    )
    .await);
    let tiny = ask(
        &mut client,
        3,
        workspace,
        "mozaic:canvas/place-panel",
        json!({"panel": "terminal:1", "x": 0, "y": 0, "w": 20, "h": 20}),
    )
    .await;
    assert_eq!(tiny["_tag"], "err", "{tiny}");
    ok(&ask(
        &mut client,
        4,
        workspace,
        "mozaic:canvas/set-tabs",
        json!({"open": ["terminal:1", "terminal:1"], "active": "terminal:1", "tiling": "grid"}),
    )
    .await);
    let stray = ask(
        &mut client,
        5,
        workspace,
        "mozaic:canvas/set-tabs",
        json!({"open": [], "active": "terminal:1", "tiling": "one"}),
    )
    .await;
    assert_eq!(stray["_tag"], "err", "{stray}");
    ok(&ask(
        &mut client,
        6,
        workspace,
        "mozaic:canvas/place-panels",
        json!({"panels": [
            {"panel": "terminal:1", "x": 0, "y": 60, "w": 640, "h": 420},
            {"panel": "file:2", "x": 680, "y": 60, "w": 720, "h": 460},
        ]}),
    )
    .await);
    let squashed = ask(
        &mut client,
        7,
        workspace,
        "mozaic:canvas/place-panels",
        json!({"panels": [{"panel": "file:2", "x": 0, "y": 0, "w": 720, "h": 4}]}),
    )
    .await;
    assert_eq!(squashed["_tag"], "err", "{squashed}");
    ok(&ask(
        &mut client,
        8,
        workspace,
        "mozaic:canvas/collapse-group",
        json!({"group": "group:1", "collapsed": true}),
    )
    .await);
    ok(&ask(
        &mut client,
        10,
        workspace,
        "mozaic:canvas/show-as",
        json!({"view": "lst"}),
    )
    .await);
    ok(&ask(
        &mut client,
        11,
        workspace,
        "mozaic:canvas/collapse-panel",
        json!({"panel": "terminal:1", "collapsed": true}),
    )
    .await);
    ok(&ask(
        &mut client,
        12,
        workspace,
        "mozaic:canvas/arrange-sections",
        json!({"sections": ["question", "ask"]}),
    )
    .await);
    let doubled = ask(
        &mut client,
        13,
        workspace,
        "mozaic:canvas/arrange-sections",
        json!({"sections": ["ask", "ask"]}),
    )
    .await;
    assert_eq!(doubled["_tag"], "err", "{doubled}");
    watch(&mut client, 9, workspace, "mozaic:canvas/layout", json!({})).await;
    assert_eq!(
        answer_where(&mut client, 9, |_| true).await,
        json!({
            "panels": [
                {"panel": "terminal:1", "x": 0, "y": 60, "w": 640, "h": 420},
                {"panel": "file:2", "x": 680, "y": 60, "w": 720, "h": 460},
            ],
            "camera": {"x": 120, "y": -60, "zoom": 80},
            "tabs": {"open": ["terminal:1"], "active": "terminal:1", "tiling": "grid"},
            "collapsed": ["group:1"],
            "view": "lst",
            "collapsedPanels": ["terminal:1"],
            "sections": ["question", "ask"],
            "split": null,
        })
    );
}

async fn groups(client: &mut Client, id: u32) -> Value {
    watch(client, id, POOL, "mozaic:workspace/workspaces", json!({})).await;
    answer_where(client, id, |_| true).await[0]["groups"].clone()
}

async fn grouping(client: &mut Client, id: u32, name: &str, payload: Value) -> Value {
    ask(
        client,
        id,
        POOL,
        &format!("mozaic:workspace/{name}"),
        payload,
    )
    .await
}

#[tokio::test]
#[ignore = "loads the built workspace and canvas extensions, which the real tier builds"]
async fn panels_group_one_group_each_named_and_colored_and_refuse_what_makes_no_sense() {
    let daemon = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let workspace = ok(&grouping(
        &mut client,
        1,
        "create-workspace",
        json!({"name": "Finance UI", "glyph": null, "color": null}),
    )
    .await);
    for (id, panel) in (2..).zip(["terminal:1", "terminal:2", "file:3"]) {
        let payload = json!({"workspace": workspace, "panel": panel, "kind": "mozaic:terminal"});
        ok(&grouping(&mut client, id, "add-panel", payload).await);
    }
    let pair =
        json!({"workspace": workspace, "panels": ["terminal:1", "terminal:2"], "name": null});
    let first = ok(&grouping(&mut client, 10, "make-group", pair).await);
    let lone = json!({"workspace": workspace, "panels": ["file:3"], "name": "Docs"});
    let second = ok(&grouping(&mut client, 11, "make-group", lone).await);
    assert_eq!(
        groups(&mut client, 12).await,
        json!([
            {"group": first, "name": "Group 1", "color": "", "panels": ["terminal:1", "terminal:2"]},
            {"group": second, "name": "Docs", "color": "", "panels": ["file:3"]},
        ])
    );
    let changes = [
        (
            "join-group",
            json!({"workspace": workspace, "group": first, "panels": ["file:3"]}),
        ),
        (
            "rename-group",
            json!({"workspace": workspace, "group": first, "name": " Acme stack "}),
        ),
        (
            "color-group",
            json!({"workspace": workspace, "group": first, "color": "pink"}),
        ),
        (
            "leave-group",
            json!({"workspace": workspace, "panel": "terminal:1"}),
        ),
    ];
    for (id, (name, payload)) in (20..).zip(changes) {
        ok(&grouping(&mut client, id, name, payload).await);
    }
    let refused = [
        (
            "make-group",
            json!({"workspace": workspace, "panels": ["terminal:9"], "name": null}),
        ),
        (
            "make-group",
            json!({"workspace": workspace, "panels": [], "name": null}),
        ),
        (
            "join-group",
            json!({"workspace": workspace, "group": second, "panels": ["terminal:1"]}),
        ),
        (
            "rename-group",
            json!({"workspace": workspace, "group": first, "name": "  "}),
        ),
        (
            "color-group",
            json!({"workspace": workspace, "group": first, "color": "  "}),
        ),
        (
            "leave-group",
            json!({"workspace": workspace, "panel": "terminal:1"}),
        ),
        (
            "unlink-group",
            json!({"workspace": workspace, "group": "group:nope"}),
        ),
    ];
    for (id, (name, payload)) in (30..).zip(refused) {
        let reply = grouping(&mut client, id, name, payload.clone()).await;
        assert_eq!(reply["_tag"], "err", "{name} {payload}: {reply}");
    }
    assert_eq!(
        groups(&mut client, 40).await,
        json!([{"group": first, "name": "Acme stack", "color": "pink", "panels": ["terminal:2", "file:3"]}])
    );
    let unlink = json!({"workspace": workspace, "group": first});
    ok(&grouping(&mut client, 41, "unlink-group", unlink).await);
    assert_eq!(groups(&mut client, 42).await, json!([]));
}

#[tokio::test]
#[ignore = "loads the built workspace and canvas extensions, which the real tier builds"]
async fn a_panel_links_only_to_a_terminal_in_some_workspace() {
    let daemon = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let workspace = ok(&grouping(
        &mut client,
        1,
        "create-workspace",
        json!({"name": "Finance UI", "glyph": null, "color": null}),
    )
    .await);
    for (id, (panel, kind)) in
        (2..).zip([("terminal:1", "mozaic:terminal"), ("file:2", "mozaic:file")])
    {
        let payload = json!({"workspace": workspace, "panel": panel, "kind": kind});
        ok(&grouping(&mut client, id, "add-panel", payload).await);
    }
    ok(&grouping(
        &mut client,
        10,
        "link-panel",
        json!({"panel": "file:2", "terminal": "terminal:1"}),
    )
    .await);
    let refused = [
        json!({"panel": "file:2", "terminal": "file:2"}),
        json!({"panel": "file:9", "terminal": "terminal:1"}),
        json!({"panel": "file:2", "terminal": "terminal:9"}),
    ];
    for (id, payload) in (11..).zip(refused) {
        let reply = grouping(&mut client, id, "link-panel", payload.clone()).await;
        assert_eq!(reply["_tag"], "err", "{payload}: {reply}");
    }
    watch(&mut client, 20, POOL, "mozaic:workspace/links", json!({})).await;
    assert_eq!(
        answer_where(&mut client, 20, |_| true).await,
        json!([{"panel": "file:2", "terminal": "terminal:1"}])
    );
}

#[tokio::test]
#[ignore = "loads the built workspace and canvas extensions, which the real tier builds"]
async fn a_template_asked_for_reaches_the_window_and_one_without_a_name_is_refused() {
    let daemon = start();
    let mut client = Client::connect(&daemon.paths.socket()).await.unwrap();
    let template = |name: &str| {
        json!({
            "name": name,
            "glyph": null,
            "color": null,
            "panels": [{"id": "here", "kind": "mozaic:terminal", "cwd": "/tmp", "run": null, "path": null, "view": null}],
            "groups": [],
            "places": [],
            "collapsed": [],
            "collapsedGroups": [],
            "view": null,
        })
    };
    let refused = ask(
        &mut client,
        1,
        POOL,
        "mozaic:workspace/open-template",
        json!({"template": template(" ")}),
    )
    .await;
    assert_eq!(refused["_tag"], "err", "{refused}");
    watch(
        &mut client,
        3,
        POOL,
        "mozaic:workspace/workspaces",
        json!({}),
    )
    .await;
    answer_where(&mut client, 3, |_| true).await;
    let mut asker = Client::connect(&daemon.paths.socket()).await.unwrap();
    let opened = ask(
        &mut asker,
        2,
        POOL,
        "mozaic:workspace/open-template",
        json!({"template": template("Extension: git")}),
    )
    .await;
    ok(&opened);
    let asked = client
        .until(|message| match message {
            mozaic_window::ToWindow::Live(live)
                if live.typ == "mozaic:workspace/template-asked" && live.strm == POOL =>
            {
                Some(serde_json::from_str::<Value>(&live.payload).unwrap())
            }
            _ => None,
        })
        .await;
    assert_eq!(asked["template"], template("Extension: git"));
}
