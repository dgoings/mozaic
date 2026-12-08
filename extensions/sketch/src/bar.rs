use mozaic_ui::{Action, Block, MadeBar};
use serde_json::json;

use crate::mozaic_sketch::{Drawing, Home, SketchOpened};
use crate::names::last_name;

pub const KEEP: &str = "mozaic:sketch/keep";

fn parent_name(path: &str) -> &str {
    path.rsplit_once('/')
        .map_or(path, |(folder, _)| last_name(folder))
}

fn label(opened: &SketchOpened) -> String {
    let file = &opened.file;
    match file.home {
        Home::Yours => "Yours".to_owned(),
        _ if opened.maker.is_some() || matches!(file.home, Home::Recent) => "Claude".to_owned(),
        _ => format!(
            "From {}",
            file.project
                .as_deref()
                .map_or_else(|| parent_name(&file.path), last_name)
        ),
    }
}

fn keeping(opened: &SketchOpened) -> Option<Action> {
    let file = &opened.file;
    let project = file.project.as_deref()?;
    matches!(file.home, Home::Recent).then(|| Action {
        label: format!("Keep in {}", last_name(project)),
        request: KEEP.to_owned(),
        payload: json!({ "path": file.path }).to_string(),
        strm: None,
        confirm: None,
    })
}

pub fn bar(opened: &SketchOpened, drawing: &Drawing) -> Block {
    let file = &opened.file;
    let maker = opened
        .maker
        .clone()
        .filter(|_| !matches!(file.home, Home::Yours));
    Block::Made(MadeBar {
        tinted: maker.is_some() || matches!(file.home, Home::Recent),
        maker,
        label: Some(label(opened)),
        live: true,
        revision: Some(drawing.revision.clone()),
        actions: keeping(opened).into_iter().collect(),
        agent_name: None,
    })
}
