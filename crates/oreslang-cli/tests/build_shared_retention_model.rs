//! Abstract two-recipe, shared-object retention model. No filesystem or receipt authority.
use std::collections::{HashSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct State {
    // 0 = absent, 1 or 2 = immutable abstract object identity.
    ledger: [u8; 2],
    roots: [u8; 2],
    leases: [u8; 2],
    objects: u8,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mutation { None, IgnoreLease, IgnoreRoot, ForgetLedger }

fn bit(v: u8) -> u8 { 1 << (v - 1) }
fn retained(s: State, v: u8) -> bool {
    s.roots.contains(&v) || s.leases.contains(&v)
}
fn successors(s: State, m: Mutation) -> Vec<State> {
    let mut out = Vec::new();
    for i in 0..2 {
        for v in 1..=2 {
            // Verified publication is an assumed atomic event, never overwrites history.
            if s.ledger[i] == 0 || s.ledger[i] == v {
                let mut t = s;
                t.ledger[i] = v;
                t.objects |= bit(v);
                out.push(t);
            }
        }
        let v = s.ledger[i];
        if v != 0 && s.objects & bit(v) != 0 && s.roots[i] == 0 {
            let mut t = s;
            t.roots[i] = v;
            out.push(t);
        }
        if s.roots[i] != 0 {
            let mut t = s;
            t.roots[i] = 0;
            out.push(t);
        }
        // Reader acquisition starts from a live root, then retains its own lease.
        if s.roots[i] != 0 && s.leases[i] == 0 {
            let mut t = s;
            t.leases[i] = s.roots[i];
            out.push(t);
        }
        if s.leases[i] != 0 {
            let mut t = s;
            t.leases[i] = 0;
            out.push(t);
        }
    }
    for v in 1..=2 {
        if s.objects & bit(v) != 0
            && (!s.roots.contains(&v) || m == Mutation::IgnoreRoot)
            && (!s.leases.contains(&v) || m == Mutation::IgnoreLease) {
            let mut t = s;
            t.objects &= !bit(v);
            if m == Mutation::ForgetLedger {
                for w in &mut t.ledger {
                    if *w == v { *w = 0; }
                }
            }
            out.push(t);
        }
    }
    out
}
fn check(s: State, t: State) -> Result<(), &'static str> {
    for v in 1..=2 {
        if retained(t, v) && t.objects & bit(v) == 0 {
            return Err("retained object removed");
        }
    }
    for i in 0..2 {
        if s.ledger[i] != 0 && s.ledger[i] != t.ledger[i] {
            return Err("immutable witness lost");
        }
        if t.roots[i] != 0 && t.roots[i] != t.ledger[i] {
            return Err("root identity");
        }
        if t.leases[i] != 0 && t.leases[i] != t.ledger[i] {
            return Err("lease identity");
        }
    }
    Ok(())
}
fn explore(m: Mutation) -> Result<(usize, usize), &'static str> {
    let initial = State { ledger: [0; 2], roots: [0; 2], leases: [0; 2], objects: 0 };
    let mut seen = HashSet::from([initial]);
    let mut queue = VecDeque::from([initial]);
    let mut edges = 0;
    while let Some(s) = queue.pop_front() {
        for t in successors(s, m) {
            edges += 1;
            check(s, t)?;
            if seen.insert(t) { queue.push_back(t); }
        }
    }
    Ok((seen.len(), edges))
}
#[test]
fn all_reachable_shared_retention_states() {
    let (states, edges) = explore(Mutation::None).unwrap();
    assert!(states > 0 && edges > states);
    println!("SHARED_RETENTION_MODEL_PASS states={states} transitions={edges}");
}
#[test]
fn collection_cannot_ignore_reader_or_live_root() {
    assert_eq!(explore(Mutation::IgnoreLease), Err("retained object removed"));
    assert_eq!(explore(Mutation::IgnoreRoot), Err("retained object removed"));
}
#[test]
fn collecting_bytes_does_not_forget_recipe_witness() {
    assert_eq!(explore(Mutation::ForgetLedger), Err("immutable witness lost"));
}
#[test]
fn shared_object_survives_until_last_root_and_lease_release() {
    let s = State { ledger: [1, 1], roots: [0, 1], leases: [1, 0], objects: 1 };
    assert!(successors(s, Mutation::None).iter().all(|t| t.objects & 1 != 0));
    let t = State { roots: [0, 0], ..s };
    assert!(successors(t, Mutation::None).iter().all(|u| u.objects & 1 != 0));
    let u = State { leases: [0, 0], ..t };
    assert!(successors(u, Mutation::None).iter().any(|v| v.objects == 0 && v.ledger == [1, 1]));
}
