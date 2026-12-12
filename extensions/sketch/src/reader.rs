use serde_json::{Map, Value, json};

use crate::expand::{BLOCKS, IMAGE, STATE, TERMINAL};
use crate::mozaic_sketch::Problem;
use crate::shape::{Case, Def, Field, Shapes, Ty};
use crate::{LARGEST, MOST_BLOCKS};

pub const MOST_PROBLEMS: usize = 50;
const VERSION: u64 = 1;
const KEYS: [&str; 5] = ["sketch", "title", "state", "terminal", "blocks"];
const ID: &str = "id";
const PAYLOAD: &str = "payload";
const TAG: &str = "_tag";
const VALUE: &str = "value";
const FILE: &str = "the file";
const STATE_KEY: &str = "state";
const TERMINAL_KEY: &str = "terminal";
const PICK_REQUEST: &str = "pick";
const CHOOSE_REQUEST: &str = "choose";
const PICKS_KEYS: [&str; 4] = [STATE_KEY, "label", "many", "options"];
const CHOICE_KEYS: [&str; 3] = [STATE_KEY, "label", "options"];
const ACTIONS: [&str; 4] = ["action", "primary", "back", "ask"];
const PATH_KEY: &str = "path";
const NOT_WRITTEN: [&str; 3] = ["content", "format", "load"];
const TERMINAL_REQUESTS: [&str; 2] = ["mozaic:terminal/", "mozaic:agent/"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Remembers {
    Picks { many: bool },
    Choice,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key: String,
    pub options: Vec<String>,
    pub remembers: Remembers,
}

impl Binding {
    pub fn accepts_picks(&self, values: &[String]) -> bool {
        match self.remembers {
            Remembers::Picks { many } => {
                (many || values.len() <= 1)
                    && values.iter().all(|value| self.options.contains(value))
            }
            Remembers::Choice => false,
        }
    }

    pub fn picked(&self, values: &[String]) -> Option<Value> {
        if self.accepts_picks(values) {
            return Some(json!(values));
        }
        match values {
            [chosen] if self.accepts_choice(chosen) => Some(json!(chosen)),
            _ => None,
        }
    }

    pub fn accepts_choice(&self, chosen: &str) -> bool {
        self.remembers == Remembers::Choice && self.options.iter().any(|option| option == chosen)
    }
}

#[derive(Default)]
pub struct Read {
    pub title: Option<String>,
    pub blocks: Option<Vec<Value>>,
    pub problems: Vec<Problem>,
    pub state: Map<String, Value>,
    pub bindings: Vec<Binding>,
    pub wants_terminals: bool,
}

enum Step<'s> {
    Key(&'s str),
    Index(usize),
}

struct Reader<'s> {
    shapes: &'s Shapes,
    path: Vec<Step<'s>>,
    problems: Vec<Problem>,
    unsaid: usize,
    bindings: Vec<Binding>,
    terminal: Option<String>,
    wants_terminals: bool,
}

struct Sketch {
    title: Option<String>,
    state: Map<String, Value>,
    blocks: Vec<Value>,
}

fn problem(at: &str, message: impl Into<String>) -> Problem {
    Problem {
        at: at.to_owned(),
        message: message.into(),
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

fn listed(names: impl IntoIterator<Item = String>) -> String {
    let names: Vec<String> = names.into_iter().collect();
    match names.as_slice() {
        [] => "nothing".to_owned(),
        [one] => one.clone(),
        [first, second] => format!("{first} and {second}"),
        [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
    }
}

fn quoted<'c>(names: impl IntoIterator<Item = &'c str>) -> String {
    listed(names.into_iter().map(|name| format!("`{name}`")))
}

fn taken(object: &mut Map<String, Value>, field: &Field) -> Option<Value> {
    object
        .remove(&field.name)
        .or_else(|| object.remove(&field.key))
        .filter(|value| !value.is_null())
}

impl Field {
    fn named(&self, written: &str) -> bool {
        self.name == written || self.key == written
    }
}

impl Case {
    fn named(&self, written: &str) -> bool {
        self.name == written || self.key == written
    }
}

fn keyed(place: &mut String, key: &str) {
    if !place.is_empty() {
        place.push('.');
    }
    place.push_str(key);
}

fn syntax(error: &serde_json::Error) -> Problem {
    let message = error.to_string();
    let message = message
        .rsplit_once(" at line ")
        .map_or(message.as_str(), |(said, _)| said);
    problem(
        &format!("line {}, column {}", error.line(), error.column()),
        format!("isn't JSON: {message}"),
    )
}

impl<'s> Reader<'s> {
    fn new(shapes: &'s Shapes) -> Self {
        Reader {
            shapes,
            path: Vec::new(),
            problems: Vec::new(),
            unsaid: 0,
            bindings: Vec::new(),
            terminal: None,
            wants_terminals: false,
        }
    }

    fn place(&self, last: Option<&str>) -> String {
        let mut place = String::new();
        for step in &self.path {
            match step {
                Step::Key(name) => keyed(&mut place, name),
                Step::Index(index) => place.push_str(&format!("[{index}]")),
            }
        }
        if let Some(name) = last {
            keyed(&mut place, name);
        }
        if place.is_empty() {
            FILE.to_owned()
        } else {
            place
        }
    }

    fn noted(&mut self, last: Option<&str>, message: impl Into<String>) {
        if self.problems.len() < MOST_PROBLEMS {
            let at = self.place(last);
            self.problems.push(problem(&at, message));
        } else {
            self.unsaid += 1;
        }
    }

    fn wrong(&mut self, message: impl Into<String>) {
        self.noted(None, message);
    }

    fn wrong_at(&mut self, key: &str, message: impl Into<String>) {
        self.noted(Some(key), message);
    }

    fn said(&self) -> usize {
        self.problems.len() + self.unsaid
    }

    fn within<T>(&mut self, step: Step<'s>, read: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(step);
        let read = read(self);
        self.path.pop();
        read
    }

    fn finished(mut self) -> Vec<Problem> {
        if self.unsaid > 0 {
            let more = format!("and {} more problems", self.unsaid);
            self.problems.push(problem(FILE, more));
        }
        self.problems
    }

    fn sketch(&mut self, value: Value) -> Sketch {
        let mut object = match value {
            Value::Object(object) => object,
            other => {
                self.wrong(format!(
                    "expected a sketch, an object such as {{ \"blocks\": [ … ] }}, found {}",
                    kind(&other)
                ));
                return Sketch {
                    title: None,
                    state: Map::new(),
                    blocks: Vec::new(),
                };
            }
        };
        let unknown: Vec<String> = object
            .keys()
            .filter(|key| !KEYS.contains(&key.as_str()))
            .cloned()
            .collect();
        for key in unknown {
            let said = format!(
                "isn't something a sketch has; it has {}",
                listed(KEYS.map(str::to_owned))
            );
            self.wrong_at(&key, said);
        }
        if let Some(version) = object.remove("sketch")
            && version.as_u64() != Some(VERSION)
        {
            self.wrong_at(
                "sketch",
                format!("expected {VERSION}, the format's version"),
            );
        }
        let title = match object.remove("title") {
            None | Some(Value::Null) => None,
            Some(Value::String(title)) => Some(title),
            Some(other) => {
                self.wrong_at("title", format!("expected text, found {}", kind(&other)));
                None
            }
        };
        self.terminal = self.text_at(&mut object, TERMINAL_KEY);
        let state = self.state_of(object.remove(STATE_KEY));
        let blocks = self.within(Step::Key("blocks"), |reader| {
            match object.remove("blocks") {
                Some(Value::Array(blocks)) => reader.blocks(blocks),
                Some(other) => {
                    reader.wrong(format!("expected a list of blocks, found {}", kind(&other)));
                    Vec::new()
                }
                None => {
                    reader.wrong("missing: a sketch draws its blocks");
                    Vec::new()
                }
            }
        });
        let state = self.checked_state(state);
        Sketch {
            title,
            state,
            blocks,
        }
    }

    fn text_at(&mut self, object: &mut Map<String, Value>, key: &str) -> Option<String> {
        match object.remove(key) {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(text),
            Some(other) => {
                self.wrong_at(key, format!("expected text, found {}", kind(&other)));
                None
            }
        }
    }

    fn state_of(&mut self, state: Option<Value>) -> Map<String, Value> {
        let mut kept = Map::new();
        let object = match state {
            None | Some(Value::Null) => return kept,
            Some(Value::Object(object)) => object,
            Some(other) => {
                self.wrong_at(
                    STATE_KEY,
                    format!("expected an object of values, found {}", kind(&other)),
                );
                return kept;
            }
        };
        for (key, value) in object {
            let fine = match &value {
                Value::String(_) => true,
                Value::Array(items) => items.iter().all(Value::is_string),
                _ => false,
            };
            if fine {
                kept.insert(key, value);
            } else {
                self.within(Step::Key(STATE_KEY), |reader| {
                    reader.wrong_at(&key, "expected text, or a list of text for options picked");
                });
            }
        }
        kept
    }

    fn checked_state(&mut self, state: Map<String, Value>) -> Map<String, Value> {
        for key in state.keys() {
            if !self.bindings.iter().any(|binding| &binding.key == key) {
                self.within(Step::Key(STATE_KEY), |reader| {
                    reader.wrong_at(key, "no block remembers this: a `picks`, `choice`, or `tabs` names it as its `state`");
                });
            }
        }
        state
    }

    fn blocks(&mut self, blocks: Vec<Value>) -> Vec<Value> {
        if blocks.len() > MOST_BLOCKS {
            self.wrong(format!(
                "has {} blocks, and a sketch draws its first {MOST_BLOCKS}",
                blocks.len()
            ));
        }
        blocks
            .into_iter()
            .take(MOST_BLOCKS)
            .enumerate()
            .filter_map(|(index, block)| {
                self.within(Step::Index(index), |reader| reader.block(block))
            })
            .collect()
    }

    fn block(&mut self, value: Value) -> Option<Value> {
        let mut object = match value {
            Value::Object(object) => object,
            other => {
                self.wrong(format!(
                    "expected a block, an object such as {{ \"heading\": \"Health\" }}, found {}",
                    kind(&other)
                ));
                return None;
            }
        };
        let before = self.said();
        if let Some(id) = object.remove(ID)
            && !id.is_string()
        {
            self.wrong_at(
                ID,
                format!("expected text naming the block, found {}", kind(&id)),
            );
        }
        let read = self.case(self.shapes.blocks(), "block", object);
        (self.said() == before).then_some(read).flatten()
    }

    fn case(
        &mut self,
        cases: &'s [Case],
        type_name: &str,
        object: Map<String, Value>,
    ) -> Option<Value> {
        if object.len() != 1 {
            let said = if object.is_empty() {
                format!("names no {type_name}")
            } else {
                format!(
                    "names more than one {type_name}: {}",
                    quoted(object.keys().map(String::as_str))
                )
            };
            self.wrong(said);
            return None;
        }
        let (key, payload) = object.into_iter().next()?;
        let Some(case) = cases.iter().find(|case| case.named(&key)) else {
            self.wrong_at(&key, format!("`{key}` isn't a {type_name} Mozaic draws"));
            return None;
        };
        self.within(Step::Key(&case.name), |reader| {
            if type_name == "block" {
                reader.shaped(case, payload)
            } else {
                reader.tagged(case, Some(payload))
            }
        })
    }

    fn shaped(&mut self, case: &'s Case, payload: Value) -> Option<Value> {
        let remembers = payload
            .as_object()
            .is_some_and(|object| object.contains_key(STATE_KEY));
        match case.name.as_str() {
            "picks" if remembers => self.remembered_picks(case, payload),
            "choice" | "tabs" if remembers => self.remembered_choice(case, payload),
            "image" => self.pictured(case, payload),
            name if ACTIONS.contains(&name) => self.directed(case, payload),
            _ => self.tagged(case, Some(payload)),
        }
    }

    fn unknown_keys(&mut self, object: &Map<String, Value>, allowed: &[&str], what: &str) {
        for key in object.keys().filter(|key| !allowed.contains(&key.as_str())) {
            self.wrong_at(
                key,
                format!(
                    "isn't part of {what}, which has {}",
                    quoted(allowed.iter().copied())
                ),
            );
        }
    }

    fn state_name(&mut self, object: &mut Map<String, Value>) -> Option<String> {
        match object.remove(STATE_KEY) {
            Some(Value::String(name)) if !name.trim().is_empty() => Some(name),
            Some(other) => {
                self.wrong_at(
                    STATE_KEY,
                    format!(
                        "expected the name this remembers its value under, found {}",
                        kind(&other)
                    ),
                );
                None
            }
            None => None,
        }
    }

    fn values_of(value: &Value) -> Vec<String> {
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|option| option.get("value").and_then(Value::as_str))
            .map(str::to_owned)
            .collect()
    }

    fn remembered_picks(&mut self, case: &'s Case, payload: Value) -> Option<Value> {
        let Value::Object(mut object) = payload else {
            return self.tagged(case, Some(payload));
        };
        self.unknown_keys(&object, &PICKS_KEYS, "a checklist that remembers its picks");
        let state = self.state_name(&mut object)?;
        let label = self.text_at(&mut object, "label");
        let many = match object.remove("many") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(many)) => many,
            Some(other) => {
                self.wrong_at(
                    "many",
                    format!("expected true or false, found {}", kind(&other)),
                );
                false
            }
        };
        let options = object.remove("options").unwrap_or(Value::Null);
        let fields = self.record_fields("picks")?;
        let picks = self.record("picks", fields, json!({ "options": options, "many": many }));
        self.bindings.push(Binding {
            key: state.clone(),
            options: Self::values_of(&picks["options"]),
            remembers: Remembers::Picks { many },
        });
        Some(json!({
            TAG: case.key,
            "label": label,
            "picks": picks,
            "chosen": [],
            "sent": { "request": PICK_REQUEST, "payload": json!({ "key": state }).to_string() },
            STATE: state,
        }))
    }

    fn remembered_choice(&mut self, case: &'s Case, payload: Value) -> Option<Value> {
        let Value::Object(mut object) = payload else {
            return self.tagged(case, Some(payload));
        };
        self.unknown_keys(&object, &CHOICE_KEYS, "a choice that remembers its pick");
        let state = self.state_name(&mut object)?;
        let label = object.remove("label").unwrap_or(Value::Null);
        let (options, shown) = self.options_with_blocks(object.remove("options"));
        let fields = self.record_fields("choice")?;
        let read = self.record(
            "choice",
            fields,
            json!({
                "label": label,
                "options": options,
                "chosen": "",
                "sent": { "request": CHOOSE_REQUEST, "payload": json!({ "key": state }).to_string() },
            }),
        );
        let Value::Object(mut read) = read else {
            return None;
        };
        self.bindings.push(Binding {
            key: state.clone(),
            options: Self::values_of(&read["options"]),
            remembers: Remembers::Choice,
        });
        read.insert(TAG.to_owned(), Value::String(case.key.clone()));
        read.insert(STATE.to_owned(), Value::String(state));
        if shown.iter().any(|blocks| !blocks.is_empty()) {
            read.insert(BLOCKS.to_owned(), json!(shown));
        }
        Some(Value::Object(read))
    }

    fn options_with_blocks(&mut self, options: Option<Value>) -> (Value, Vec<Vec<Value>>) {
        let Some(Value::Array(options)) = options else {
            return (options.unwrap_or(Value::Null), Vec::new());
        };
        let mut shown = Vec::with_capacity(options.len());
        let mut plain = Vec::with_capacity(options.len());
        for (index, option) in options.into_iter().enumerate() {
            let Value::Object(mut option) = option else {
                shown.push(Vec::new());
                plain.push(option);
                continue;
            };
            let blocks = match option.remove("blocks") {
                Some(Value::Array(blocks)) => self.within(Step::Key("options"), |reader| {
                    reader.within(Step::Index(index), |reader| {
                        reader.within(Step::Key("blocks"), |reader| reader.blocks(blocks))
                    })
                }),
                Some(Value::Null) | None => Vec::new(),
                Some(other) => {
                    self.within(Step::Key("options"), |reader| {
                        reader.within(Step::Index(index), |reader| {
                            reader.wrong_at(
                                "blocks",
                                format!("expected a list of blocks, found {}", kind(&other)),
                            );
                        });
                    });
                    Vec::new()
                }
            };
            shown.push(blocks);
            plain.push(Value::Object(option));
        }
        (Value::Array(plain), shown)
    }

    fn pictured(&mut self, case: &'s Case, payload: Value) -> Option<Value> {
        let mut payload = payload;
        if let Some(object) = payload.as_object_mut() {
            for key in NOT_WRITTEN {
                if object.remove(key).is_some() {
                    self.wrong_at(
                        key,
                        "isn't written in a sketch, which names its picture with `path`",
                    );
                }
            }
            if !object.get(PATH_KEY).is_some_and(Value::is_string) {
                self.wrong("needs a `path`, the picture's file");
            }
        }
        let mut read = self.tagged(case, Some(payload))?;
        read[IMAGE] = json!({ "path": read[PATH_KEY], "at": self.place(Some(PATH_KEY)) });
        Some(read)
    }

    fn directed(&mut self, case: &'s Case, payload: Value) -> Option<Value> {
        let mut payload = payload;
        let own = match payload.as_object_mut() {
            Some(object) => self.text_at(object, TERMINAL_KEY),
            None => None,
        };
        let mut read = self.tagged(case, Some(payload))?;
        let named_strm = read["strm"].is_string();
        let folder = match own {
            Some(folder) => {
                if named_strm {
                    self.wrong_at(
                        TERMINAL_KEY,
                        "can't go with `strm`, which already names where it goes",
                    );
                }
                Some((folder, self.place(Some(TERMINAL_KEY))))
            }
            None if !named_strm => self
                .terminal
                .clone()
                .filter(|_| Self::asks_a_terminal(&read))
                .map(|folder| (folder, TERMINAL_KEY.to_owned())),
            None => None,
        };
        if let Some((folder, at)) = folder {
            read[TERMINAL] = json!({ "folder": folder, "at": at });
            self.wants_terminals = true;
        }
        Some(read)
    }

    fn asks_a_terminal(read: &Value) -> bool {
        let request = read["request"]
            .as_str()
            .or_else(|| read["asked"]["request"].as_str())
            .unwrap_or_default();
        TERMINAL_REQUESTS
            .iter()
            .any(|prefix| request.starts_with(prefix))
    }

    fn tagged(&mut self, case: &'s Case, payload: Option<Value>) -> Option<Value> {
        let mut tagged = Map::new();
        tagged.insert(TAG.to_owned(), Value::String(case.key.clone()));
        let payload = payload.filter(|value| !value.is_null());
        match (&case.ty, payload) {
            (None, None) => {}
            (None, Some(other)) => self.wrong(format!("takes nothing, found {}", kind(&other))),
            (Some(Ty::Named(name)), payload) if self.record_fields(name).is_some() => {
                let payload = payload.unwrap_or_else(|| Value::Object(Map::new()));
                match self.named(name, payload) {
                    Value::Object(fields) => tagged.extend(fields),
                    _ => return None,
                }
            }
            (Some(ty), Some(payload)) => {
                let value = self.value(ty, payload, None);
                tagged.insert(VALUE.to_owned(), value);
            }
            (Some(ty), None) => match self.filled(ty) {
                Some(value) => {
                    tagged.insert(VALUE.to_owned(), value);
                }
                None => self.wrong("missing what it holds"),
            },
        }
        Some(Value::Object(tagged))
    }

    fn record_fields(&self, name: &str) -> Option<&'s [Field]> {
        match self.shapes.named(name).map(|named| &named.def) {
            Some(Def::Record(fields)) => Some(fields),
            _ => None,
        }
    }

    fn filled(&mut self, ty: &'s Ty) -> Option<Value> {
        match ty {
            Ty::Bool => Some(Value::Bool(false)),
            Ty::U8 | Ty::U16 | Ty::U32 | Ty::S8 | Ty::S16 | Ty::S32 => Some(Value::from(0)),
            Ty::U64 | Ty::S64 => Some(Value::String("0".to_owned())),
            Ty::F32 | Ty::F64 => Some(Value::from(0.0)),
            Ty::Option(_) => Some(Value::Null),
            Ty::List(_) => Some(Value::Array(Vec::new())),
            Ty::String | Ty::Char | Ty::Tuple(_) => None,
            Ty::Named(name) => match self.shapes.named(name).map(|named| &named.def) {
                Some(Def::Enum(cases)) => cases.first().map(|case| Value::String(case.key.clone())),
                Some(Def::Record(_)) => Some(self.named(name, Value::Object(Map::new()))),
                Some(Def::Variant(_)) | None => None,
            },
        }
    }

    fn value(&mut self, ty: &'s Ty, value: Value, field: Option<&str>) -> Value {
        match ty {
            Ty::Bool => match value {
                Value::Bool(_) => value,
                other => self.expected("true or false", &other),
            },
            Ty::U8 => self.whole(value, 0, i128::from(u8::MAX), false),
            Ty::U16 => self.whole(value, 0, i128::from(u16::MAX), false),
            Ty::U32 => self.whole(value, 0, i128::from(u32::MAX), false),
            Ty::U64 => self.whole(value, 0, i128::from(u64::MAX), true),
            Ty::S8 => self.whole(value, i128::from(i8::MIN), i128::from(i8::MAX), false),
            Ty::S16 => self.whole(value, i128::from(i16::MIN), i128::from(i16::MAX), false),
            Ty::S32 => self.whole(value, i128::from(i32::MIN), i128::from(i32::MAX), false),
            Ty::S64 => self.whole(value, i128::from(i64::MIN), i128::from(i64::MAX), true),
            Ty::F32 | Ty::F64 => match value {
                Value::Number(_) => value,
                other => self.expected("a number", &other),
            },
            Ty::Char => match value {
                Value::String(ref text) if text.chars().count() == 1 => value,
                other => self.expected("one letter", &other),
            },
            Ty::String => match value {
                Value::String(_) => value,
                Value::Number(number) => Value::String(number.to_string()),
                Value::Bool(on) => Value::String(on.to_string()),
                Value::Object(_) | Value::Array(_) if field == Some(PAYLOAD) => {
                    Value::String(value.to_string())
                }
                other => self.expected("text", &other),
            },
            Ty::Option(inner) => match value {
                Value::Null => Value::Null,
                value => self.value(inner, value, field),
            },
            Ty::List(item) => match value {
                Value::Array(items) => Value::Array(
                    items
                        .into_iter()
                        .enumerate()
                        .map(|(index, value)| {
                            self.within(Step::Index(index), |reader| {
                                reader.value(item, value, None)
                            })
                        })
                        .collect(),
                ),
                other => self.expected("a list", &other),
            },
            Ty::Tuple(items) => match value {
                Value::Array(values) if values.len() == items.len() => Value::Array(
                    items
                        .iter()
                        .zip(values)
                        .enumerate()
                        .map(|(index, (item, value))| {
                            self.within(Step::Index(index), |reader| {
                                reader.value(item, value, None)
                            })
                        })
                        .collect(),
                ),
                other => self.expected(&format!("a list of {}", items.len()), &other),
            },
            Ty::Named(name) => self.named(name, value),
        }
    }

    fn expected(&mut self, what: &str, found: &Value) -> Value {
        self.wrong(format!("expected {what}, found {}", kind(found)));
        Value::Null
    }

    fn whole(&mut self, value: Value, least: i128, most: i128, wide: bool) -> Value {
        let number = match &value {
            Value::Number(number) => number
                .as_i64()
                .map(i128::from)
                .or_else(|| number.as_u64().map(i128::from)),
            Value::String(text) if wide => text.parse::<i128>().ok(),
            _ => None,
        };
        match number {
            Some(number) if (least..=most).contains(&number) && wide => {
                Value::String(number.to_string())
            }
            Some(number) if (least..=most).contains(&number) => value,
            Some(_) => {
                self.wrong(format!("expected a whole number from {least} to {most}"));
                Value::Null
            }
            None => self.expected("a whole number", &value),
        }
    }

    fn named(&mut self, name: &'s str, value: Value) -> Value {
        let shapes = self.shapes;
        let Some(named) = shapes.named(name) else {
            self.wrong(format!("Mozaic doesn't know `{name}`"));
            return Value::Null;
        };
        match &named.def {
            Def::Record(fields) => self.record(name, fields, value),
            Def::Enum(cases) => match value {
                Value::String(text) => match cases.iter().find(|case| case.named(&text)) {
                    Some(case) => Value::String(case.key.clone()),
                    None => {
                        self.wrong(format!(
                            "`{text}` isn't a {name}; it's one of {}",
                            quoted(cases.iter().map(|case| case.name.as_str()))
                        ));
                        Value::Null
                    }
                },
                other => self.expected(&format!("a {name}, as text"), &other),
            },
            Def::Variant(cases) => match value {
                Value::String(text) => match cases.iter().find(|case| case.named(&text)) {
                    Some(case) if case.ty.is_none() => {
                        self.tagged(case, None).unwrap_or(Value::Null)
                    }
                    _ => {
                        self.wrong(format!(
                            "expected a {name}, an object such as {{ \"{}\": … }}",
                            cases.first().map_or("…", |case| case.name.as_str())
                        ));
                        Value::Null
                    }
                },
                Value::Object(object) => self.case(cases, name, object).unwrap_or(Value::Null),
                other => self.expected(&format!("a {name}"), &other),
            },
        }
    }

    fn record(&mut self, name: &str, fields: &'s [Field], value: Value) -> Value {
        let mut object = match value {
            Value::Object(object) => object,
            other => return self.expected(&format!("a {name}, an object"), &other),
        };
        let unknown: Vec<String> = object
            .keys()
            .filter(|key| !fields.iter().any(|field| field.named(key)))
            .cloned()
            .collect();
        for key in unknown {
            let said = format!(
                "isn't part of a {name}, which has {}",
                quoted(fields.iter().map(|field| field.name.as_str()))
            );
            self.wrong_at(&key, said);
        }
        let mut read = Map::new();
        for field in fields {
            let given = taken(&mut object, field);
            let value = self.within(Step::Key(&field.name), |reader| match given {
                Some(value) => reader.value(&field.ty, value, Some(&field.name)),
                None => reader.filled(&field.ty).unwrap_or_else(|| {
                    reader.wrong("missing");
                    Value::Null
                }),
            });
            read.insert(field.key.clone(), value);
        }
        Value::Object(read)
    }
}

pub fn oversized(size: usize) -> String {
    format!(
        "is {} KB, over the {} KB a sketch can be",
        size.div_ceil(1024),
        LARGEST / 1024
    )
}

pub fn too_large(size: usize) -> Read {
    Read {
        problems: vec![problem(FILE, oversized(size))],
        ..Read::default()
    }
}

pub fn read(shapes: &Shapes, bytes: &[u8]) -> Read {
    if bytes.len() > LARGEST {
        return too_large(bytes.len());
    }
    let value: Value = match serde_json::from_slice(bytes) {
        Ok(value) => value,
        Err(error) => {
            return Read {
                problems: vec![syntax(&error)],
                ..Read::default()
            };
        }
    };
    let mut reader = Reader::new(shapes);
    let Sketch {
        title,
        state,
        blocks,
    } = reader.sketch(value);
    let bindings = std::mem::take(&mut reader.bindings);
    let wants_terminals = reader.wants_terminals;
    Read {
        title,
        blocks: Some(blocks),
        problems: reader.finished(),
        state,
        bindings,
        wants_terminals,
    }
}

#[cfg(test)]
mod tests {
    use mozaic_ui::Block;
    use serde_json::json;

    use super::*;
    use crate::shape::shapes;

    fn read_json(value: &Value) -> Read {
        read(shapes(), value.to_string().as_bytes())
    }

    fn places(read: &Read) -> Vec<(String, String)> {
        read.problems
            .iter()
            .map(|problem| (problem.at.clone(), problem.message.clone()))
            .collect()
    }

    fn sample(shapes: &Shapes, ty: &Ty) -> Value {
        match ty {
            Ty::Bool => json!(true),
            Ty::U8 | Ty::U16 | Ty::U32 | Ty::S8 | Ty::S16 | Ty::S32 => json!(3),
            Ty::U64 | Ty::S64 => json!(7),
            Ty::F32 | Ty::F64 => json!(1.5),
            Ty::Char => json!("x"),
            Ty::String => json!("text"),
            Ty::Option(inner) => sample(shapes, inner),
            Ty::List(item) => json!([sample(shapes, item)]),
            Ty::Tuple(items) => {
                Value::Array(items.iter().map(|item| sample(shapes, item)).collect())
            }
            Ty::Named(name) => match &shapes.named(name).expect("described").def {
                Def::Record(fields) => Value::Object(
                    fields
                        .iter()
                        .map(|field| (field.name.clone(), sample(shapes, &field.ty)))
                        .collect(),
                ),
                Def::Enum(cases) => json!(cases.last().expect("an enum has cases").name),
                Def::Variant(cases) => {
                    let case = cases.first().expect("a variant has cases");
                    match &case.ty {
                        None => json!(case.name),
                        Some(ty) => json!({ case.name.clone(): sample(shapes, ty) }),
                    }
                }
            },
        }
    }

    #[test]
    fn every_block_reads_from_its_short_form_into_a_block_the_window_draws() {
        let shapes = shapes();
        for case in shapes.blocks() {
            let payload = match case.name.as_str() {
                "image" => json!({ "alt": "A render", "path": "render.png" }),
                _ => case
                    .ty
                    .as_ref()
                    .map_or(Value::Null, |ty| sample(shapes, ty)),
            };
            let read = read_json(&json!({ "blocks": [{ case.name.clone(): payload }] }));
            assert_eq!(places(&read), [], "{} didn't read", case.name);
            let mut blocks = read.blocks.expect("the sketch read");
            for block in &mut blocks {
                if let Some(object) = block.as_object_mut() {
                    object.remove(IMAGE);
                }
            }
            let decoded: Vec<Block> = serde_json::from_value(Value::Array(blocks.clone()))
                .unwrap_or_else(|error| panic!("{} read as {blocks:?}: {error}", case.name));
            assert_eq!(decoded.len(), 1);
            assert_eq!(
                serde_json::to_value(&decoded).expect("encodes"),
                Value::Array(blocks)
            );
        }
    }

    #[test]
    fn fields_left_out_are_filled_and_text_is_needed() {
        let read = read_json(&json!({ "blocks": [
            { "listing": { "entries": [{ "row": { "label": "One" } }] } },
            { "graph": { "label": "Flow", "nodes": [], "edges": [{ "from": "a", "to": "b" }] } },
            { "row": { "tone": "ok" } },
        ] }));
        assert_eq!(
            places(&read),
            [("blocks[2].row.label".to_owned(), "missing".to_owned())]
        );
        let blocks = read.blocks.expect("the sketch read");
        assert_eq!(blocks.len(), 2);
        let listing: Block = serde_json::from_value(blocks[0].clone()).expect("a listing");
        let Block::Listing(listing) = listing else {
            panic!("expected a listing");
        };
        assert_eq!(listing.entries[0].row.tone, None);
        assert!(listing.entries[0].actions.is_empty());
        assert!(!listing.fold_in_front);
        assert_eq!(blocks[1]["edges"][0]["style"], "solid");
        assert_eq!(blocks[1]["edges"][0]["faint"], false);
    }

    #[test]
    fn a_bar_a_checklist_a_section_and_an_empty_state_read() {
        let read = read_json(&json!({ "title": "Kit", "blocks": [
            { "bar": { "label": "5-hour limit", "percent": 82, "detail": "resets 2:30pm", "warn-at": 75 } },
            { "checklist": { "checks": [
                { "tone": "ok", "label": "Builds", "chips": ["core"] },
                { "tone": "bad", "label": "Tests", "detail": "2 failing", "chips": [] },
            ] } },
            { "section": { "title": "Changes", "count": "3 files", "folds": 2, "actions": [] } },
            { "empty": { "icon": "bell", "title": "Nothing needs you", "detail": "Questions wait here." } },
        ] }));
        assert_eq!(places(&read), []);
        let blocks = read.blocks.expect("the sketch read");
        let tags: Vec<&str> = blocks
            .iter()
            .map(|block| block["_tag"].as_str().unwrap())
            .collect();
        assert_eq!(tags, ["bar", "checklist", "section", "empty"]);
        assert_eq!(blocks[0]["percent"], 82);
        assert_eq!(blocks[0]["warnAt"], 75);
        assert_eq!(blocks[1]["checks"][1]["detail"], "2 failing");
        assert_eq!(blocks[2]["folds"], 2);
        assert_eq!(blocks[3]["action"], Value::Null);
        for block in &blocks {
            serde_json::from_value::<Block>(block.clone()).expect("a block");
        }
    }

    #[test]
    fn camel_case_names_and_payload_objects_read_too() {
        let read = read_json(&json!({ "title": "Mixed", "blocks": [
            { "fileTree": { "label": "Files", "roots": [], "noRoots": "None yet" } },
            { "id": "open", "action": { "label": "Open", "request": "mozaic:file/show", "payload": { "path": "/tmp/a" } } },
            { "table": { "columns": ["Port"], "rows": [[4201]] } },
        ] }));
        assert_eq!(places(&read), []);
        assert_eq!(read.title.as_deref(), Some("Mixed"));
        let blocks = read.blocks.expect("the sketch read");
        assert_eq!(blocks[0]["_tag"], "fileTree");
        assert_eq!(blocks[0]["noRoots"], "None yet");
        assert_eq!(blocks[1]["payload"], r#"{"path":"/tmp/a"}"#);
        assert_eq!(blocks[2]["rows"][0][0], "4201");
    }

    #[test]
    fn an_unknown_block_or_field_is_a_problem_at_its_place() {
        let read = read_json(&json!({ "variants": [], "blocks": [
            { "heading": "Fine" },
            { "sparkline": [1, 2] },
            { "facts": { "title": "Ports", "facts": [{ "label": "web", "value": "4201", "colour": "red" }] } },
            { "heading": "One", "markdown": "two" },
            { "code": { "text": 3 } },
            { "row": { "label": ["x"] } },
            { "banner": { "tone": "loud", "title": "Hm" } },
            "plain text",
        ] }));
        assert_eq!(
            places(&read),
            [
                ("variants".to_owned(), "isn't something a sketch has; it has sketch, title, state, terminal, and blocks".to_owned()),
                ("blocks[1].sparkline".to_owned(), "`sparkline` isn't a block Mozaic draws".to_owned()),
                ("blocks[2].facts.facts[0].colour".to_owned(), "isn't part of a fact, which has `label`, `value`, `tone`, `quoted`, `detail`, `was`, and `change`".to_owned()),
                ("blocks[3]".to_owned(), "names more than one block: `heading` and `markdown`".to_owned()),
                ("blocks[5].row.label".to_owned(), "expected text, found a list".to_owned()),
                ("blocks[6].banner.tone".to_owned(), "`loud` isn't a tone; it's one of `ok`, `warn`, `bad`, `info`, and `idle`".to_owned()),
                ("blocks[7]".to_owned(), "expected a block, an object such as { \"heading\": \"Health\" }, found text".to_owned()),
            ]
        );
        let blocks = read.blocks.expect("the sketch read");
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[1]["text"], "3");
    }

    #[test]
    fn a_file_that_isnt_json_says_where() {
        let read = read(
            shapes(),
            b"{\n  \"blocks\": [\n    { \"heading\": \"x\" },\n  ]\n}",
        );
        assert!(read.blocks.is_none());
        let [problem] = read.problems.as_slice() else {
            panic!("expected one problem, found {:?}", read.problems);
        };
        assert_eq!(problem.at, "line 4, column 3");
        assert!(
            problem.message.starts_with("isn't JSON: "),
            "{}",
            problem.message
        );
    }

    #[test]
    fn files_over_the_cap_are_refused_and_blocks_over_it_left_out() {
        let large = vec![b' '; LARGEST + 1];
        let refused = read(shapes(), &large);
        assert!(refused.blocks.is_none());
        assert_eq!(
            refused.problems[0].message,
            "is 257 KB, over the 256 KB a sketch can be"
        );
        let many: Vec<Value> = (0..=MOST_BLOCKS).map(|_| json!({ "text": "x" })).collect();
        let read = read_json(&json!({ "blocks": many }));
        assert_eq!(read.blocks.expect("the sketch read").len(), MOST_BLOCKS);
        assert_eq!(read.problems[0].at, "blocks");
    }

    #[test]
    fn problems_stop_at_fifty_and_count_the_rest() {
        let wrong: Vec<Value> = (0..80).map(|_| json!({ "nope": 1 })).collect();
        let read = read_json(&json!({ "blocks": wrong }));
        assert_eq!(read.problems.len(), MOST_PROBLEMS + 1);
        assert_eq!(read.problems[MOST_PROBLEMS].message, "and 30 more problems");
    }

    fn read_blocks(blocks: &Value) -> Read {
        read_json(&json!({ "blocks": blocks }))
    }

    #[test]
    fn a_checklist_that_remembers_reads_into_a_pick_list_sending_its_state() {
        let read = read_json(&json!({
            "state": { "ready": ["redirect"] },
            "blocks": [{ "picks": { "state": "ready", "label": "Ready when", "many": true, "options": [
                { "value": "redirect", "label": "Sign-in redirects" },
                { "value": "health", "label": "Health is green", "description": "acme-health.sh" },
            ] } }],
        }));
        assert_eq!(places(&read), []);
        let blocks = read.blocks.expect("the sketch read");
        let mut plain = blocks.clone();
        plain[0].as_object_mut().expect("a block").remove("_state");
        let decoded: Vec<Block> = serde_json::from_value(Value::Array(plain)).expect("decodes");
        let [Block::Picks(list)] = decoded.as_slice() else {
            panic!("expected a pick list, found {decoded:?}");
        };
        assert_eq!(list.label.as_deref(), Some("Ready when"));
        assert!(list.picks.many);
        assert_eq!(
            list.picks.options[1].description.as_deref(),
            Some("acme-health.sh")
        );
        assert_eq!(list.sent.request, "pick");
        assert_eq!(list.sent.payload, r#"{"key":"ready"}"#);
        assert_eq!(blocks[0]["_state"], "ready");
        assert_eq!(
            read.bindings,
            [Binding {
                key: "ready".to_owned(),
                options: vec!["redirect".to_owned(), "health".to_owned()],
                remembers: Remembers::Picks { many: true },
            }]
        );
        assert!(read.bindings[0].accepts_picks(&["health".to_owned()]));
        assert!(!read.bindings[0].accepts_picks(&["other".to_owned()]));
        assert!(!read.bindings[0].accepts_choice("health"));
    }

    #[test]
    fn a_dropdown_and_tabs_that_remember_keep_the_blocks_under_each_option() {
        let read = read_blocks(&json!([
            { "choice": { "state": "env", "label": "Environment", "options": [
                { "value": "dev", "label": "Dev", "blocks": [{ "text": "Local" }] },
                { "value": "prod", "label": "Prod" },
            ] } },
            { "tabs": { "state": "view", "label": "View", "options": [
                { "value": "a", "label": "A", "blocks": [{ "heading": "One" }, { "nonsense": 1 }] },
            ] } },
        ]));
        assert_eq!(
            places(&read),
            [(
                "blocks[1].tabs.options[0].blocks[1].nonsense".to_owned(),
                "`nonsense` isn't a block Mozaic draws".to_owned()
            )]
        );
        let blocks = read.blocks.expect("the sketch read");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["_tag"], "choice");
        assert_eq!(blocks[0]["sent"]["request"], "choose");
        assert_eq!(blocks[0]["_blocks"][0][0]["value"], "Local");
        assert_eq!(blocks[0]["_blocks"][1], json!([]));
        assert!(read.bindings[0].accepts_choice("prod"));
        assert!(!read.bindings[0].accepts_choice("test"));
    }

    #[test]
    fn what_a_checklist_or_dropdown_remembers_is_checked_at_its_place() {
        let read = read_json(&json!({
            "state": { "ready": ["x"], "typo": "y", "odd": 3 },
            "blocks": [
                { "picks": { "state": "ready", "sent": {}, "options": [{ "value": "x" }] } },
                { "choice": { "state": 4, "label": "L", "options": [] } },
            ],
        }));
        let at: Vec<String> = places(&read).into_iter().map(|(at, _)| at).collect();
        assert_eq!(
            at,
            [
                "state.odd",
                "blocks[0].picks.sent",
                "blocks[0].picks.options[0].label",
                "blocks[1].choice.state",
                "state.typo",
            ]
        );
    }

    #[test]
    fn a_button_names_its_terminal_by_folder_and_the_sketchs_terminal_is_the_default_for_terminal_requests()
     {
        let read = read_json(&json!({
            "terminal": "~/source/acme/acme-stack",
            "blocks": [
                { "action": { "label": "Restart", "request": "mozaic:terminal/run", "payload": { "command": "acme restart finance-ui" } } },
                { "action": { "label": "Open", "request": "mozaic:file/show", "payload": { "path": "/tmp/a" } } },
                { "ask": { "label": "Ask Claude to…", "terminal": "~/other", "asked": { "request": "mozaic:agent/prompt", "payload": {}, "field": "text", "placeholder": "fix it" } } },
                { "action": { "label": "Both", "request": "mozaic:terminal/run", "payload": {}, "terminal": "~/x", "strm": "panel:t" } },
            ],
        }));
        assert_eq!(
            places(&read),
            [(
                "blocks[3].action.terminal".to_owned(),
                "can't go with `strm`, which already names where it goes".to_owned()
            )]
        );
        assert!(read.wants_terminals);
        let blocks = read.blocks.expect("the sketch read");
        assert_eq!(blocks.len(), 3);
        assert_eq!(
            blocks[0]["_terminal"],
            json!({ "folder": "~/source/acme/acme-stack", "at": "terminal" })
        );
        assert!(blocks[0].get("terminal").is_none());
        assert!(blocks[1].get("_terminal").is_none());
        assert_eq!(
            blocks[2]["_terminal"],
            json!({ "folder": "~/other", "at": "blocks[2].ask.terminal" })
        );
    }

    #[test]
    fn a_picture_is_written_with_its_path_and_alt_and_never_with_what_the_sketch_fills_in() {
        let read = read_json(&json!({ "blocks": [
            { "image": { "path": "shots/bar.png", "alt": "The bar", "caption": "Tinted", "width": 480 } },
            { "image": { "alt": "No path" } },
            { "image": { "path": "a.png" } },
            { "image": { "path": "b.png", "alt": "B", "content": "abc", "load": "image" } },
        ] }));
        assert_eq!(
            places(&read),
            [
                (
                    "blocks[1].image".to_owned(),
                    "needs a `path`, the picture's file".to_owned()
                ),
                ("blocks[2].image.alt".to_owned(), "missing".to_owned()),
                (
                    "blocks[3].image.content".to_owned(),
                    "isn't written in a sketch, which names its picture with `path`".to_owned()
                ),
                (
                    "blocks[3].image.load".to_owned(),
                    "isn't written in a sketch, which names its picture with `path`".to_owned()
                ),
            ]
        );
        let blocks = read.blocks.expect("the sketch read");
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0]["caption"], "Tinted");
        assert_eq!(blocks[0]["width"], 480);
        assert_eq!(
            blocks[0][IMAGE],
            json!({ "path": "shots/bar.png", "at": "blocks[0].image.path" })
        );
    }
}
