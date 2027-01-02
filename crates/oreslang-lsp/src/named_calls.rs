//! Local hints for unambiguous, simple function declarations. The compiler
//! remains authoritative about scope, overloads, Pair keys and ownership.
use super::named_rename::{lex, Token};
use serde_json::{json, Value};

fn identifier(name: &str) -> bool {
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

fn declaration<'a>(line: &'a str, name: &str) -> Option<(&'a str, Vec<&'a str>)> {
    let line = line.trim_start();
    let line = line
        .strip_prefix("pub ")
        .unwrap_or(line)
        .trim_start()
        .strip_prefix("fnc ")?;
    let (callee, tail) = line.trim_start().split_once('(')?;
    if callee.trim() != name {
        return None;
    }
    let (params, _) = tail.split_once(')')?;
    let labels = params
        .split(',')
        .map(|param| {
            let label = if let Some((name, ty)) = param.split_once(':') {
                if !identifier(ty.trim()) {
                    return None;
                }
                name.trim()
            } else {
                let mut words = param.split_whitespace();
                if !identifier(words.next()?) {
                    return None;
                }
                let n = words.next()?;
                if words.next().is_some() {
                    return None;
                }
                n
            };
            identifier(label).then_some(label)
        })
        .collect::<Option<Vec<_>>>()?;
    Some((params, labels))
}

// Positions in the lexer and in the editor are UTF-16 code units.
fn span(line: &str, start: usize, end: usize) -> Option<String> {
    let units = line.encode_utf16().collect::<Vec<_>>();
    String::from_utf16(units.get(start..end)?).ok()
}

fn call_tokens<'a>(all: &'a [Token<'a>], row: usize) -> Option<&'a [Token<'a>]> {
    let line = &all[all.partition_point(|t| t.line < row)..all.partition_point(|t| t.line <= row)];
    let start = match line.first()?.text {
        "return" => 1,
        "val" | "const" | "let" => line.iter().position(|t| t.text == "=")? + 1,
        _ => 0,
    };
    let end = line.len() - usize::from(line.last()?.text == ";");
    let call = line.get(start..end)?;
    let name = call.first()?.text;
    if !identifier(name) || call.iter().any(|t| matches!(t.text, ";" | "{" | "}")) {
        return None;
    }
    Some(call)
}

fn signature<'a>(text: &'a str, all: &[Token<'_>], name: &str) -> Option<(&'a str, Vec<&'a str>)> {
    let mut defs = all
        .windows(2)
        .filter(|w| w[0].text == "fnc" && w[1].text == name);
    let row = defs.next()?[0].line;
    if defs.next().is_some()
        || all
            .windows(2)
            .any(|w| matches!(w[0].text, "val" | "let" | "const") && w[1].text == name)
        || all.windows(3).any(|w| {
            matches!(w[0].text, "val" | "let" | "const")
                && identifier(w[1].text)
                && w[2].text == name
        })
    {
        return None;
    }
    declaration(text.lines().nth(row)?, name)
}

// A space before ':' distinguishes `value :other` from `label: value`.
fn label<'a>(items: &[Token<'a>]) -> Option<(&'a str, bool)> {
    let a = items.first()?;
    let b = items.get(1)?;
    if a.text == ":" && a.end == b.start && identifier(b.text) {
        return Some((b.text, true));
    }
    if identifier(a.text) && (b.text == "=" || (b.text == ":" && a.end == b.start)) {
        return Some((a.text, false));
    }
    None
}

pub(super) fn suggest(text: &str, message: &Value, kind: &str) -> Option<Value> {
    let pos = message.pointer("/params/position")?;
    let row = pos["line"].as_u64()? as usize;
    let column = pos["character"].as_u64()? as usize;
    let line = text.lines().nth(row)?;
    let prefix = span(line, 0, column)?;
    let all = lex(text)?;
    let call = call_tokens(&all, row)?;
    let head = call.first()?;
    let name = head.text;
    let (params, labels) = signature(text, &all, name)?;
    let hover = kind == "textDocument/hover";
    if hover && head.start <= column && column < head.end {
        return Some(json!({"contents":{"kind":"plaintext","value":format!("{name}({params})")}}));
    }
    if column <= head.end {
        return None;
    }
    let args = &call[1..];
    let mut used = vec![false; labels.len()];
    let mut active = None;
    let wrapped = args
        .first()
        .is_some_and(|t| t.text == "(" && t.start == head.end);
    let mut depth = 0usize;
    let mut i = usize::from(wrapped);
    let mut first = true;
    let mut pun = false;
    let mut partial = "";
    while let Some(item) = args.get(i) {
        if !hover && item.start >= column {
            break;
        }
        if depth == 0 {
            if let Some((key, short)) = label(&args[i..]) {
                if !hover && short && column == args[i + 1].end && !labels.contains(&key) {
                    pun = true;
                    partial = key;
                    break;
                }
                let index = labels.iter().position(|value| *value == key)?;
                if used[index] {
                    return None;
                }
                let key_token = &args[i + usize::from(short)];
                if hover && key_token.start <= column && column < key_token.end {
                    let formal = params.split(',').nth(index)?.trim();
                    return Some(
                        json!({"contents":{"kind":"plaintext","value":format!("{name} · {formal}")},
                    "range":{"start":{"line":row,"character":key_token.start},"end":{"line":row,"character":key_token.end}}}),
                    );
                }
                if !hover && column < args[i + 1].end {
                    pun = short;
                    break;
                }
                used[index] = true;
                active = Some(index);
                i += 2;
                first = false;
                continue;
            }
            if item.text == ":" {
                pun = true;
                break;
            }
            if first && (item.end < column || hover) {
                *used.first_mut()? = true;
                active = Some(0);
                first = false;
            }
        }
        match item.text {
            "(" | "[" => depth += 1,
            ")" if depth == 0 && wrapped => break,
            ")" | "]" => depth = depth.checked_sub(1)?,
            _ => {}
        }
        i += 1;
    }
    if hover || depth > 0 || prefix.ends_with(';') {
        return None;
    }
    let tail = call.iter().rev().find(|t| t.end <= column)?;
    let gap = span(line, tail.end, column)?;
    if gap.contains("//") || gap.contains("/*") {
        return None;
    }
    if kind == "textDocument/signatureHelp" {
        let parameters: Vec<_> = params
            .split(',')
            .map(|s| json!({"label":s.trim()}))
            .collect();
        let next = if prefix.ends_with(char::is_whitespace) && !matches!(tail.text, "=" | ":") {
            used.iter().position(|v| !*v)
        } else {
            None
        };
        return Some(
            json!({"signatures":[{"label":format!("{name}({params})"),"parameters":parameters}],
            "activeSignature":0,"activeParameter":next.or(active).unwrap_or(0)}),
        );
    }
    let mut items = Vec::new();
    for (i, (label, formal)) in labels.iter().zip(params.split(',')).enumerate() {
        if used[i] || !label.starts_with(partial) {
            continue;
        }
        let insert = if pun {
            label.to_string()
        } else {
            format!("{label}: ")
        };
        items.push(json!({
            "label":label, "insertText":insert, "kind":5,
            "detail":format!("{} · {name}({params})",formal.trim())
        }));
    }
    Some(Value::Array(items))
}

// Convert a complete call containing only labelled atomic arguments. Preserve
// shorthand and written order. Keep comments after the call outside the edit.
pub(super) fn rewrite(text: &str, uri: &str, message: &Value) -> Option<Value> {
    if message
        .pointer("/params/context/only")
        .and_then(Value::as_array)
        .is_some_and(|a| !a.iter().any(|k| k == "refactor" || k == "refactor.rewrite"))
    {
        return None;
    }
    let request = message.pointer("/params/range")?;
    let row = request["start"]["line"].as_u64()? as usize;
    if request["end"]["line"].as_u64()? as usize != row {
        return None;
    }
    let line = text.lines().nth(row)?;
    let start = request["start"]["character"].as_u64()? as usize;
    let end = request["end"]["character"].as_u64()? as usize;
    span(line, start, end)?;
    let all = lex(text)?;
    // Never remove parentheses from a subexpression continued across lines.
    // Bare invocations are only legal at statement and grouping roots.
    let mut depth = 0usize;
    for token in all.iter().take_while(|t| t.line < row) {
        match token.text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    if depth != 0 {
        return None;
    }
    let call = call_tokens(&all, row)?;
    let name = call.first()?;
    let last = call.last()?;
    if start > last.end || end < name.start {
        return None;
    }
    let (_, labels) = signature(text, &all, name.text)?;
    let wrapped = call.get(1)?.text == "(";
    if wrapped && last.text != ")" {
        return None;
    }
    // Avoid repeatedly converting an unbounded line to UTF-16 for each edit.
    let units: Vec<_> = line.encode_utf16().collect();
    let args = call.get(if wrapped {
        2..call.len() - 1
    } else {
        1..call.len()
    })?;
    let mut used = vec![false; labels.len()];
    let mut written = Vec::new();
    let mut i = 0;
    let mut previous = name.end;
    while let Some(token) = args.get(i) {
        if !wrapped && token.start == previous {
            return None;
        }
        let (label, short) = label(&args[i..])?;
        let index = labels.iter().position(|x| *x == label)?;
        if used[index] {
            return None;
        }
        used[index] = true;
        i += 2;
        if !short {
            let value = args.get(i)?.text;
            if !(identifier(value)
                || value.starts_with(['"', '\''])
                || value.bytes().all(|c| c.is_ascii_digit()))
            {
                return None;
            }
            i += 1;
        }
        previous = args[i - 1].end;
        written.push(String::from_utf16(units.get(token.start..previous)?).ok()?);
        if wrapped && i < args.len() {
            if args[i].text != "," || i + 1 == args.len() {
                return None;
            }
            i += 1;
        }
    }
    if used.contains(&false) || span(line, name.start, last.end)?.contains("/*") {
        return None;
    }
    let (title, new_text) = if wrapped {
        (
            "Use bare named arguments",
            format!("{} {}", name.text, written.join(" ")),
        )
    } else {
        (
            "Parenthesize named arguments",
            format!("{}({})", name.text, written.join(", ")),
        )
    };
    Some(
        json!({"title":title,"kind":"refactor.rewrite","edit":{"changes":{(uri):[{
            "range":{"start":{"line":row,"character":name.start},"end":{"line":row,"character":last.end}},"newText":new_text
        }]}}}),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    fn get(line: &str, kind: &str) -> Option<Value> {
        let source = format!("fnc connect(string host, int port): int {{ return port; }}\n{line}");
        suggest(
            &source,
            &json!({"params":{"position":{"line":1,"character":line.encode_utf16().count()}}}),
            kind,
        )
    }
    #[test]
    fn explicit_and_shorthand() {
        let items = get(
            "return connect host=\"🦀 :port\" :",
            "textDocument/completion",
        )
        .unwrap();
        assert_eq!(items.as_array().unwrap().len(), 1);
        assert_eq!(items[0]["insertText"], "port");
        assert_eq!(
            get("connect :port ", "textDocument/completion").unwrap()[0]["insertText"],
            "host: "
        );
        assert_eq!(
            get("val x = connect port: ", "textDocument/signatureHelp").unwrap()["activeParameter"],
            1
        );
        assert!(get("// connect :", "textDocument/completion").is_none());
    }

    #[test]
    fn positional_prefix_and_nested_labels_are_distinct() {
        for line in [
            "connect hostname ",
            "connect resolve(port: 443) ",
            "connect base + offset ",
            "connect \"api.com\" ",
            "connect(hostname, ",
        ] {
            let list = get(line, "textDocument/completion").unwrap();
            assert_eq!(list.as_array().unwrap().len(), 1, "{line}");
            assert_eq!(list[0]["label"], "port", "{line}");
            assert!(list[0]["detail"].as_str().unwrap().contains("int port"));
            assert_eq!(
                get(line, "textDocument/signatureHelp").unwrap()["activeParameter"],
                1
            );
        }
        assert_eq!(
            get("connect hostname :", "textDocument/completion").unwrap()[0]["insertText"],
            "port"
        );
    }

    #[test]
    fn incomplete_pun_matches_remaining_parameters() {
        let list = get("connect :po", "textDocument/completion").unwrap();
        assert_eq!(list.as_array().unwrap().len(), 1);
        assert_eq!(list[0]["insertText"], "port");
    }

    #[test]
    fn hover_uses_utf16_label_range() {
        let code = "connect host=\"🦀\" :port";
        let source =
            format!("fnc connect(host: string, port: int): int {{ return port; }}\n{code}");
        let col = code.encode_utf16().count() - 4;
        let hover = suggest(
            &source,
            &json!({"params":{"position":{"line":1,"character":col}}}),
            "textDocument/hover",
        )
        .unwrap();
        assert_eq!(hover["contents"]["value"], "connect · port: int");
        assert_eq!(hover["range"]["start"]["character"], col);
        assert!(suggest(
            &source,
            &json!({"params":{"position":{"line":1,"character":15}}}),
            "textDocument/hover"
        )
        .is_none());
    }

    fn action(call: &str, filter: &str) -> Option<Value> {
        let source = format!("fnc connect(string host, int port): int {{ return port; }}\n{call}");
        let pos = json!({"line":1,"character":8});
        let result = rewrite(
            &source,
            "file:///x.atto",
            &json!({"params":{"range":{"start":pos,"end":pos},"context":{"only":[filter]}}}),
        )?;
        Some(result["edit"]["changes"]["file:///x.atto"][0].clone())
    }

    #[test]
    fn rewrite_only_changes_call_tokens() {
        let bare = "return connect :port host=\"🦀\"";
        let edit = action(&format!("{bare}; // keep"), "refactor").unwrap();
        assert_eq!(edit["newText"], "connect(:port, host=\"🦀\")");
        assert_eq!(edit["range"]["start"]["character"], 7);
        assert_eq!(
            edit["range"]["end"]["character"],
            bare.encode_utf16().count()
        );
        let edit = action(
            "return connect(:port, host=\"🦀\"); // keep",
            "refactor.rewrite",
        )
        .unwrap();
        assert_eq!(edit["newText"], "connect :port host=\"🦀\"");
        assert_eq!(
            action("return connect(host: host, port: port);", "refactor").unwrap()["newText"],
            "connect host: host port: port"
        );
    }

    #[test]
    fn no_rewrite_for_ambiguous_calls_or_filter_mismatch() {
        for code in [
            "connect(host: x, /* meaning */ port: 3);",
            "connect host=one() port=2;",
            "connect :host :host;",
            "connect(:host,);",
            "connect :host;",
            "connect :host :bogus;",
            "connect :host :port; next();",
            "connect :host :port + 1;",
        ] {
            assert!(action(code, "refactor").is_none(), "{code}");
        }
        assert!(action("return connect :host :port;", "quickfix").is_none());
    }

    #[test]
    fn no_edit_inside_a_multiline_argument_or_ambiguous_scope() {
        let declaration = "fnc connect(string host, int port): int {return port;}";
        let pos = json!({"line":2,"character":4});
        let request = json!({"params":{"range":{"start":pos,"end":pos}}});
        for before in ["outer(", "val int connect=3;", declaration, "/*"] {
            let text = format!("{declaration}\n{before}\nconnect(:host, :port)\n);");
            assert!(
                rewrite(&text, "file:///x.atto", &request).is_none(),
                "{before}"
            );
        }
    }
}
