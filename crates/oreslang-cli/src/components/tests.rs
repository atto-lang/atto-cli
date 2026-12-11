use super::*;
use serde_json::{json, Value};
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};
use zip::write::SimpleFileOptions;

const FIXTURE: &[u8] = b"fixture executable\n";
const GITHUB: &str =
    "https://github.com/atto-lang/atto-cli/releases/download/v0.1.0/atto-index.zip";

fn bytes_digest(bytes: &[u8]) -> String {
    return format!("{:x}", Sha256::digest(bytes));
}

fn zed_url(archive: &[u8]) -> String {
    return format!(
        "https://registry.zpkg.net/v1/artifacts/{}",
        bytes_digest(archive)
    );
}

fn zed_metadata(archive: &[u8], version: &str) -> Vec<u8> {
    return serde_json::to_vec(&json!({
        "schema": "zpkg.binary-artifact-metadata/v1",
        "org": "atto-lang",
        "name": "atto-index",
        "version": version,
        "platform": { "target": TARGET },
        "format": "zip",
        "sha256": bytes_digest(archive),
        "size": archive.len()
    }))
    .unwrap();
}

fn fixture_archive(executable: &[u8]) -> Vec<u8> {
    let mut archive = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let path = format!("bin/{}", Component::Index.binary());
    archive
        .start_file(
            format!("pkg/{path}"),
            SimpleFileOptions::default()
                .unix_permissions(0o755)
                .compression_method(zip::CompressionMethod::Deflated),
        )
        .unwrap();
    archive.write_all(executable).unwrap();
    archive
        .start_file("pkg/.zpkg-binary.json", SimpleFileOptions::default())
        .unwrap();
    serde_json::to_writer(
        &mut archive,
        &json!({
            "schema": "zpkg.binary-artifact/v1",
            "package": { "org": "atto-lang", "name": "atto-index", "version": "1.2.7" },
            "platform": { "target": TARGET },
            "entrypoints": { "atto-index": path },
            "files": [{
                "path": path, "executable": true,
                "sha256": bytes_digest(executable), "size": executable.len()
            }]
        }),
    )
    .unwrap();
    archive
        .start_file("pkg/README", SimpleFileOptions::default())
        .unwrap();
    archive.write_all(b"archive metadata").unwrap();
    return archive.finish().unwrap().into_inner();
}

fn manifest(archive: &[u8]) -> Value {
    return json!({
        "schema": SCHEMA,
        "launcher_version": env!("CARGO_PKG_VERSION"),
        "target": TARGET,
        "components": [{
            "component": "index",
            "version": "1.2.7",
            "archive": { "size": archive.len(), "sha256": bytes_digest(archive) },
            "executable": { "size": FIXTURE.len(), "sha256": bytes_digest(FIXTURE) },
            "urls": [GITHUB, zed_url(archive)]
        }]
    });
}

fn catalog(manifest: &Value) -> io::Result<Catalog> {
    return Catalog::parse(&serde_json::to_vec(manifest).unwrap());
}

#[test]
fn embedded_catalog_matches_launcher_and_target() {
    Catalog::embedded().unwrap();
}

#[test]
fn assembles_catalog_from_release_inventory() {
    let archive = fixture_archive(FIXTURE);
    let mut input = json!([{
        "component": "index",
        "version": "1.2.7",
        "archive": "index.zip",
        "zed": true
    }]);
    let directory = tempfile::tempdir().unwrap();
    let inventory = directory.path().join("inventory.json");
    fs::write(directory.path().join("index.zip"), &archive).unwrap();
    fs::write(&inventory, serde_json::to_vec(&input).unwrap()).unwrap();
    let catalog = Catalog::parse(&assemble_catalog(&inventory).unwrap()).unwrap();
    let package = catalog.get(Component::Index).unwrap();
    assert_eq!(package.zed_package.as_deref(), Some("atto-index"));
    assert_eq!(package.archive.sha256, bytes_digest(&archive));
    assert_eq!(package.executable.sha256, bytes_digest(FIXTURE));
    input[0]["version"] = json!("1.2.8");
    fs::write(&inventory, serde_json::to_vec(&input).unwrap()).unwrap();
    assert!(assemble_catalog(&inventory).is_err());
}

#[test]
fn installs_from_the_qualified_zed_registry_then_runs_offline() {
    let archive = fixture_archive(FIXTURE);
    let mut document = manifest(&archive);
    document["components"][0]["zed_package"] = json!("atto-index");
    let catalog = catalog(&document).unwrap();
    let package = catalog.get(Component::Index).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let requests = AtomicUsize::new(0);
    let path = install(package, cache.path(), false, |url| {
        match requests.fetch_add(1, Ordering::SeqCst) {
            0 => {
                assert_eq!(url, format!("{ZED_API}/v1/packages/atto-lang/atto-index/versions/1.2.7/artifacts/{TARGET}/zip"));
                Ok(Box::new(Cursor::new(zed_metadata(&archive, "1.2.7"))))
            }
            1 => {
                assert_eq!(url, zed_url(&archive));
                Ok(Box::new(Cursor::new(archive.clone())))
            }
            _ => panic!("qualified install must not fetch a GitHub mirror"),
        }
    }).unwrap();
    assert_eq!(requests.load(Ordering::SeqCst), 2);
    assert_eq!(fs::read(&path).unwrap(), FIXTURE);
    assert_eq!(
        install(package, cache.path(), true, |_| unreachable!()).unwrap(),
        path
    );
}

#[test]
fn rejects_mismatched_zed_metadata_without_falling_back() {
    let archive = fixture_archive(FIXTURE);
    let mut document = manifest(&archive);
    document["components"][0]["zed_package"] = json!("atto-index");
    let catalog = catalog(&document).unwrap();
    let package = catalog.get(Component::Index).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let requests = AtomicUsize::new(0);
    let error = install(package, cache.path(), false, |_| {
        assert_eq!(requests.fetch_add(1, Ordering::SeqCst), 0);
        Ok(Box::new(Cursor::new(zed_metadata(&archive, "1.2.8"))))
    })
    .unwrap_err();
    assert!(error
        .to_string()
        .contains("differs from the pinned component"));
    assert_eq!(requests.load(Ordering::SeqCst), 1);
}

#[test]
fn installs_pinned_zed_blob_when_qualified_metadata_is_unavailable() {
    let archive = fixture_archive(FIXTURE);
    let mut document = manifest(&archive);
    document["components"][0]["zed_package"] = json!("atto-index");
    let catalog = catalog(&document).unwrap();
    let package = catalog.get(Component::Index).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let path = install(package, cache.path(), false, |url| {
        if url.starts_with(ZED_API) {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "older registry deployment",
            ));
        }
        assert_eq!(url, zed_url(&archive));
        return Ok(Box::new(Cursor::new(archive.clone())));
    })
    .unwrap();
    assert_eq!(fs::read(path).unwrap(), FIXTURE);
}

#[test]
fn rejects_wrong_release_platform_and_unbound_dependencies() {
    let mut document = manifest(&fixture_archive(FIXTURE));
    assert!(catalog(&document).is_ok());
    for (key, value) in [("launcher_version", "0.0.0"), ("target", "wrong-target")] {
        let mut invalid = document.clone();
        invalid[key] = json!(value);
        assert!(catalog(&invalid).is_err());
    }
    let entry = document["components"][0].clone();
    document["components"].as_array_mut().unwrap().push(entry);
    assert!(catalog(&document).is_err());
    document["components"].as_array_mut().unwrap().pop();
    document["components"][0]["compiler"] = json!("compiler");
    assert!(catalog(&document).is_err());
}

#[test]
fn rejects_unapproved_origins_and_unpinned_artifacts() {
    let document = manifest(&fixture_archive(FIXTURE));
    let mut invalid = document.clone();
    invalid["components"][0]["urls"] = json!(["http://github.com/atto-lang/a.zip"]);
    assert!(catalog(&invalid).is_err());
    invalid["components"][0]["urls"] = json!(["https://github.com.invalid/atto-lang/a.zip"]);
    assert!(catalog(&invalid).is_err());
    invalid["components"][0]["urls"] =
        json!(["https://github.com/atto-lang/atto-cli/releases/latest/download/atto-index.zip"]);
    assert!(catalog(&invalid).is_err());
    invalid["components"][0]["urls"] = json!([zed_url(b"different archive")]);
    assert!(catalog(&invalid).is_err());
    let mut invalid = document;
    invalid["components"][0]["archive"]["sha256"] = json!("latest");
    assert!(catalog(&invalid).is_err());
}

#[test]
fn installs_from_mirror_and_reuses_verified_cache_offline() {
    let archive = fixture_archive(FIXTURE);
    let catalog = catalog(&manifest(&archive)).unwrap();
    let package = catalog.get(Component::Index).unwrap();
    let cache = tempfile::tempdir().unwrap();
    assert!(install(package, cache.path(), true, |_| unreachable!()).is_err());

    let path = install(package, cache.path(), false, |url| {
        if url == GITHUB {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                "fixture: first mirror unavailable",
            ));
        }
        assert_eq!(url, zed_url(&archive));
        return Ok(Box::new(Cursor::new(archive.clone())));
    })
    .unwrap();
    assert_eq!(fs::read(&path).unwrap(), FIXTURE);
    assert!(!path.with_file_name("README").exists());
    let offline = install(package, cache.path(), true, |_| unreachable!()).unwrap();
    assert_eq!(path, offline);
}

#[test]
fn never_publishes_corrupt_download_or_wrong_executable() {
    let correct = fixture_archive(FIXTURE);
    let expected = catalog(&manifest(&correct)).unwrap();
    let package = expected.get(Component::Index).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let entry = cache
        .path()
        .join("index")
        .join(&package.executable.sha256)
        .join(Component::Index.binary());
    let corrupt = [0; 32];
    assert!(install(package, cache.path(), false, |_| {
        Ok(Box::new(Cursor::new(corrupt)))
    })
    .is_err());
    assert!(!entry.exists());

    let wrong = fixture_archive(b"fixture executablf\n");
    let wrong_document = manifest(&wrong);
    let wrong_catalog = catalog(&wrong_document).unwrap();
    let wrong_package = wrong_catalog.get(Component::Index).unwrap();
    assert!(install(wrong_package, cache.path(), false, |_| {
        Ok(Box::new(Cursor::new(wrong.clone())))
    })
    .is_err());
    assert!(!entry.exists());

    let path = install(package, cache.path(), false, |_| {
        Ok(Box::new(Cursor::new(correct.clone())))
    })
    .unwrap();
    fs::write(path, b"fixture executablf\n").unwrap();
    assert!(install(package, cache.path(), true, |_| unreachable!()).is_err());
}

#[test]
fn concurrent_installers_download_once() {
    let archive = fixture_archive(FIXTURE);
    let catalog = catalog(&manifest(&archive)).unwrap();
    let package = catalog.get(Component::Index).unwrap();
    let cache = tempfile::tempdir().unwrap();
    let downloads = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        let launch = || {
            install(package, cache.path(), false, |_| {
                downloads.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(Cursor::new(archive.clone())))
            })
            .unwrap()
        };
        let one = scope.spawn(launch);
        let two = scope.spawn(launch);
        assert_eq!(one.join().unwrap(), two.join().unwrap());
    });
    assert_eq!(downloads.load(Ordering::SeqCst), 1);
}
