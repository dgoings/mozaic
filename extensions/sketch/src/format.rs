use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

use crate::shape::{Case, Def, Field, Named, Shapes, Ty};
use crate::{LARGEST, MOST_BLOCKS};

const INTRO: &str = r#"# Sketch files

A sketch is a JSON file of Mozaic's blocks, which a Sketch panel draws and draws again each time the file is saved. Show one with `sketch_show`: give it the file's absolute `path`, or the JSON itself as `sketch`, which Mozaic saves as a recent sketch, answering where. Change the sketch by editing that file. `sketch_show` and the panel's banner name each problem at its place in the file, such as `blocks[3].facts.title`.

Name a sketch file `<name>.sketch.json`. A project keeps its sketches in `.mozaic/sketches/`.

## The file

```json
{
  "sketch": 1,
  "title": "How a right-click reaches an extension",
  "blocks": [
    { "markdown": "A right-click asks every extension's **selection actions**." },
    { "graph": { "label": "The path", "nodes": [
      { "id": "click", "label": "Right-click", "detail": "in any panel" },
      { "id": "menu", "label": "Text menu" }
    ], "edges": [{ "from": "click", "to": "menu" }] } },
    { "table": { "columns": ["Step", "Where"], "rows": [["Right-click", "TextMenuHost"], ["Send", "sentTo"]] } },
    { "code": { "text": "[[selection-action]]\nlabel = \"Prompt…\"", "language": "toml" } }
  ]
}
```

- `sketch`: 1, the format's version. It can be left out.
- `title`: the panel's name. Left out, it's the file's name.
- `blocks`: what the panel draws, top to bottom.
"#;

const BLOCKS: &str = r#"
## Blocks

Each block is an object naming one block and holding what it draws, such as `{ "heading": "Health" }` or `{ "code": { "text": "fn main() {}", "language": "rust" } }`. An `"id"` beside the name names the block, such as `{ "id": "ports", "facts": { … } }`.

Write names as they're written here, such as `fold-in-front`. A field left out is filled where it can be: an optional one is left empty, a list is empty, true or false is false, a number is 0, and a choice is its first. Text can't be left out. A `payload` can be written as an object, and text as a number. Anything Mozaic doesn't know is a problem, and a block with a problem isn't drawn until it's fixed.

Buttons send their `request`, named in full such as `mozaic:file/show`, on the sketch's panel unless `strm` names another.
"#;

const REMEMBERING: &str = r#"
## Picks that are remembered

A checklist, a dropdown, or tabs can remember what you pick, so the sketch draws it that way again after a restart and a click draws at once. Give it a `state` name, and Mozaic keeps the value under that name for this file:

```json
{
  "state": { "ready": ["redirect"], "env": "dev" },
  "blocks": [
    { "picks": { "state": "ready", "label": "Ready when", "many": true, "options": [
      { "value": "redirect", "label": "Sign-in redirects", "description": "No loop back to the sign-in page" },
      { "value": "health", "label": "Health is green" }
    ] } },
    { "choice": { "state": "env", "label": "Environment", "options": [
      { "value": "dev", "label": "Dev", "blocks": [{ "text": "The local stack" }] },
      { "value": "prod", "label": "Prod", "blocks": [{ "text": "Real data" }] }
    ] } }
  ]
}
```

- `picks` (with `state`): options picked with checkboxes, or radio buttons unless `many` is true. Its `label` and each option's `description` can be left out.
- `choice` and `tabs` (with `state`): a dropdown or a row of tabs, one option picked. An option's `blocks` are drawn right after the block while that option is picked, so tabs and dropdowns switch what the sketch shows.
- `state` at the top: what each name holds before anyone has picked: a list of option values for `picks`, one option's value for `choice` and `tabs`. Left out, `picks` starts with nothing picked and `choice` and `tabs` with their first option.
- Every name in the top `state` must be some block's `state`, and a block's options are all it can remember.

A `picks`, `choice`, or `tabs` written without `state` is the plain block, whose `sent` request you write yourself.

### Notes and Send my picks

Every block with a `state` is followed by an Add a note… button, so the person can say why or what they'd change, and the note shows under it. When a sketch you made from a terminal has at least one block with a `state`, Mozaic ends it with a Send my picks button, which sends every pick, in order, with its note, to you as a prompt such as:

```
My picks in “Seven design calls”:
1. Long command output: A · The last lines (recommended)
2. Status on the List's rows: B · A second line. Note: only for terminals
```

Once sent, the button is replaced by a line saying what was sent, what the agent did with it (started on it, added it to the turn it was in, or will read it after its current turn), and when (the window shows the time in the Mac's time zone), with a chip for the terminal, which stays where it is. The send buttons and this line show on the review, the last step, only. When the person changes a pick or a note after that, the button comes back as Send N changes and sends only what changed, each with the pick it replaces, such as `changed from A to B`. A Send and close button beside it sends the same and then closes the panel; the sketch stays in Recent sketches and shows the same line when it is opened again.

So give every choice you want an answer to a `state`, put a `heading` above it that says the question (a leading number such as `2. ` is dropped), write each option's `label` so it reads alone, and expect the picks to arrive as a prompt. You add neither button: don't write your own Send or note buttons.

### Prototypes and panels

There are two kinds of sketch. A **panel** has no `state`, and is drawn as a page, top to bottom. A **prototype** has at least one `picks`, `choice`, or `tabs` with a `state`, and asks one question at a time, as your own questions to the person do:

- A row over it has a chip for each question, marked once answered, and a last one for the review. The person can jump to any of them.
- A question is the blocks since the one before it, then its options listed with each `label` and `description`, then the blocks of the option picked, then Add a note…, then Back and Next.
- The review lists each question with what was picked and its note, then any blocks after the last question, then Send my picks.

So write each decision as a `heading` and a sentence saying what is being decided, followed by its `picks`, `choice`, or `tabs`. An option's `blocks` are its preview, shown while it is picked, so put the picture or the explanation of that option there, not above the question. Blocks before the first question show on its step, and blocks after the last show on the review. Give a question a short `label`, since it names its chip, or it takes its heading. Settings → Files and sketches → Prototypes can switch a person to every question at once.

## Buttons that run in a terminal

A button can't know a terminal's panel, so it names a folder. Give an `action`, `primary`, `back`, or `ask` a `terminal`, such as `"~/source/acme/acme-stack"`: its request goes to the terminal open in that folder, or in a folder inside it, in the sketch's own workspace first. Without a terminal there, the button isn't drawn and the banner says so, and it's drawn once one opens.

```json
{ "terminal": "~/source/acme/acme-stack", "blocks": [
  { "action": { "label": "Restart finance-ui", "request": "mozaic:terminal/run", "payload": { "command": "acme restart finance-ui" } } },
  { "ask": { "label": "Ask Claude to…", "asked": { "request": "mozaic:agent/prompt", "payload": {}, "field": "text", "placeholder": "fix the sign-in loop" } } }
] }
```

- `terminal` at the top is the terminal for every button whose request is `mozaic:terminal/…` or `mozaic:agent/…`. A button's own `terminal` wins, and a button that already has a `strm` can't have one.
- `mozaic:terminal/run` types its `command` into the terminal's shell. `mozaic:agent/prompt` sends the typed text, as `text`, to the Claude in that terminal; its `cwd` is the terminal's folder unless the payload gives one.
- A sketch that came with a project, rather than one Claude drew or you keep for yourself, asks before an action runs in a terminal.
"#;

const PICTURES: &str = r#"
## Pictures
An `image` shows a picture from a file: `{ "image": { "path": "shots/bar.png", "alt": "The sketch bar over a drawing", "caption": "Claude's sketch, tinted", "width": 480 } }`. Only `path` and `alt` are needed, and `alt` says what the picture shows for people who can't see it.
- `path` is a PNG, JPEG, GIF, or SVG file of at most 5 MB, relative to the sketch file, or a full path. It must be inside the sketch file's folder or its project, the repo it belongs to, and it can't go through a link. For a sketch from `sketch_show`'s `sketch` JSON, that folder is Mozaic's own, so save the pictures in the project and name them by full path, or save the sketch file yourself beside its pictures and show its `path`.
- The picture is drawn as wide as the panel, and never larger than it is, unless `width` gives a width in pixels. Click it to open it full size. An SVG is drawn as a picture, so it runs no script.
- A missing, oversized, or misplaced file is named in the banner at its `path`, and the picture isn't drawn. A sketch shows its first 24 pictures, 20 MB in all, and draws again when its own file is saved, not when a picture's changes.
"#;
const PARTS: &str = "\n## Parts of blocks\n\nWhat the blocks' fields hold, by name.\n";

fn article(name: &str) -> &'static str {
    if name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

fn described(ty: &Ty, shapes: &Shapes) -> String {
    match ty {
        Ty::Named(name) if !is_enum(name, shapes) => format!("{} `{name}`", article(name)),
        Ty::Bool | Ty::String | Ty::Named(_) => listed(ty, shapes),
        Ty::U8 | Ty::U16 | Ty::U32 | Ty::U64 | Ty::S8 | Ty::S16 | Ty::S32 | Ty::S64 => {
            "a whole number".to_owned()
        }
        Ty::F32 | Ty::F64 => "a number".to_owned(),
        Ty::Char => "one letter".to_owned(),
        Ty::Option(inner) => described(inner, shapes),
        Ty::List(item) => format!("a list of {}", listed(item, shapes)),
        Ty::Tuple(items) => format!(
            "a list of {}",
            items
                .iter()
                .map(|item| described(item, shapes))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

fn is_enum(name: &str, shapes: &Shapes) -> bool {
    matches!(
        shapes.named(name).map(|named| &named.def),
        Some(Def::Enum(_))
    )
}

fn listed(ty: &Ty, shapes: &Shapes) -> String {
    match ty {
        Ty::Bool => "true or false".to_owned(),
        Ty::U8 | Ty::U16 | Ty::U32 | Ty::U64 | Ty::S8 | Ty::S16 | Ty::S32 | Ty::S64 => {
            "whole numbers".to_owned()
        }
        Ty::F32 | Ty::F64 => "numbers".to_owned(),
        Ty::Char => "letters".to_owned(),
        Ty::String => "text".to_owned(),
        Ty::Option(inner) => listed(inner, shapes),
        Ty::List(item) => format!("lists of {}", listed(item, shapes)),
        Ty::Tuple(items) => format!(
            "lists of {}",
            items
                .iter()
                .map(|item| listed(item, shapes))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Ty::Named(name) => match shapes.named(name).map(|named| &named.def) {
            Some(Def::Enum(cases)) => format!(
                "one of {}",
                cases
                    .iter()
                    .map(|case| format!("`{}`", case.name))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            _ => format!("`{name}`"),
        },
    }
}

fn grouped(number: usize) -> String {
    if number < 1000 {
        number.to_string()
    } else {
        format!("{},{:03}", grouped(number / 1000), number % 1000)
    }
}

fn said(doc: Option<&str>) -> String {
    doc.map(|doc| doc.split_whitespace().collect::<Vec<_>>().join(" "))
        .unwrap_or_default()
}

fn field_line(text: &mut String, field: &Field, shapes: &Shapes) {
    let optional = if matches!(field.ty, Ty::Option(_)) {
        ", optional"
    } else {
        ""
    };
    let doc = said(field.doc.as_deref());
    let _ = write!(
        text,
        "- `{}` ({}{optional})",
        field.name,
        described(&field.ty, shapes)
    );
    if !doc.is_empty() {
        let _ = write!(text, ": {doc}");
    }
    text.push('\n');
}

fn paragraph(text: &mut String, doc: Option<&str>) {
    let doc = said(doc);
    if !doc.is_empty() {
        let _ = writeln!(text, "{doc}\n");
    }
}

fn record_of<'t, 's>(ty: &'t Ty, shapes: &'s Shapes) -> Option<(&'t str, &'s Named, &'s [Field])> {
    let Ty::Named(name) = ty else {
        return None;
    };
    let named = shapes.named(name)?;
    match &named.def {
        Def::Record(fields) => Some((name, named, fields)),
        _ => None,
    }
}

fn block(text: &mut String, case: &Case, shapes: &Shapes, printed: &mut BTreeMap<String, String>) {
    let _ = writeln!(text, "\n### `{}`\n", case.name);
    paragraph(text, case.doc.as_deref());
    let Some(ty) = &case.ty else {
        let _ = writeln!(text, "Holds nothing: `\"{}\"`.", case.name);
        return;
    };
    let Some((name, named, fields)) = record_of(ty, shapes) else {
        let _ = writeln!(
            text,
            "`{{ \"{}\": … }}`, holding {}.",
            case.name,
            described(ty, shapes)
        );
        return;
    };
    if let Some(first) = printed.get(name) {
        let _ = writeln!(
            text,
            "`{{ \"{}\": {{ … }} }}`, with the fields of `{first}` above.",
            case.name
        );
        return;
    }
    printed.insert(name.to_owned(), case.name.clone());
    paragraph(text, named.doc.as_deref());
    let _ = writeln!(text, "`{{ \"{}\": {{ … }} }}`, with:\n", case.name);
    for field in fields {
        field_line(text, field, shapes);
    }
}

fn named_in(ty: &Ty, names: &mut BTreeSet<String>) {
    match ty {
        Ty::Named(name) => {
            names.insert(name.clone());
        }
        Ty::Option(inner) | Ty::List(inner) => named_in(inner, names),
        Ty::Tuple(items) => items.iter().for_each(|item| named_in(item, names)),
        _ => {}
    }
}

fn parts(shapes: &Shapes) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for (name, named) in &shapes.types {
        if *name == shapes.root {
            continue;
        }
        match &named.def {
            Def::Record(fields) => fields
                .iter()
                .for_each(|field| named_in(&field.ty, &mut names)),
            Def::Variant(cases) => cases
                .iter()
                .filter_map(|case| case.ty.as_ref())
                .for_each(|ty| named_in(ty, &mut names)),
            Def::Enum(_) => {}
        }
    }
    names.retain(|name| {
        !matches!(
            shapes.named(name).map(|named| &named.def),
            Some(Def::Enum(_)) | None
        )
    });
    names
}

fn part(text: &mut String, name: &str, shapes: &Shapes) {
    let Some(named) = shapes.named(name) else {
        return;
    };
    let _ = writeln!(text, "\n### `{name}`\n");
    paragraph(text, named.doc.as_deref());
    match &named.def {
        Def::Record(fields) => {
            for field in fields {
                field_line(text, field, shapes);
            }
        }
        Def::Variant(cases) => {
            text.push_str("One of:\n\n");
            for case in cases {
                let holds = match &case.ty {
                    Some(ty) => format!(
                        "`{{ \"{}\": … }}`, holding {}",
                        case.name,
                        described(ty, shapes)
                    ),
                    None => format!("`\"{}\"`", case.name),
                };
                let doc = said(case.doc.as_deref());
                if doc.is_empty() {
                    let _ = writeln!(text, "- {holds}");
                } else {
                    let _ = writeln!(text, "- {holds}: {doc}");
                }
            }
        }
        Def::Enum(_) => {}
    }
}

pub fn format(shapes: &Shapes) -> String {
    let mut text = String::from(INTRO);
    let _ = writeln!(
        text,
        "\nA sketch draws its first {} blocks, and a file is at most {} KB.",
        grouped(MOST_BLOCKS),
        LARGEST / 1024
    );
    text.push_str(BLOCKS);
    text.push_str(REMEMBERING);
    text.push_str(PICTURES);
    let mut printed = BTreeMap::new();
    for case in shapes.blocks() {
        block(&mut text, case, shapes, &mut printed);
    }
    text.push_str(PARTS);
    let headed = |name: &String| printed.get(name).is_some_and(|case| case == name);
    for name in parts(shapes).iter().filter(|name| !headed(name)) {
        part(&mut text, name, shapes);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::shapes;

    #[test]
    fn every_block_is_in_the_format() {
        let shapes = shapes();
        let text = format(shapes);
        for case in shapes.blocks() {
            assert!(
                text.contains(&format!("\n### `{}`\n", case.name)),
                "{} isn't in the format",
                case.name
            );
        }
    }

    #[test]
    fn the_format_says_every_choice_gets_a_note_and_the_picks_arrive_as_a_prompt() {
        let text = format(shapes());
        assert!(text.contains("### Notes and Send my picks\n"));
        assert!(text.contains("followed by an Add a note… button"));
        assert!(text.contains("Send my picks button"));
        assert!(text.contains("Send N changes"));
        assert!(text.contains("A Send and close button"));
    }

    #[test]
    fn the_format_names_a_prototype_and_a_panel_and_how_to_write_a_question() {
        let text = format(shapes());
        assert!(text.contains("### Prototypes and panels\n"));
        assert!(text.contains("A **prototype** has at least one"));
        assert!(text.contains("A **panel** has no `state`"));
        assert!(text.contains("An option's `blocks` are its preview"));
    }

    #[test]
    fn a_block_lists_its_fields_and_a_part_its_own() {
        let text = format(shapes());
        assert!(text.contains("### `code`\n\nCode shown as it is"));
        assert!(text.contains("- `language` (text, optional): Its language"));
        assert!(text.contains("\n### `list-entry`\n"));
        assert!(text.contains("- `grouping` (one of `as-given`, `by-workspace`, `by-group`)"));
        assert!(text.contains("- `{ \"request\": … }`, holding a `sent`"));
        assert!(text.contains("- `buttons` (a list of `action`)"));
        assert!(text.contains("- `primary` (an `action`, optional)"));
        assert!(text.contains("`{ \"back\": { … } }`, with the fields of `action` above."));
        assert!(text.contains("its first 2,000 blocks"));
        assert!(text.contains("## Picks that are remembered\n"));
        assert!(text.contains("## Pictures\n"));
        assert!(text.contains("## Buttons that run in a terminal\n"));
        assert!(!text.contains("\n### `action`\n\n- `label`"));
    }
}
