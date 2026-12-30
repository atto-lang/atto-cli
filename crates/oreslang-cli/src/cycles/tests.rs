use super::*;
use std::fs;
fn local(a: &str, b: &str, manifest: &str, opts: Options) -> Vec<Diagnostic> {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.atto");
    fs::write(&path, a).unwrap();
    fs::write(tmp.path().join("b.atto"), b).unwrap();
    fs::write(tmp.path().join(".atto.pkg.toml"), manifest).unwrap();
    let (mut g, expected) = source::load(&[path], false).unwrap();
    analyze(&mut g, &opts, &expected).unwrap()
}
const A: &str = "import namespace b from \"./b.atto\";";
const B: &str = "import namespace a from \"./a.atto\";";
#[test]
fn local_cycle() {
    let d = local(A, B, "", Options::default());
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].code, "W-CIRCULAR-IMPORT");
    assert_eq!(d[0].path.len(), 2);
}
#[test]
fn suppression_is_local() {
    for attr in [
        "@allow(circular_imports)",
        "#[allow(circular_imports)]",
        "#![allow(\n circular_imports, reason = \"tree\"\n)]",
        "#[expect(circular_imports)]",
    ] {
        assert!(local(&format!("{attr}\n{A}"), B, "", Options::default()).is_empty());
    }
    let d = local(
        &format!("#[allow(circular_imports)] {A} {B}"),
        B,
        "",
        Options::default(),
    );
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].path.len(), 1);
}
#[test]
fn sticky_forbid() {
    let d = local(
        &format!("#![allow(circular_imports)] {A}"),
        B,
        "[lints]\ncircular_imports='forbid'",
        Options {
            allow: Some("circular_imports".into()),
            ..Default::default()
        },
    );
    assert!(d[0].error);
}
#[test]
fn deny_warnings_and_expect() {
    let d = local(
        &format!("#![expect(circular_imports)] {A}"),
        "",
        "",
        Options {
            deny_warnings: true,
            ..Default::default()
        },
    );
    assert!(d[0].error && d[0].code.contains("UNFULFILLED"));
}
#[test]
fn ignore_text() {
    assert!(local(
        "// import namespace b;\n /* import namespace b; */ \"import namespace b;\"",
        B,
        "",
        Options::default()
    )
    .is_empty());
}
#[test]
fn mandatory_errors() {
    for kind in [
        Kind::Alias,
        Kind::Initialization,
        Kind::InlineLayout,
        Kind::Supervision,
        Kind::UnsafeUpgrade,
        Kind::ActorRef,
        Kind::Message,
    ] {
        let mut graph = Graph {
            version: 1,
            edges: vec![Edge {
                kind,
                from: "a".into(),
                to: "a".into(),
                file: "a.atto".into(),
                line: 1,
                column: 1,
                policy: Policy::new(),
                expects: vec![],
            }],
        };
        let d = analyze(
            &mut graph,
            &Options {
                allow: Some(LINTS.join(",")),
                ..Default::default()
            },
            &[],
        )
        .unwrap();
        assert_eq!(
            d.iter().any(|d| d.error),
            !matches!(kind, Kind::ActorRef | Kind::Message)
        );
    }
}
#[test]
fn exhaustive_small_graphs() {
    // Independent transitive closure oracle over every directed three-node graph.
    for bits in 0u32..512 {
        let mut reach = [[false; 3]; 3];
        let mut edges = vec![];
        for (i, row) in reach.iter_mut().enumerate() {
            for (j, r) in row.iter_mut().enumerate() {
                if bits & (1 << (i * 3 + j)) != 0 {
                    *r = true;
                    edges.push(Edge {
                        kind: Kind::Import,
                        from: i.to_string(),
                        to: j.to_string(),
                        file: "a".into(),
                        line: 1,
                        column: 1,
                        policy: Policy::new(),
                        expects: vec![],
                    });
                }
            }
        }
        for k in 0..3 {
            for i in 0..3 {
                for j in 0..3 {
                    reach[i][j] |= reach[i][k] && reach[k][j];
                }
            }
        }
        let ids: Vec<_> = (0..edges.len()).collect();
        let actual: BTreeSet<_> = components(&edges, &ids).into_iter().flatten().collect();
        for (i, e) in edges.iter().enumerate() {
            assert_eq!(
                actual.contains(&i),
                reach[e.to.parse::<usize>().unwrap()][e.from.parse::<usize>().unwrap()]
            );
        }
    }
}
