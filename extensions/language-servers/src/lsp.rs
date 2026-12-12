use serde_json::{Value, json};

use crate::mozaic_language_servers::{Problem, Severity};

pub const MOST_PROBLEMS: usize = 200;

pub fn uri_of(path: &str) -> String {
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_' | b'~' => {
                uri.push(char::from(byte));
            }
            byte => uri.push_str(&format!("%{byte:02X}")),
        }
    }
    uri
}

pub fn path_of(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    let bytes = rest.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes.get(at + 1..at + 3).and_then(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        });
        match (bytes[at], hex) {
            (b'%', Some(byte)) => {
                decoded.push(byte);
                at += 3;
            }
            (byte, _) => {
                decoded.push(byte);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).ok()
}

pub fn request(id: i64, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

pub fn notification(method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "method": method, "params": params})
}

pub fn result(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub fn initialize(id: i64, folder: &str) -> Value {
    let name = folder.rsplit('/').next().unwrap_or(folder);
    request(
        id,
        "initialize",
        json!({
            "processId": null,
            "clientInfo": {"name": "Mozaic"},
            "rootUri": uri_of(folder),
            "rootPath": folder,
            "workspaceFolders": [{"uri": uri_of(folder), "name": name}],
            "capabilities": {
                "general": {"positionEncodings": ["utf-16"]},
                "workspace": {"workspaceFolders": true, "configuration": true},
                "textDocument": {
                    "synchronization": {"didSave": true},
                    "publishDiagnostics": {"relatedInformation": false},
                    "hover": {"contentFormat": ["markdown", "plaintext"]},
                    "definition": {"linkSupport": true}
                }
            }
        }),
    )
}

pub fn initialized() -> Value {
    notification("initialized", json!({}))
}

pub fn did_open(path: &str, language_id: &str, version: i64, text: &str) -> Value {
    notification(
        "textDocument/didOpen",
        json!({"textDocument": {
            "uri": uri_of(path), "languageId": language_id, "version": version, "text": text
        }}),
    )
}

pub fn did_change(path: &str, version: i64, text: &str) -> Value {
    notification(
        "textDocument/didChange",
        json!({
            "textDocument": {"uri": uri_of(path), "version": version},
            "contentChanges": [{"text": text}]
        }),
    )
}

pub fn did_save(path: &str) -> Value {
    notification(
        "textDocument/didSave",
        json!({"textDocument": {"uri": uri_of(path)}}),
    )
}

pub fn did_close(path: &str) -> Value {
    notification(
        "textDocument/didClose",
        json!({"textDocument": {"uri": uri_of(path)}}),
    )
}

pub fn answer_to_server(method: &str, params: &Value) -> Value {
    match method {
        "workspace/configuration" => {
            let asked = params["items"].as_array().map_or(0, Vec::len);
            Value::Array(vec![Value::Null; asked])
        }
        _ => Value::Null,
    }
}

pub fn published(params: &Value) -> Option<(String, Vec<Problem>)> {
    let path = path_of(params["uri"].as_str()?)?;
    let problems = params["diagnostics"]
        .as_array()?
        .iter()
        .filter_map(problem)
        .take(MOST_PROBLEMS)
        .collect();
    Some((path, problems))
}

fn problem(found: &Value) -> Option<Problem> {
    let severity = match found["severity"].as_u64().unwrap_or(1) {
        1 => Severity::Error,
        2 => Severity::Warning,
        3 => Severity::Information,
        _ => return None,
    };
    let start = &found["range"]["start"];
    Some(Problem {
        severity,
        line: u32::try_from(start["line"].as_u64()? + 1).ok()?,
        column: u32::try_from(start["character"].as_u64().unwrap_or(0) + 1).ok()?,
        message: found["message"].as_str()?.to_owned(),
        code: code_of(&found["code"]),
    })
}

fn code_of(code: &Value) -> Option<String> {
    match code {
        Value::String(text) if !text.is_empty() => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_a_file_uri_with_what_isnt_plain_escaped_and_back_again() {
        let path = "/Users/me/My Code/résumé #1.ts";
        let uri = uri_of(path);
        assert_eq!(uri, "file:///Users/me/My%20Code/r%C3%A9sum%C3%A9%20%231.ts");
        assert_eq!(path_of(&uri).as_deref(), Some(path));
        assert_eq!(path_of("file:///a/b%2.rs").as_deref(), Some("/a/b%2.rs"));
        assert_eq!(path_of("https://x/y"), None);
    }

    #[test]
    fn the_server_is_told_the_folder_and_that_columns_are_utf16() {
        let message = initialize(1, "/work/My App");
        assert_eq!(message["method"], "initialize");
        assert_eq!(message["params"]["rootUri"], "file:///work/My%20App");
        assert_eq!(message["params"]["workspaceFolders"][0]["name"], "My App");
        assert_eq!(
            message["params"]["capabilities"]["general"]["positionEncodings"],
            json!(["utf-16"])
        );
    }

    #[test]
    fn what_a_server_asks_of_its_client_is_answered_so_it_never_waits() {
        let asked = json!({"items": [{"section": "a"}, {"section": "b"}]});
        assert_eq!(
            answer_to_server("workspace/configuration", &asked),
            json!([null, null])
        );
        assert_eq!(
            answer_to_server("client/registerCapability", &json!({})),
            Value::Null
        );
    }

    #[test]
    fn diagnostics_become_problems_with_columns_from_one_and_hints_left_out() {
        let params = json!({"uri": "file:///w/a.cs", "diagnostics": [
            {"severity": 2, "code": "CS8602", "message": "Dereference of a possibly null reference",
             "range": {"start": {"line": 2, "character": 27}, "end": {"line": 2, "character": 33}}},
            {"severity": 1, "code": 308, "message": "mismatched types",
             "range": {"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 1}}},
            {"message": "no severity means an error",
             "range": {"start": {"line": 4, "character": 1}, "end": {"line": 4, "character": 2}}},
            {"severity": 4, "message": "unused",
             "range": {"start": {"line": 5, "character": 0}, "end": {"line": 5, "character": 2}}},
            {"severity": 3, "message": "no range"}
        ]});
        let (path, problems) = published(&params).unwrap();
        assert_eq!(path, "/w/a.cs");
        assert_eq!(problems.len(), 3);
        assert_eq!(
            (problems[0].severity, problems[0].line, problems[0].column),
            (Severity::Warning, 3, 28)
        );
        assert_eq!(problems[0].code.as_deref(), Some("CS8602"));
        assert_eq!(problems[1].code.as_deref(), Some("308"));
        assert_eq!(problems[2].severity, Severity::Error);
    }

    #[test]
    fn a_file_keeps_only_its_first_problems() {
        let many: Vec<Value> = (0..MOST_PROBLEMS + 50)
            .map(|line| json!({"message": "x", "range": {"start": {"line": line, "character": 0}}}))
            .collect();
        let (_, problems) =
            published(&json!({"uri": "file:///a.rs", "diagnostics": many})).unwrap();
        assert_eq!(problems.len(), MOST_PROBLEMS);
    }
}
