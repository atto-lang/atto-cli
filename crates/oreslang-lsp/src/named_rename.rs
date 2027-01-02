//! Rename a simple immutable local in a brace-delimited function. A lexical
//! shorthand carries two names, so a value rename expands it to a labelled
//! argument. Unsupported scopes decline the edit instead of guessing.
use serde_json::{json, Value};

pub(super) struct Token<'a> {
    pub(super) text: &'a str,
    pub(super) line: usize,
    pub(super) start: usize,
    pub(super) end: usize,
}

impl Token<'_> {
    fn range(&self, start: usize) -> Value {
        json!({"start":{"line":self.line,"character":start},
               "end":{"line":self.line,"character":self.end}})
    }
}

pub(super) fn lex(source: &str) -> Option<Vec<Token<'_>>> {
    let mut out = Vec::new();
    let mut block = 0usize;
    for (line_num, line) in source.lines().enumerate() {
        let mut at = 0;
        let mut column = 0;
        let bytes = line.as_bytes();
        while at < bytes.len() {
            let start = at;
            let before = column;
            let mut token = true;
            if bytes[at..].starts_with(b"/*") {
                block += 1;
                at += 2;
                token = false;
            } else if block > 0 {
                if bytes[at..].starts_with(b"*/") {
                    block -= 1;
                    at += 2;
                } else {
                    at += line[at..].chars().next()?.len_utf8();
                }
                token = false;
            } else if bytes[at..].starts_with(b"//") {
                break;
            } else if bytes[at].is_ascii_whitespace() {
                at += 1;
                token = false;
            } else if matches!(bytes[at], b'"' | b'\'') {
                let quote = bytes[at];
                at += 1;
                loop {
                    match *bytes.get(at)? {
                        c if c == quote => {
                            at += 1;
                            break;
                        }
                        b'\\' => {
                            at += 2;
                        }
                        b'$' | b'{' => return None, // interpolation needs its own scope
                        _ => at += 1,
                    }
                }
            } else if bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_' {
                at += 1;
                while at < bytes.len() && (bytes[at].is_ascii_alphanumeric() || bytes[at] == b'_') {
                    at += 1;
                }
            } else if bytes[at..].starts_with(b"==")
                || bytes[at..].starts_with(b":=")
                || bytes[at..].starts_with(b"::")
            {
                at += 2;
            } else if bytes[at].is_ascii() {
                at += 1;
            } else {
                return None;
            }
            column += line[start..at].encode_utf16().count();
            if token {
                out.push(Token {
                    text: &line[start..at],
                    line: line_num,
                    start: before,
                    end: column,
                });
            }
        }
    }
    (block == 0).then_some(out)
}

fn identifier(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

pub(super) fn request(source: &str, message: &Value, prepare: bool) -> Option<Value> {
    let pos = message.pointer("/params/position")?;
    let line = pos.get("line")?.as_u64()? as usize;
    let col = pos.get("character")?.as_u64()? as usize;
    let ts = lex(source)?;
    let at = ts
        .iter()
        .position(|t| t.line == line && t.start <= col && col < t.end)?;
    let old = ts[at].text;
    if !identifier(old) {
        return None;
    }
    let name = if prepare {
        old
    } else {
        message.pointer("/params/newName")?.as_str()?
    };
    if !identifier(name)
        || matches!(
            name,
            "_" | "fnc"
                | "return"
                | "val"
                | "let"
                | "const"
                | "set"
                | "pub"
                | "int"
                | "bool"
                | "string"
                | "true"
                | "false"
                | "if"
                | "else"
                | "end"
                | "as"
                | "new"
                | "self"
                | "mut"
                | "for"
                | "while"
                | "actor"
                | "class"
                | "define"
                | "match"
                | "throw"
                | "await"
                | "task"
                | "do"
                | "and"
                | "or"
                | "not"
                | "in"
                | "void"
                | "take"
                | "borrow"
                | "share"
                | "import"
                | "type"
                | "switch"
                | "break"
                | "continue"
                | "try"
                | "catch"
                | "finally"
                | "yield"
                | "susp"
                | "spawn"
                | "mtd"
                | "float"
                | "double"
        )
    {
        return None;
    }
    let open = (0..at).rev().find(|&i| ts[i].text == "{")?;
    let header = (0..open)
        .rev()
        .find(|&i| matches!(ts[i].text, "fnc" | "{" | "}"))?;
    if ts[header].text != "fnc" {
        return None;
    }
    let close = (open + 1..ts.len()).find(|&i| ts[i].text == "}")?;
    if close <= at
        || ts[open + 1..close]
            .iter()
            .any(|t| matches!(t.text, "{" | "|" | "?" | "->" | "match" | "fnc"))
    {
        return None;
    }
    if name != old && ts[header..close].iter().any(|t| t.text == name) {
        return None;
    }
    let word = |i: usize| ts.get(i).map_or("", |t| t.text);
    let mut found = None;
    let mut picked = false;
    let mut edits = Vec::new();
    for i in open + 1..close {
        if word(i) != old {
            continue;
        }
        let prev = &ts[i - 1];
        let t = &ts[i];
        let next = word(i + 1);
        if matches!(prev.text, "." | "::") {
            continue;
        }
        let binding = matches!(prev.text, "val" | "const");
        let pun = prev.text == ":"
            && prev.line == t.line
            && prev.end == t.start
            && (matches!(word(i - 2), "(" | ",")
                || ts[i - 2].line != t.line
                || ts[i - 2].end < prev.start);
        if binding {
            if found.is_some() || next != "=" {
                return None;
            }
            let literal = word(i + 2);
            if !(literal.starts_with(['"', '\''])
                || matches!(literal, "true" | "false")
                || (!literal.is_empty() && literal.bytes().all(|b| b.is_ascii_digit())))
                || word(i + 3) != ";"
            {
                return None;
            }
            found = Some(i);
        } else if matches!(prev.text, "let" | "mut" | "set" | "new" | "const" | "val")
            || matches!(next, ":=" | "(" | ".")
        {
            return None;
        } else if !pun
            && (next == "="
                || (next == ":" && ts[i + 1].line == t.line && ts[i + 1].start == t.end))
        {
            // The argument label is part of the callee's signature.
            continue;
        } else if found.is_none() {
            return None;
        }
        let (start, replacement) = if pun {
            (prev.start, format!("{old}: {name}"))
        } else {
            (t.start, name.to_owned())
        };
        picked |= i == at;
        edits.push(json!({"range":t.range(start),"newText":replacement}));
    }
    if !picked || found.is_none() {
        return None;
    }
    if prepare {
        return Some(ts[at].range(ts[at].start));
    }
    let uri = message.pointer("/params/textDocument/uri")?.as_str()?;
    Some(json!({"changes":{(uri):edits}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rename(text: &str, line: u32, col: u32, new_name: &str) -> Option<Value> {
        request(
            text,
            &json!({"params":{"textDocument":{"uri":"file:///main.atto"},"position":{"line":line,"character":col},"newName":new_name}}),
            false,
        )
    }
    #[test]
    fn separates_label_from_value_and_skips_comments() {
        let src="pub fnc main(): int {\n val host = \"api.com\"; // host\n val n = connect host=host port: 443;\n return connect :host port=443\n}";
        let edits = rename(src, 3, 18, "server").unwrap();
        let list = edits["changes"]["file:///main.atto"].as_array().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(list[2]["newText"], "host: server");
        assert_eq!(list[2]["range"]["start"]["character"], 16);
        assert!(rename(src, 2, 18, "server").is_none());
        assert!(rename(src, 1, 6, "n").is_none());
    }
    #[test]
    fn explicit_label_and_rhs_keep_different_roles() {
        let s = "fnc main():int{ val a = 1; return f a: a :b; }";
        let output = rename(s, 0, 20, "amount").unwrap();
        let edits = output["changes"]["file:///main.atto"].as_array().unwrap();
        assert_eq!(edits.len(), 2);
        assert_eq!(
            edits[1]["range"]["start"]["character"],
            s.find("a :b").unwrap()
        );
        assert_eq!(edits[1]["newText"], "amount");
    }
    #[test]
    fn handles_utf16_and_declines_unknown_scopes() {
        let src = "fnc main():int{ val a = 1; return f(\"🦀\", :a); }";
        let value = rename(src, 0, 20, "num").unwrap();
        let edit = &value["changes"]["file:///main.atto"][1];
        assert_eq!(
            edit["range"]["start"]["character"],
            src.split(":a").next().unwrap().encode_utf16().count()
        );
        assert_eq!(edit["newText"], "a: num");
        for bad in [
            "fnc main():int{ val a = key := 2; return f :a; }",
            "fnc main():int{ val a = 1; { val a = 2; } return f :a; }",
        ] {
            assert!(rename(bad, 0, 20, "num").is_none());
        }
    }
}
