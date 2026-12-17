//! Experimental host-only workspace impact oracle, not a deployer or guest compiler.
//! Run: rustc --edition=2021 --test planner.rs -o /tmp/atto-planner-test
//! then /tmp/atto-planner-test. Inputs are normalized Git paths, with BOTH old
//! and new names for renames, supplied by a future authenticated tree-diff adapter.
//! Unknown inputs conservatively select all deployable units. Graph changes
//! must be included as changed paths (workspace manifests/lockfiles).
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug)]
pub struct Member {
    pub id: String,
    pub root: String,
    pub deps: Vec<String>,
    pub deployable: bool,
}

fn canonical_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && !path.contains(':')
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|s| !s.is_empty() && s != "." && s != "..")
}

fn contains_path(root: &str, path: &str) -> bool {
    path == root || path.strip_prefix(root).is_some_and(|s| s.starts_with('/'))
}

pub fn affected(members: &[Member], changed: &[String]) -> Result<Vec<String>, &'static str> {
    let mut index = BTreeMap::new();
    for m in members {
        if !canonical_relative(&m.root)
            || !canonical_relative(&m.id)
            || index.insert(m.id.as_str(), m).is_some()
        {
            return Err("invalid or duplicate member");
        }
    }
    for (i, m) in members.iter().enumerate() {
        if members[i + 1..]
            .iter()
            .any(|n| contains_path(&m.root, &n.root) || contains_path(&n.root, &m.root))
        {
            return Err("overlapping roots");
        }
        let mut unique = BTreeSet::new();
        if m.deps
            .iter()
            .any(|d| !index.contains_key(d.as_str()) || !unique.insert(d))
        {
            return Err("missing or duplicate dependency");
        }
    }
    // Kahn-style validation: graph must be acyclic.
    let mut resolved = BTreeSet::new();
    loop {
        let before = resolved.len();
        for m in members {
            if m.deps.iter().all(|d| resolved.contains(d.as_str())) {
                resolved.insert(m.id.as_str());
            }
        }
        if resolved.len() == members.len() {
            break;
        }
        if resolved.len() == before {
            return Err("dependency cycle");
        }
    }
    let mut selected = BTreeSet::new();
    for path in changed {
        if !canonical_relative(path) {
            return Err("invalid changed path");
        }
        // Package manifests may alter the graph itself. Full selection is safe.
        let leaf = path.rsplit('/').next().unwrap_or("");
        if leaf == "atto.workspace.toml"
            || leaf == "atto.lock"
            || leaf == ".atto.pkg.toml"
            || leaf == ".ores.pkg.toml"
        {
            selected.extend(index.keys().copied());
            continue;
        }
        match members.iter().find(|m| contains_path(&m.root, path)) {
            Some(m) => {
                selected.insert(m.id.as_str());
            }
            None => {
                selected.extend(index.keys().copied());
            }
        }
    }
    // Reverse transitive dependency closure, deterministic independent of order.
    loop {
        let before = selected.len();
        for m in members {
            if m.deps.iter().any(|d| selected.contains(d.as_str())) {
                selected.insert(m.id.as_str());
            }
        }
        if selected.len() == before {
            break;
        }
    }
    Ok(selected
        .into_iter()
        .filter(|id| index[id].deployable)
        .map(str::to_owned)
        .collect())
}

/// Explicit two-tree plan: removed units are retirement candidates, NEVER automatic
/// deletion. A graph change conservatively rebuilds every remaining unit.
/// Caller must authenticate both graphs and both sides of the Git diff.
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    pub rebuild: Vec<String>,
    pub retirement_candidates: Vec<String>,
}
pub fn plan_between(
    old: &[Member],
    new: &[Member],
    changed: &[String],
) -> Result<Plan, &'static str> {
    affected(old, &[])?;
    let selected = affected(new, changed)?;
    let signature = |members: &[Member]| {
        members
            .iter()
            .map(|m| {
                let mut deps = m.deps.clone();
                deps.sort();
                (m.id.clone(), (m.root.clone(), deps, m.deployable))
            })
            .collect::<BTreeMap<_, _>>()
    };
    let old_sig = signature(old);
    let new_sig = signature(new);
    let retirement_candidates = old_sig
        .iter()
        .filter(|(id, (_, _, deployable))| *deployable && !new_sig.get(*id).is_some_and(|x| x.2))
        .map(|(id, _)| id.clone())
        .collect();
    let rebuild = if old_sig != new_sig {
        new_sig
            .iter()
            .filter(|(_, x)| x.2)
            .map(|(id, _)| id.clone())
            .collect()
    } else {
        selected
    };
    Ok(Plan {
        rebuild,
        retirement_candidates,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn member(id: &str, root: &str, deps: &[&str], deployable: bool) -> Member {
        Member {
            id: id.into(),
            root: root.into(),
            deps: deps.iter().map(|x| x.to_string()).collect(),
            deployable,
        }
    }
    fn graph() -> Vec<Member> {
        vec![
            member("payments", "apps/payments", &["contracts"], true),
            member("orders", "apps/orders", &["domain"], true),
            member("domain", "packages/domain", &["contracts"], false),
            member("contracts", "packages/contracts", &[], false),
        ]
    }
    fn plan(paths: &[&str]) -> Vec<String> {
        affected(
            &graph(),
            &paths.iter().map(|x| x.to_string()).collect::<Vec<_>>(),
        )
        .unwrap()
    }
    #[test]
    fn removed_unit_needs_retirement_review() {
        let old = graph();
        let mut new = graph();
        new.remove(0);
        assert_eq!(
            plan_between(&old, &new, &[]).unwrap(),
            Plan {
                rebuild: vec!["orders".into()],
                retirement_candidates: vec!["payments".into()]
            }
        );
    }
    #[test]
    fn dependency_change_without_path_still_rebuilds() {
        let old = graph();
        let mut new = graph();
        new[0].deps.clear();
        assert_eq!(
            plan_between(&old, &new, &[]).unwrap().rebuild,
            vec!["orders", "payments"]
        );
    }
    #[test]
    fn graph_permutation_is_not_change() {
        let old = graph();
        let mut new = graph();
        new.reverse();
        assert!(plan_between(&old, &new, &[]).unwrap().rebuild.is_empty());
    }
    #[test]
    fn invalid_old_graph_fails_closed() {
        let mut old = graph();
        old[0].deps.push("missing".into());
        assert!(plan_between(&old, &graph(), &[]).is_err());
    }
    // Differentially exercise the ACTUAL Rust planner, not just the JS model.
    // Enumerate all DAGs on four topologically ordered nodes, all change sets,
    // and all assignments of deployable roles. Independent recursive oracle.
    #[test]
    fn exhaustive_four_member_dag_matches_independent_oracle() {
        let edges: Vec<(usize, usize)> = (0..4)
            .flat_map(|i| (i + 1..4).map(move |j| (i, j)))
            .collect();
        let ids: Vec<String> = (0..4).map(|i| format!("m{i}")).collect();
        fn reaches(node: usize, changed: usize, edges: &[(usize, usize)]) -> bool {
            changed & (1 << node) != 0
                || edges
                    .iter()
                    .any(|&(c, d)| c == node && reaches(d, changed, edges))
        }
        let mut count = 0;
        for graph_bits in 0..(1usize << edges.len()) {
            let graph_edges: Vec<_> = edges
                .iter()
                .enumerate()
                .filter(|(i, _)| graph_bits & (1 << i) != 0)
                .map(|(_, e)| *e)
                .collect();
            for changed in 0..16 {
                let paths: Vec<_> = (0..4)
                    .filter(|i| changed & (1 << i) != 0)
                    .map(|i| format!("packages/m{i}/source.atto"))
                    .collect();
                for units in 0..16 {
                    let members: Vec<_> = (0..4)
                        .map(|i| Member {
                            id: ids[i].clone(),
                            root: format!("packages/m{i}"),
                            deps: graph_edges
                                .iter()
                                .filter(|&&(c, _)| c == i)
                                .map(|&(_, d)| ids[d].clone())
                                .collect(),
                            deployable: units & (1 << i) != 0,
                        })
                        .collect();
                    let expected: Vec<_> = (0..4)
                        .filter(|&i| units & (1 << i) != 0 && reaches(i, changed, &graph_edges))
                        .map(|i| ids[i].clone())
                        .collect();
                    assert_eq!(
                        affected(&members, &paths).unwrap(),
                        expected,
                        "graph={graph_bits} changes={changed} units={units}"
                    );
                    count += 1;
                }
            }
        }
        assert_eq!(count, 16_384);
    }
    #[test]
    fn leaf() {
        assert_eq!(plan(&["apps/orders/main.atto"]), vec!["orders"]);
    }
    #[test]
    fn transitive() {
        assert_eq!(
            plan(&["packages/contracts/api.atto"]),
            vec!["orders", "payments"]
        );
    }
    #[test]
    fn clean() {
        assert!(plan(&[]).is_empty());
    }
    #[test]
    fn unknown() {
        assert_eq!(plan(&["README.md"]), vec!["orders", "payments"]);
    }
    #[test]
    fn boundary() {
        assert_eq!(
            plan(&["apps/orders2/main.atto"]),
            vec!["orders", "payments"]
        );
    }
    #[test]
    fn rename_both_names() {
        assert_eq!(
            plan(&["apps/orders/a.atto", "apps/payments/a.atto"]),
            vec!["orders", "payments"]
        );
    }
    #[test]
    fn graph_change() {
        assert_eq!(
            plan(&["apps/orders/.atto.pkg.toml"]),
            vec!["orders", "payments"]
        );
    }
    #[test]
    fn invalid_path() {
        assert!(affected(&graph(), &["../x".into()]).is_err());
    }
    #[test]
    fn missing_dep() {
        let mut g = graph();
        g[0].deps.push("missing".into());
        assert!(affected(&g, &[]).is_err());
    }
    #[test]
    fn cycle() {
        let mut g = graph();
        g[3].deps.push("orders".into());
        assert!(affected(&g, &[]).is_err());
    }
    #[test]
    fn overlap() {
        let mut g = graph();
        g[1].root = "apps/payments/nested".into();
        assert!(affected(&g, &[]).is_err());
    }
    #[test]
    fn duplicate() {
        let mut g = graph();
        g.push(g[0].clone());
        assert!(affected(&g, &[]).is_err());
    }
    #[test]
    fn order_independent() {
        let mut g = graph();
        g.reverse();
        assert_eq!(
            affected(&g, &["packages/contracts/a.atto".into()]).unwrap(),
            vec!["orders", "payments"]
        );
    }
}
