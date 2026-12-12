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
