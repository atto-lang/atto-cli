//! Deterministic diagnostics on resolved dependencies. A clean report never
//! grants deployment authority. Each non-import relation has its own graph.
mod source;
use clap::Args;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    path::{Path, PathBuf},
};

#[derive(Args, Debug, Default, Clone)]
pub struct Options {
    #[arg(long)]
    pub allow: Option<String>,
    #[arg(long)]
    pub warn: Option<String>,
    #[arg(long)]
    pub deny: Option<String>,
    #[arg(long)]
    pub forbid: Option<String>,
    /// Promote dependency warnings to errors.
    #[arg(long)]
    #[arg(id = "lint_strict")]
    pub deny_warnings: bool,
    #[arg(long)]
    pub explain_dependencies: bool,
    #[arg(long,value_parser=["json","mermaid"])]
    pub dependency_graph: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Level {
    Allow,
    Expect,
    Warn,
    Deny,
    Forbid,
}
type Policy = BTreeMap<String, Level>;
const LINTS: [&str; 5] = [
    "circular_imports",
    "circular_modules",
    "circular_packages",
    "circular_type_dependencies",
    "actor_dependency_cycles",
];
impl Options {
    fn policy(&self) -> Result<Policy, String> {
        let mut p = Policy::new();
        for (value, l) in [
            (&self.allow, Level::Allow),
            (&self.warn, Level::Warn),
            (&self.deny, Level::Deny),
            (&self.forbid, Level::Forbid),
        ] {
            if let Some(v) = value {
                for k in v.split(',') {
                    if !LINTS.contains(&k) || p.insert(k.into(), l).is_some() {
                        return Err(format!("unknown or repeated dependency lint {k:?}"));
                    }
                }
            }
        }
        Ok(p)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Import,
    Type,
    Module,
    Package,
    ActorImplementation,
    Alias,
    Initialization,
    Supervision,
    InlineLayout,
    Message,
    ActorRef,
    UnsafeUpgrade,
}
impl Kind {
    fn lint(self) -> Option<&'static str> {
        match self {
            Self::Import => Some(LINTS[0]),
            Self::Type => Some(LINTS[3]),
            Self::Module => Some(LINTS[1]),
            Self::Package => Some(LINTS[2]),
            Self::ActorImplementation => Some(LINTS[4]),
            _ => None,
        }
    }
    fn family(self) -> Self {
        if self == Self::Type {
            Self::Import
        } else {
            self
        }
    }
    fn code(self) -> &'static str {
        match self {
            Self::Alias => "E-ALIAS-CYCLE",
            Self::Initialization => "E-INITIALIZATION-CYCLE",
            Self::Supervision => "E-SUPERVISION-CYCLE",
            Self::InlineLayout => "E-INFINITE-LAYOUT",
            Self::UnsafeUpgrade => "E-UNSAFE-UPGRADE",
            Self::Module => "CIRCULAR-MODULE",
            Self::Package => "CIRCULAR-PACKAGE",
            Self::ActorImplementation => "ACTOR-DEPENDENCY-CYCLE",
            Self::Type => "CIRCULAR-TYPE",
            _ => "CIRCULAR-IMPORT",
        }
    }
}
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(deny_unknown_fields)]
struct Edge {
    from: String,
    to: String,
    kind: Kind,
    file: String,
    line: usize,
    column: usize,
    #[serde(default, skip_serializing_if = "Policy::is_empty")]
    policy: Policy,
    #[serde(skip)]
    expects: Vec<usize>,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Graph {
    version: u32,
    edges: Vec<Edge>,
}
#[derive(Debug, Serialize)]
struct Diagnostic {
    code: String,
    error: bool,
    path: Vec<usize>,
    help: &'static str,
}
fn check_edge(e: &Edge) -> Result<(), String> {
    if [&e.from, &e.to, &e.file]
        .iter()
        .any(|s| s.is_empty() || s.len() > 4096 || s.chars().any(char::is_control))
        || e.line == 0
        || e.column == 0
    {
        return Err("invalid dependency identity or location".into());
    }
    for (key, level) in &e.policy {
        if !LINTS.contains(&key.as_str()) || (*level == Level::Expect && e.expects.is_empty()) {
            return Err("invalid resolved policy".into());
        }
    }
    Ok(())
}
// Iterative Kosaraju. Edge IDs index the canonical sorted graph.
fn components(edges: &[Edge], ids: &[usize]) -> Vec<Vec<usize>> {
    let mut names = BTreeMap::new();
    let mut arcs = Vec::new();
    for &i in ids {
        let e = &edges[i];
        let n = names.len();
        let a = *names.entry(&e.from).or_insert(n);
        let n = names.len();
        let b = *names.entry(&e.to).or_insert(n);
        arcs.push((a, b, i));
    }
    let n = names.len();
    let mut out = vec![vec![]; n];
    let mut rev = out.clone();
    for &(a, b, _) in &arcs {
        out[a].push(b);
        rev[b].push(a)
    }
    let mut seen = vec![false; n];
    let mut order = Vec::new();
    for start in 0..n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![(start, 0)];
        while let Some((a, k)) = stack.pop() {
            if let Some(&b) = out[a].get(k) {
                stack.push((a, k + 1));
                if !seen[b] {
                    seen[b] = true;
                    stack.push((b, 0))
                }
            } else {
                order.push(a)
            }
        }
    }
    let mut label = vec![n; n];
    for a in order.into_iter().rev() {
        if label[a] != n {
            continue;
        }
        label[a] = a;
        let mut stack = vec![a];
        while let Some(v) = stack.pop() {
            for &u in &rev[v] {
                if label[u] == n {
                    label[u] = a;
                    stack.push(u)
                }
            }
        }
    }
    let mut groups = BTreeMap::new();
    for (a, b, i) in arcs {
        if label[a] == label[b] {
            groups.entry(label[a]).or_insert_with(Vec::new).push(i)
        }
    }
    groups.into_values().collect()
}
// Recover a real closed path through the selected edge, never a sorted list of SCC members.
fn witness(edges: &[Edge], group: &[usize], first: usize) -> Vec<usize> {
    let mut out = BTreeMap::new();
    for &i in group {
        out.entry(&edges[i].from).or_insert_with(Vec::new).push(i)
    }
    let e = &edges[first];
    let mut queue = VecDeque::from([&e.to]);
    let mut via = BTreeMap::new();
    while let Some(a) = queue.pop_front() {
        if a == &e.from {
            break;
        }
        for &i in &out[a] {
            let b = &edges[i].to;
            if b != &e.to && !via.contains_key(b) {
                via.insert(b, i);
                queue.push_back(b)
            }
        }
    }
    let mut at = &e.from;
    let mut path = vec![];
    while at != &e.to {
        let i = via[at];
        path.push(i);
        at = &edges[i].from
    }
    path.push(first);
    path.reverse();
    path
}
fn analyze(g: &mut Graph, opts: &Options, expected: &[String]) -> Result<Vec<Diagnostic>, String> {
    if g.version != 1 || g.edges.len() > 100_000 {
        return Err("invalid graph version or edge limit exceeded".into());
    }
    let cli = opts.policy()?;
    let mut families = BTreeMap::new();
    let mut diagnostics = vec![];
    let mut fulfilled = BTreeSet::new();
    g.edges.sort();
    let edges = &g.edges;
    let level = |i: usize| {
        let e = &edges[i];
        let Some(k) = e.kind.lint() else {
            return Level::Forbid;
        };
        if e.policy.get(k) == Some(&Level::Forbid) {
            return Level::Forbid;
        }
        cli.get(k)
            .or_else(|| e.policy.get(k))
            .copied()
            .unwrap_or(Level::Warn)
    };
    for (i, e) in edges.iter().enumerate() {
        check_edge(e)?;
        match e.kind {
            Kind::Message | Kind::ActorRef => continue,
            Kind::UnsafeUpgrade => diagnostics.push(Diagnostic {
                code: e.kind.code().into(),
                error: true,
                path: vec![i],
                help: "Remove the retained generation-private reference before upgrading.",
            }),
            _ => families
                .entry(e.kind.family())
                .or_insert_with(Vec::new)
                .push(i),
        }
    }
    for ids in families.values() {
        for raw in components(edges, ids) {
            for &i in &raw {
                for &id in &edges[i].expects {
                    fulfilled.insert(id);
                }
            }
            // A local allowance may cut a warning cycle, never a denied cycle.
            let retained: Vec<_> = raw
                .iter()
                .copied()
                .filter(|&i| level(i) >= Level::Warn)
                .collect();
            let mut groups = components(edges, &retained);
            let covered: BTreeSet<_> = groups.iter().flatten().copied().collect();
            if let Some(&i) = raw
                .iter()
                .find(|&&i| level(i) >= Level::Deny && !covered.contains(&i))
            {
                diagnostics.push(report(edges, &raw, i, true));
            }
            for group in groups.drain(..) {
                let i = *group
                    .iter()
                    .min_by_key(|&&i| (std::cmp::Reverse(level(i)), edges[i].kind, i))
                    .unwrap();
                diagnostics.push(report(
                    edges,
                    &group,
                    i,
                    level(i) >= Level::Deny || opts.deny_warnings,
                ));
            }
        }
    }
    for (id, location) in expected.iter().enumerate() {
        if !fulfilled.contains(&id) {
            diagnostics.push(Diagnostic {
                code: format!(
                    "{}-UNFULFILLED-EXPECTATION at {location}",
                    if opts.deny_warnings { "E" } else { "W" }
                ),
                error: opts.deny_warnings,
                path: vec![],
                help: "Remove the obsolete expectation.",
            })
        }
    }
    Ok(diagnostics)
}
fn report(edges: &[Edge], group: &[usize], i: usize, error: bool) -> Diagnostic {
    let kind = edges[i].kind;
    let (code, help) = if kind.lint().is_some() {
        (
            format!("{}-{}", if error { "E" } else { "W" }, kind.code()),
            "Extract shared contracts or use a typed ActorRef.",
        )
    } else {
        (
            kind.code().into(),
            "Break the invalid dependency. This error cannot be suppressed.",
        )
    };
    Diagnostic {
        code,
        error,
        path: witness(edges, group, i),
        help,
    }
}
fn emit(mut g: Graph, opts: &Options, expected: &[String]) -> Result<bool, String> {
    let diagnostics = analyze(&mut g, opts, expected)?;
    match opts.dependency_graph.as_deref() {
        Some("json") => eprintln!(
            "{}",
            serde_json::json!({"graph":g,"diagnostics":diagnostics,"release_authorized":false})
        ),
        Some("mermaid") => {
            let mut nodes = BTreeMap::new();
            eprintln!("flowchart TD");
            for e in &g.edges {
                let mut index = |s: &str| {
                    let n = nodes.len();
                    *nodes.entry(s.to_owned()).or_insert_with(|| {
                        let label: String = s
                            .chars()
                            .map(|c| {
                                if c.is_ascii_alphanumeric() || "._/-".contains(c) {
                                    c
                                } else {
                                    '_'
                                }
                            })
                            .collect();
                        eprintln!("    n{n}[\"{label}\"]");
                        n
                    })
                };
                let a = index(&e.from);
                let b = index(&e.to);
                eprintln!("    n{a} -->|{:?}| n{b}", e.kind)
            }
        }
        Some(_) => return Err("expected json or mermaid".into()),
        None => {}
    }
    if opts.dependency_graph.as_deref() != Some("json") {
        if opts.explain_dependencies {
            eprintln!(
                "{} typed dependency edges, {} findings",
                g.edges.len(),
                diagnostics.len()
            )
        }
        for d in &diagnostics {
            eprintln!("{}[{}]", if d.error { "error" } else { "warning" }, d.code);
            for &i in &d.path {
                let e = &g.edges[i];
                eprintln!(
                    "  {}:{}:{}  {} -> {} ({:?})",
                    e.file, e.line, e.column, e.from, e.to, e.kind
                )
            }
            eprintln!("  help: {}", d.help);
        }
    }
    Ok(!diagnostics.iter().any(|d| d.error))
}
pub fn preflight(files: &[PathBuf], opts: &Options, restricted: bool) -> bool {
    if restricted {
        if opts.policy().map_or(true, |p| !p.is_empty())
            || opts.deny_warnings
            || opts.explain_dependencies
            || opts.dependency_graph.is_some()
        {
            eprintln!("error[DEPENDENCY-INPUT]: explicit lint analysis requires resolved facts under restricted read/import permissions");
            return false;
        }
        return true;
    }
    finish(source::load(files, restricted).and_then(|(g, expected)| emit(g, opts, &expected)))
}
pub fn resolved(path: &Path, opts: &Options) -> bool {
    finish(
        source::read(path, 16 << 20)
            .and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string()))
            .and_then(|g| emit(g, opts, &[])),
    )
}
fn finish(result: Result<bool, String>) -> bool {
    result.unwrap_or_else(|e| {
        eprintln!("error[DEPENDENCY-INPUT]: {e}");
        false
    })
}
#[cfg(test)]
mod tests;
