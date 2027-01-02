//! Local suggestions only. Type and ownership decisions stay in the compiler.
use super::{Document, HashMap};
use serde_json::{json, Value};

pub(super) fn items(message: &Value, docs: &HashMap<String, Document>) -> Vec<Value> {
    let p = &message["params"];
    let Some(doc) = p["textDocument"]["uri"].as_str().and_then(|u| docs.get(u)) else {
        return vec![];
    };
    let (Some(row), Some(col)) = (
        p["position"]["line"].as_u64(),
        p["position"]["character"].as_u64(),
    ) else {
        return vec![];
    };
    let Some(line) = doc.text.split('\n').nth(row as usize) else {
        return vec![];
    };
    let mut units = 0;
    let mut bytes = 0;
    for c in line.chars() {
        if units >= col {
            break;
        }
        units += c.len_utf16() as u64;
        bytes += c.len_utf8();
    }
    if units != col {
        return vec![];
    }
    let start = doc
        .text
        .split('\n')
        .take(row as usize)
        .map(|l| l.len() + 1)
        .sum::<usize>();
    complete(&doc.text[..start + bytes])
}

fn fields<'a>(actor: &'a str, key: &str) -> Vec<(&'a str, &'a str)> {
    let Some((_, suffix)) = actor.split_once(key) else {
        return vec![];
    };
    let Some((body, _)) = suffix
        .trim_start()
        .strip_prefix('{')
        .and_then(|s| s.split_once('}'))
    else {
        return vec![];
    };
    body.split(';')
        .filter_map(|field| {
            let mut pair = field.split_whitespace();
            let ty = pair.next()?;
            let name = pair.next()?;
            (matches!(ty, "int" | "String" | "bool")
                && pair.next().is_none()
                && name.chars().all(|c| c.is_alphanumeric() || c == '_'))
            .then_some((name, ty))
        })
        .collect()
}

fn complete(text: &str) -> Vec<Value> {
    let line = text.rsplit('\n').next().unwrap_or_default();
    if line.contains("//") || line.matches('"').count() % 2 == 1 {
        return vec![];
    }
    let actor = text
        .rsplit_once("define actor ")
        .or_else(|| text.rsplit_once("define isoactor "))
        .map(|(_, a)| a)
        .filter(|a| !a.lines().any(|l| l.trim() == "end"))
        .unwrap_or_default();
    if text.trim_end().ends_with("self.config.") {
        return fields(actor, "config")
            .into_iter()
            .map(|(name, ty)| json!({"label":name,"kind":5,"detail":format!("read-only {ty}")}))
            .collect();
    }
    let Some((_, spawn)) = text.rsplit_once("spawn ") else {
        return vec![];
    };
    let Some((name, tail)) = spawn.split_once("()") else {
        return vec![];
    };
    let Some(body) = tail
        .trim_start()
        .strip_prefix("with")
        .and_then(|s| s.trim_start().strip_prefix('{'))
    else {
        return vec![];
    };
    let depth = body.matches('{').count() as isize - body.matches('}').count() as isize;
    if depth == 0 {
        return ["init", "config", "inherit"]
            .into_iter()
            .filter(|k| !body.split_whitespace().any(|s| s == *k))
            .map(|key| json!({"label":key,"kind":14,"insertText":format!("{key} {{  }}")}))
            .collect();
    }
    if depth != 1 {
        return vec![];
    }
    let Some((head, used)) = body.rsplit_once('{') else {
        return vec![];
    };
    let Some(section @ ("init" | "config" | "inherit")) = head.split_whitespace().last() else {
        return vec![];
    };
    let Some((_, child)) = text.split_once(&format!("actor {} as", name.trim())) else {
        return vec![];
    };
    let decl = child.split("receive(").next().unwrap_or_default();
    let parent = fields(actor, "config");
    fields(
        decl,
        if section == "inherit" {
            "config"
        } else {
            section
        },
    )
    .into_iter()
    .filter(|pair| section != "inherit" || parent.contains(pair))
    .filter(|(name, _)| {
        !used
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .any(|s| s == *name)
    })
    .map(|(name, ty)| {
        json!({"label":name,"kind":5,"detail":format!("{section} {ty}"),
         "insertText":if section=="inherit" {format!("{name};")} else {format!("{name} = ")}})
    })
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    const SRC: &str = "define actor Child as\ninit { int seed; } config { String label; bool trace; }\nreceive(){}\nend\ndefine actor Parent as\nconfig { String label; int count; }\nreceive() {\n";
    #[test]
    fn selects_same_typed_parent_keys() {
        let spawn = format!("{SRC}val a = spawn Child() with {{ ");
        assert_eq!(complete(&spawn).len(), 3);
        assert_eq!(
            complete(&format!("{spawn}inherit {{ ")),
            vec![json!({"label":"label","detail":"inherit String","kind":5,"insertText":"label;"})]
        );
        assert_eq!(complete(&format!("{spawn}init {{ "))[0]["label"], "seed");
        assert!(complete(&format!("{spawn}init {{ seed = 42; ")).is_empty());
        assert_eq!(complete(&format!("{SRC}self.config.")).len(), 2);
        assert!(complete(&format!("{SRC}// self.config.")).is_empty());
        assert!(complete(&format!("{SRC}end\nself.config.")).is_empty());
    }
}
