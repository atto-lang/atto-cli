//! Bounded local-source preview. Never resolve remote or environment packages.
//! Semantic relations such as supervision require compiler-exported facts.
use super::*;
use std::{fs, io::Read};

pub(super) fn read(p: &Path, cap: usize) -> Result<String, String> {
    if !p.is_file() {
        return Err("expected a regular file".into());
    }
    let mut s = String::new();
    fs::File::open(p)
        .and_then(|f| f.take(cap as u64 + 1).read_to_string(&mut s))
        .map_err(|e| e.to_string())?;
    if s.len() > cap {
        return Err("dependency input too large".into());
    }
    Ok(s)
}
fn manifest(dir: &Path) -> Result<Policy, String> {
    for name in [".atto.pkg.toml", ".ores.pkg.toml"] {
        let path = dir.join(name);
        if !path.is_file() || path.is_symlink() {
            continue;
        }
        let s = read(&path, 256 * 1024)?;
        if !s.lines().any(|l| l.trim_start().starts_with("[lints]")) {
            continue;
        }
        let doc = s
            .parse::<toml::Table>()
            .map_err(|e| format!("invalid package lint configuration at {:?}", e.span()))?;
        let mut p = Policy::new();
        let table = doc
            .get("lints")
            .and_then(|v| v.as_table())
            .ok_or("invalid lints table")?;
        for (k, v) in table {
            if !LINTS.contains(&k.as_str()) {
                if k.starts_with("circular_") || k.starts_with("actor_dependency_") {
                    return Err(format!("unknown lint {k:?}"));
                }
                continue;
            }
            let l: Level = v.clone().try_into().map_err(|_| "invalid lint level")?;
            if l == Level::Expect {
                return Err("expect requires a source location".into());
            }
            p.insert(k.clone(), l);
        }
        return Ok(p);
    }
    Ok(Policy::new())
}
#[derive(Clone, Copy)]
struct Tok<'a> {
    s: &'a str,
    line: usize,
    col: usize,
}
fn lex(s: &str) -> Result<Vec<Tok<'_>>, String> {
    let mut tokens = vec![];
    let b = s.as_bytes();
    let mut i = 0;
    let mut line = 1;
    let mut start = 0;
    while i < b.len() {
        let a = i;
        let t = Tok {
            s: "",
            line,
            col: i - start + 1,
        };
        let mut emit = true;
        match b[i] {
            b'/' if b.get(i + 1) == Some(&b'/') => {
                i += 2;
                while i < b.len() && b[i] != b'\n' {
                    i += 1
                }
                emit = false
            }
            b'/' if b.get(i + 1) == Some(&b'*') => {
                i += 2;
                let mut depth = 1;
                while i < b.len() && depth > 0 {
                    if b[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2
                    } else if b[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2
                    } else {
                        i += 1
                    }
                }
                emit = false
            }
            q @ (b'"' | b'\'' | b'`') => {
                i += 1;
                while i < b.len() {
                    let c = b[i];
                    i += 1;
                    if c == q {
                        break;
                    }
                    if c == b'\\' && i < b.len() {
                        i += 1
                    }
                }
            }
            c if c.is_ascii_whitespace() => {
                emit = false;
                i += 1
            }
            c if c.is_ascii_alphanumeric() || c == b'_' => {
                i += 1;
                while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                    i += 1
                }
            }
            _ => i += s[i..].chars().next().unwrap().len_utf8(),
        }
        for (k, c) in b[a..i].iter().enumerate() {
            if *c == b'\n' {
                line += 1;
                start = a + k + 1
            }
        }
        if emit {
            tokens.push(Tok { s: &s[a..i], ..t });
            if tokens.len() > 500_000 {
                return Err("source token limit".into());
            }
        }
    }
    Ok(tokens)
}
#[derive(Clone, Default)]
struct Scope {
    policy: Policy,
    expects: BTreeMap<String, usize>,
}
fn parse(
    file: &str,
    s: &str,
    base: Policy,
    expected: &mut Vec<String>,
) -> Result<Vec<(String, Edge)>, String> {
    let ts = lex(s)?;
    let at = |i: usize| ts.get(i).map_or("", |t| t.s);
    let mut scope = Scope {
        policy: base,
        ..Scope::default()
    };
    let mut local = None;
    let mut imports = vec![];
    let mut i = 0;
    let mut header = true;
    while i < ts.len() {
        let t = ts[i];
        let inner = at(i) == "#" && at(i + 1) == "!" && at(i + 2) == "[";
        let outer = at(i) == "#" && at(i + 1) == "[";
        if inner || outer || at(i) == "@" {
            let j = i + if inner {
                3
            } else if outer {
                2
            } else {
                1
            };
            if matches!(at(j), "allow" | "warn" | "deny" | "forbid" | "expect") && at(j + 1) == "("
            {
                if inner && !header {
                    return Err("file lint attribute must precede declarations".into());
                }
                let level: Level =
                    serde_json::from_value(at(j).into()).map_err(|e| e.to_string())?;
                let target = if inner {
                    &mut scope
                } else {
                    local.get_or_insert_with(|| scope.clone())
                };
                i = j + 2;
                while i < ts.len() && at(i) != ")" {
                    let k = at(i);
                    i += 1;
                    if k == "reason" && at(i) == "=" && at(i + 1).starts_with('"') {
                        i += 2
                    } else if LINTS.contains(&k) {
                        if target.policy.get(k) != Some(&Level::Forbid) {
                            target.policy.insert(k.into(), level);
                            target.expects.remove(k);
                            if level == Level::Expect {
                                target.expects.insert(k.into(), expected.len());
                                expected.push(format!("{file}:{} {k}", t.line));
                            }
                        }
                    } else if k.starts_with("circular_") || k.starts_with("actor_dependency_") {
                        return Err(format!("unknown lint {k:?}"));
                    }
                    if at(i) == "," {
                        i += 1
                    } else if at(i) != ")" {
                        return Err("invalid lint arguments".into());
                    }
                }
                if at(i) != ")" || ((inner || outer) && at(i + 1) != "]") {
                    return Err("unterminated lint attribute".into());
                }
                i += if inner || outer { 2 } else { 1 };
                continue;
            }
        }
        header = false;
        if t.s != "import" {
            local = None;
            i += 1;
            continue;
        }
        let p = local.take().unwrap_or_else(|| scope.clone());
        i += 1;
        let kind = if at(i) == "type" {
            Kind::Type
        } else {
            Kind::Import
        };
        if matches!(
            at(i),
            "namespace" | "module" | "actor" | "type" | "class" | "fnc"
        ) {
            i += 1
        }
        let mut name = String::new();
        while i < ts.len() && at(i) != ";" && at(i) != "import" {
            if at(i) == "from" {
                i += 1;
                name = at(i).to_string();
                i += 1;
                break;
            }
            if at(i).starts_with('"') {
                name = at(i).to_string();
                i += 1;
                break;
            }
            if at(i) == "as" {
                i += 2;
                break;
            }
            name.push_str(at(i));
            i += 1;
        }
        if name.is_empty() {
            continue;
        }
        let path = if let Some(path) = name.strip_prefix('"').and_then(|v| v.strip_suffix('"')) {
            if !path.starts_with("./") && !path.starts_with('+') {
                continue;
            }
            path.to_owned()
        } else {
            format!("+/{}", name.replace('.', "/"))
        };
        let expects = p
            .expects
            .get(kind.lint().unwrap())
            .copied()
            .into_iter()
            .collect();
        imports.push((
            path,
            Edge {
                from: file.into(),
                to: String::new(),
                kind,
                file: file.into(),
                line: t.line,
                column: t.col,
                policy: p.policy,
                expects,
            },
        ));
    }
    Ok(imports)
}
fn resolve(root: &Path, dir: &Path, name: &str) -> Option<PathBuf> {
    let (base, rel) = if let Some(v) = name.strip_prefix('+') {
        (root, v.trim_start_matches('/'))
    } else {
        (dir, name)
    };
    if rel.contains('\\') || rel.contains(':') || rel.contains('\0') {
        return None;
    }
    let mut p = base.join(rel);
    if p.extension().is_none() {
        p.set_extension("atto");
    }
    if !matches!(p.extension()?.to_str()?, "atto" | "ores") {
        return None;
    }
    let p = p.canonicalize().ok()?;
    (p.starts_with(root) && p.is_file()).then_some(p)
}
pub(super) fn load(files: &[PathBuf], restricted: bool) -> Result<(Graph, Vec<String>), String> {
    let mut g = Graph {
        version: 1,
        edges: vec![],
    };
    let mut expected = vec![];
    if restricted {
        return Ok((g, expected));
    }
    let mut seen = BTreeSet::new();
    let mut bytes = 0;
    let mut roots = BTreeSet::new();
    for path in files {
        if !path.is_file()
            || !matches!(
                path.extension().and_then(|x| x.to_str()),
                Some("atto" | "ores")
            )
        {
            continue;
        }
        if let Ok(path) = path.canonicalize() {
            roots.insert(path);
        }
    }
    for entry in roots {
        if seen.contains(&entry) {
            continue;
        }
        let root = entry.parent().ok_or("missing input directory")?.to_owned();
        let policy = manifest(&root)?;
        let mut pending = BTreeSet::from([entry]);
        while let Some(path) = pending.pop_first() {
            if !seen.insert(path.clone()) {
                continue;
            }
            if seen.len() > 4096 {
                return Err("dependency file limit".into());
            }
            let s = read(&path, 8 << 20)?;
            bytes += s.len();
            if bytes > 32 << 20 {
                return Err("dependency source limit".into());
            }
            let file = path.to_str().ok_or("non-UTF8 dependency name")?;
            for (name, mut edge) in parse(file, &s, policy.clone(), &mut expected)? {
                if let Some(to) = resolve(&root, path.parent().unwrap(), &name) {
                    edge.to = to.to_str().ok_or("non-UTF8 dependency name")?.into();
                    g.edges.push(edge);
                    pending.insert(to);
                    if g.edges.len() > 100_000 {
                        return Err("dependency edge limit".into());
                    }
                }
            }
        }
    }
    Ok((g, expected))
}
