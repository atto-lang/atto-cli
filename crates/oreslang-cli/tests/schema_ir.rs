use serde_json::{json, Value};
use std::fs;
use std::process::{Command, Output};
use tempfile::TempDir;

const DOCUMENT: &str = r#"{"$schema":"https://json-schema.org/draft/2020-12/schema","type":"object","additionalProperties":false,"properties":{"email":{"type":"string"},"name":{"type":["null","string"]},"active":{"type":"boolean"}},"required":["email","name"]}"#;
const IDENTITY: &str =
    r#"{"id":"user_v1","name":"user","fields":{"email":"f1","name":"f2","active":"f3"}}"#;

fn invoke(dir: &TempDir, document: &str, identity: &str) -> Output {
    let schema = dir.path().join("schema.json");
    let identities = dir.path().join("identity.json");
    fs::write(&schema, document).unwrap();
    fs::write(&identities, identity).unwrap();
    Command::new(env!("CARGO_BIN_EXE_atto-gen"))
        .arg("schema-ir")
        .arg(&schema)
        .arg("--identity")
        .arg(&identities)
        .current_dir(dir.path())
        .output()
        .unwrap()
}

#[test]
fn canonical_bytes_match_reference_and_preserve_presence() {
    let dir = tempfile::tempdir().unwrap();
    let first = invoke(&dir, DOCUMENT, IDENTITY);
    assert!(first.status.success(), "{first:?}");
    let expected = concat!(
        r#"{"objects":[{"fields":["#,
        r#"{"id":"f1","name":"email","nullable":false,"required":true,"type":"string"},"#,
        r#"{"id":"f2","name":"name","nullable":true,"required":true,"type":"string"},"#,
        r#"{"id":"f3","name":"active","nullable":false,"required":false,"type":"bool"}],"#,
        r#""id":"user_v1","kind":"record","name":"user"}],"profile":"data","schema":"atto.schema-ir.scalar.v1"}"#,
        "\n"
    );
    assert_eq!(first.stdout, expected.as_bytes());
    let mut reordered: Value = serde_json::from_str(DOCUMENT).unwrap();
    reordered["required"] = json!(["name", "email"]);
    reordered["properties"]["name"]["type"] = json!(["string", "null"]);
    let second = invoke(&dir, &reordered.to_string(), IDENTITY);
    assert_eq!(second.status.code(), Some(0));
    assert_eq!(second.stdout, first.stdout);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[test]
fn rejects_unsupported_or_ambiguous_schema_without_partial_output() {
    let dir = tempfile::tempdir().unwrap();
    for (doc, identity) in [
        (DOCUMENT.replace("false", "true"), IDENTITY.to_owned()),
        (
            DOCUMENT.replace(r#""type":"string""#, r#""type":"integer""#),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.replace(r#""type":"string""#, r#""type":"string","minLength":1"#),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.replace(
                r#""type":"string""#,
                r#""$ref":"https://example.invalid/schema""#,
            ),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.replace(r#""email","name""#, r#""email","email""#),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.replace(r#""email","name""#, r#""email","unknown""#),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.replace(r#""type":"string""#, r#""type":"string","type":"boolean""#),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.replace(
                r#""email":{"type":"string"}"#,
                r#""email":{"type":"string"},"\u0065mail":{"type":"boolean"}"#,
            ),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.replace(r#"{"type":"string"}"#, r#"["string"]"#),
            IDENTITY.to_owned(),
        ),
        (
            DOCUMENT.to_owned(),
            IDENTITY.replace(r#""name":"f2""#, r#""name":"f1""#),
        ),
        (
            DOCUMENT.to_owned(),
            IDENTITY.replace(r#","active":"f3""#, ""),
        ),
        (
            DOCUMENT.to_owned(),
            IDENTITY.replace(r#""email":"f1""#, r#""email":"f1","email":"f2""#),
        ),
        (DOCUMENT.to_owned(), IDENTITY.replace("user_v1", "User-V1")),
        ("[]".to_owned(), IDENTITY.to_owned()),
        (" ".repeat(1024 * 1024 + 1), IDENTITY.to_owned()),
    ] {
        let out = invoke(&dir, &doc, &identity);
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(out.stdout.is_empty());
        assert!(!out.stderr.is_empty());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }
}

#[test]
fn export_preserves_identity_and_refuses_lossy_profiles() {
    let dir = tempfile::tempdir().unwrap();
    let input = invoke(&dir, DOCUMENT, IDENTITY);
    assert_eq!(input.status.code(), Some(0));
    let ir: Value = serde_json::from_slice(&input.stdout).unwrap();
    let path = dir.path().join("ir.json");
    let export = |bytes: &[u8]| {
        fs::write(&path, bytes).unwrap();
        Command::new(env!("CARGO_BIN_EXE_atto-gen"))
            .arg("schema-json")
            .arg(&path)
            .output()
            .unwrap()
    };
    let output = export(&input.stdout);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let envelope: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        envelope["identity"],
        serde_json::from_str::<Value>(IDENTITY).unwrap()
    );
    let again = invoke(
        &dir,
        &envelope["document"].to_string(),
        &envelope["identity"].to_string(),
    );
    assert_eq!(again.stdout, input.stdout);
    let mut reordered = ir.clone();
    reordered["objects"][0]["fields"]
        .as_array_mut()
        .unwrap()
        .reverse();
    assert_eq!(
        export(reordered.to_string().as_bytes()).stdout,
        output.stdout
    );

    let mut cases = Vec::new();
    let mut unsupported = ir.clone();
    unsupported["profile"] = json!("sqlite");
    cases.push(unsupported);
    let mut unsupported = ir.clone();
    unsupported["objects"][0]["fields"][0]["type"] = json!("i64");
    cases.push(unsupported);
    let mut duplicate = ir.clone();
    duplicate["objects"][0]["fields"][1]["id"] = json!("f1");
    cases.push(duplicate);
    let mut duplicate = ir.clone();
    duplicate["objects"][0]["fields"][1]["name"] = json!("email");
    cases.push(duplicate);
    let mut multi = ir.clone();
    multi["objects"]
        .as_array_mut()
        .unwrap()
        .push(ir["objects"][0].clone());
    cases.push(multi);
    let mut unknown = ir.clone();
    unknown["objects"][0]["fields"][0]["constraint"] = json!("unknown");
    cases.push(unknown);
    for value in cases {
        let out = export(value.to_string().as_bytes());
        assert_eq!(out.status.code(), Some(2), "{out:?}");
        assert!(out.stdout.is_empty());
    }
    let duplicate = String::from_utf8(input.stdout)
        .unwrap()
        .replace(r#""nullable":false"#, r#""nullable":false,"nullable":true"#);
    let out = export(duplicate.as_bytes());
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}
