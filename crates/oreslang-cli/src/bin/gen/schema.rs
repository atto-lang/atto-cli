//! Strict import for the proposed scalar Schema IR reference in atto-spec #684.
//! Host-only interchange: no declaration lowering, file generation or external references.
use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::marker::PhantomData;
use std::path::Path;
use std::process::ExitCode;

const DRAFT: &str = "https://json-schema.org/draft/2020-12/schema";
const MAX_BYTES: u64 = 1024 * 1024;
const MAX_FIELDS: usize = 256;

// serde's default map deserializer silently replaces duplicate keys. Reject
// them, including equivalent escaped JSON keys, before semantic conversion.
struct UniqueMap<T>(BTreeMap<String, T>);

impl<'de, T: Deserialize<'de>> Deserialize<'de> for UniqueMap<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct UniqueVisitor<T>(PhantomData<T>);
        impl<'de, T: Deserialize<'de>> Visitor<'de> for UniqueVisitor<T> {
            type Value = UniqueMap<T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("an object with unique keys")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries = BTreeMap::new();
                while let Some(key) = map.next_key::<String>()? {
                    if entries.contains_key(&key) || entries.len() >= MAX_FIELDS {
                        return Err(de::Error::custom("duplicate key or field limit"));
                    }
                    entries.insert(key, map.next_value()?);
                }
                Ok(UniqueMap(entries))
            }
        }

        deserializer.deserialize_map(UniqueVisitor(PhantomData))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Document {
    #[serde(rename = "$schema")]
    dialect: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "additionalProperties")]
    additional_properties: bool,
    properties: UniqueMap<Property>,
    required: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Property {
    #[serde(rename = "type")]
    kind: ScalarType,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum ScalarType {
    Single(String),
    Union(Vec<String>),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    id: String,
    name: String,
    fields: UniqueMap<String>,
}

// Field declarations follow lexicographic JSON-key order, matching the
// pinned reference canonicalSchema encoding. Arrays sort by stable ID.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Field {
    id: String,
    name: String,
    nullable: bool,
    required: bool,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Object {
    fields: Vec<Field>,
    id: String,
    kind: String,
    name: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Ir {
    objects: Vec<Object>,
    profile: String,
    schema: String,
}

fn identifier(s: &str) -> bool {
    let mut bytes = s.bytes();
    s.len() <= 64
        && bytes.next().is_some_and(|c| c.is_ascii_lowercase())
        && bytes.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

fn scalar(kind: &ScalarType) -> Result<(&'static str, bool), &'static str> {
    let (name, nullable) = match kind {
        ScalarType::Single(name) => (name.as_str(), false),
        ScalarType::Union(names) if names.len() == 2 => match names.as_slice() {
            [a, b] if a == "null" && b != "null" => (b.as_str(), true),
            [a, b] if b == "null" && a != "null" => (a.as_str(), true),
            _ => return Err("unsupported nullable union"),
        },
        _ => return Err("unsupported union"),
    };
    match name {
        "boolean" => Ok(("bool", nullable)),
        "string" => Ok(("string", nullable)),
        _ => Err("unsupported scalar; cannot preserve its constraints"),
    }
}

fn import(document: Document, identity: Identity) -> Result<Ir, &'static str> {
    if document.dialect != DRAFT || document.kind != "object" || document.additional_properties {
        return Err("unsupported JSON Schema profile");
    }
    if !identifier(&identity.id) || !identifier(&identity.name) {
        return Err("invalid object identity");
    }
    let properties = document.properties.0;
    let required: BTreeSet<_> = document.required.iter().collect();
    if required.len() != document.required.len()
        || required.len() > properties.len()
        || required.iter().any(|name| !properties.contains_key(*name))
    {
        return Err("invalid required properties");
    }
    if !properties.keys().eq(identity.fields.0.keys()) {
        return Err("identity map does not match properties");
    }
    let mut ids = BTreeSet::new();
    let mut fields = Vec::with_capacity(properties.len());
    for (name, property) in &properties {
        let id = &identity.fields.0[name];
        if !identifier(name) || !identifier(id) || !ids.insert(id) {
            return Err("invalid or duplicate field identity");
        }
        let (kind, nullable) = scalar(&property.kind)?;
        fields.push(Field {
            id: id.clone(),
            name: name.clone(),
            nullable,
            required: required.contains(name),
            kind: kind.to_owned(),
        });
    }
    fields.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(Ir {
        objects: vec![Object {
            fields,
            id: identity.id,
            kind: "record".to_owned(),
            name: identity.name,
        }],
        profile: "data".to_owned(),
        schema: "atto.schema-ir.scalar.v1".to_owned(),
    })
}

fn read_input(path: &Path) -> io::Result<Vec<u8>> {
    if !fs::symlink_metadata(path)?.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "regular input file required",
        ));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "input exceeds byte limit",
        ));
    }
    Ok(bytes)
}

fn convert(document: &[u8], identity: &[u8]) -> Result<Vec<u8>, &'static str> {
    // A serde struct may accept a positional sequence. Enforce JSON object
    // shapes explicitly, then decode the original bytes (not this Value) so
    // the strict typed parser still rejects duplicate keys.
    let shape: serde_json::Value =
        serde_json::from_slice(document).map_err(|_| "invalid schema JSON")?;
    if !shape.is_object()
        || !shape
            .get("properties")
            .and_then(serde_json::Value::as_object)
            .is_some_and(|properties| properties.values().all(serde_json::Value::is_object))
    {
        return Err("invalid schema object shape");
    }
    let shape: serde_json::Value =
        serde_json::from_slice(identity).map_err(|_| "invalid identity JSON")?;
    if !shape.is_object() {
        return Err("invalid identity object shape");
    }
    let document = serde_json::from_slice(document).map_err(|_| "invalid schema JSON or shape")?;
    let identity =
        serde_json::from_slice(identity).map_err(|_| "invalid identity JSON or shape")?;
    serde_json::to_vec(&import(document, identity)?).map_err(|_| "cannot serialize Schema IR")
}

pub fn run(document: &Path, identity: &Path) -> ExitCode {
    let result = (|| -> io::Result<()> {
        let document = read_input(document)?;
        let identity = read_input(identity)?;
        let output = convert(&document, &identity)
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidData, message))?;
        let mut stdout = io::stdout().lock();
        stdout.write_all(&output)?;
        stdout.write_all(b"\n")?;
        stdout.flush()
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("atto gen schema-ir: {error}");
            ExitCode::from(2)
        }
    }
}

fn export(input: &[u8]) -> Result<Vec<u8>, &'static str> {
    // Reject positional arrays before decoding the original bytes with strict
    // typed structs. Duplicate fields remain errors on the second parse.
    let shape: serde_json::Value =
        serde_json::from_slice(input).map_err(|_| "invalid Schema IR JSON")?;
    if !shape.is_object()
        || !shape
            .get("objects")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|objects| {
                objects.iter().all(|object| {
                    object.is_object()
                        && object
                            .get("fields")
                            .and_then(serde_json::Value::as_array)
                            .is_some_and(|fields| fields.iter().all(serde_json::Value::is_object))
                })
            })
    {
        return Err("invalid Schema IR object shape");
    }
    let ir: Ir = serde_json::from_slice(input).map_err(|_| "invalid Schema IR shape")?;
    if ir.schema != "atto.schema-ir.scalar.v1" || ir.profile != "data" || ir.objects.len() != 1 {
        return Err("unsupported projection; cannot discard schema semantics");
    }
    let mut object = ir.objects.into_iter().next().expect("one record");
    if object.kind != "record"
        || !identifier(&object.id)
        || !identifier(&object.name)
        || object.fields.len() > MAX_FIELDS
    {
        return Err("invalid record identity or field limit");
    }
    object.fields.sort_by(|a, b| a.id.cmp(&b.id));
    let mut ids = BTreeSet::new();
    let mut properties = BTreeMap::new();
    let mut identities = BTreeMap::new();
    let mut required = Vec::new();
    for field in object.fields {
        if !identifier(&field.id)
            || !identifier(&field.name)
            || !ids.insert(field.id.clone())
            || identities.contains_key(&field.name)
        {
            return Err("invalid or duplicate field identity");
        }
        let kind = match field.kind.as_str() {
            "bool" => "boolean",
            "string" => "string",
            _ => return Err("unsupported scalar projection"),
        };
        let value = if field.nullable {
            serde_json::json!([kind, "null"])
        } else {
            serde_json::json!(kind)
        };
        properties.insert(field.name.clone(), serde_json::json!({ "type": value }));
        if field.required {
            required.push(field.name.clone());
        }
        identities.insert(field.name, field.id);
    }
    let envelope = serde_json::json!({
        "document": {
            "$schema": DRAFT,
            "type": "object",
            "additionalProperties": false,
            "properties": properties,
            "required": required,
        },
        "identity": { "id": object.id, "name": object.name, "fields": identities },
    });
    serde_json::to_vec(&envelope).map_err(|_| "cannot serialize JSON Schema envelope")
}

pub fn run_export(document: &Path) -> ExitCode {
    let result = (|| -> io::Result<()> {
        let input = read_input(document)?;
        let output = export(&input)
            .map_err(|message| io::Error::new(io::ErrorKind::InvalidData, message))?;
        let mut stdout = io::stdout().lock();
        stdout.write_all(&output)?;
        stdout.write_all(b"\n")?;
        stdout.flush()
    })();
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("atto gen schema-json: {error}");
            ExitCode::from(2)
        }
    }
}
