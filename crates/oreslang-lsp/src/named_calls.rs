//! Local hints for unambiguous, simple function declarations. The compiler
//! remains authoritative about scope, overloads, Pair keys and ownership.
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

// Mask quoted contents so a label in a literal cannot occupy a slot.
fn visible(text: &str) -> Option<String> {
    let mut quote = None;
    let mut escaped = false;
    let mut out = String::new();
    for ch in text.chars() {
        if let Some(q) = quote {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == q {
                quote = None;
            }
            out.push('_');
        } else if matches!(ch, '"' | '\'') {
            quote = Some(ch);
            out.push('_');
        } else {
            out.push(ch);
        }
    }
    (quote.is_none() && !out.contains("//") && !out.contains("/*")).then_some(out)
}

pub(super) fn suggest(text: &str, message: &Value, kind: &str) -> Option<Value> {
    let pos = message.pointer("/params/position")?;
    let line = text.lines().nth(pos.get("line")?.as_u64()? as usize)?;
    let column = pos.get("character")?.as_u64()? as usize;
    let prefix = String::from_utf16(&line.encode_utf16().take(column).collect::<Vec<_>>()).ok()?;
    let code = visible(prefix.trim_start())?;
    let call = if let Some(s) = code.strip_prefix("return ") {
        s.trim_start()
    } else if ["val ", "let ", "const "]
        .iter()
        .any(|p| code.starts_with(p))
    {
        code.split_once('=')?.1.trim_start()
    } else {
        &code
    };
    let (name, arguments) = call.split_once(char::is_whitespace)?;
    if !identifier(name) || arguments.contains(['(', ')', ';', '{', '}']) {
        return None;
    }
    let mut declarations = text.lines().filter_map(|l| declaration(l, name));
    let (params, labels) = declarations.next()?;
    if declarations.next().is_some() {
        return None;
    }
    let mut used = vec![false; labels.len()];
    let mut active = None;
    let mut words = arguments.split_whitespace().peekable();
    while let Some(word) = words.next() {
        let key = if let Some(pun) = word.strip_prefix(':') {
            pun
        } else if let Some((key, _)) = word.split_once([':', '=']) {
            key
        } else if words.peek() == Some(&"=") {
            word
        } else {
            continue;
        };
        if let Some(i) = labels.iter().position(|s| *s == key) {
            used[i] = true;
            active = Some(i);
        }
    }
    if kind == "textDocument/signatureHelp" {
        let parameters: Vec<_> = params
            .split(',')
            .map(|p| json!({"label":p.trim()}))
            .collect();
        return Some(
            json!({"signatures":[{"label":format!("{name}({params})"),"parameters":parameters}],
            "activeSignature":0,"activeParameter":active.unwrap_or(0)}),
        );
    }
    let pun = arguments
        .split_whitespace()
        .last()
        .is_some_and(|word| word.starts_with(':'))
        && !arguments.ends_with(char::is_whitespace);
    let items: Vec<_> = labels
        .iter()
        .enumerate()
        .filter(|(i, _)| !used[*i])
        .map(|(_, label)| {
            let insert = if pun {
                label.to_string()
            } else {
                format!("{label}: ")
            };
            json!({"label":label,"insertText":insert,"kind":5,"detail":format!("{name}({params})")})
        })
        .collect();
    Some(Value::Array(items))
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
}
