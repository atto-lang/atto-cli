use semver::Version;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::{fs, path::Path, process::ExitCode};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttoCliManifest {
    schema_version: Option<String>,
    package: AttoPackage,
    cli: Cli,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AttoPackage {
    name: String,
    version: String,
    kind: Option<String>,
    description: String,
    license: String,
    repository: Repository,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cli {
    name: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Repository {
    vcs: String,
    url: String,
}

#[derive(Serialize)]
struct ZedManifest {
    package: ZedPackage,
    bin: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct ZedPackage {
    org: &'static str,
    name: String,
    version: String,
    description: String,
    license: String,
    repository: Repository,
}

fn valid_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    return bytes
        .next()
        .is_some_and(|first| first.is_ascii_lowercase() || first.is_ascii_digit())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
}

fn zed_manifest(path: &Path) -> Result<String, Box<dyn std::error::Error>> {
    if path.file_name().and_then(|name| name.to_str()) != Some(".atto.cli.toml") {
        return Err("expected a .atto.cli.toml manifest".into());
    }
    let directory = path.parent().ok_or("missing CLI manifest directory")?;
    for conflicting in [".atto.toml", ".atto.pkg.toml"] {
        if directory.join(conflicting).try_exists()? {
            return Err(
                format!("ambiguous Atto manifests: .atto.cli.toml and {conflicting}").into(),
            );
        }
    }

    let manifest: AttoCliManifest = toml::from_str(&fs::read_to_string(path)?)?;
    let package = manifest.package;
    let name = manifest.cli.name;
    if manifest
        .schema_version
        .as_deref()
        .is_some_and(|version| version != "1")
        || package.kind.as_deref().is_some_and(|kind| kind != "cli")
        || !valid_name(&package.name)
        || !valid_name(&name)
    {
        return Err("invalid Atto CLI manifest identity".into());
    }
    Version::parse(&package.version)?;
    if package.repository.vcs != "git"
        || !package
            .repository
            .url
            .starts_with("https://github.com/atto-lang/")
    {
        return Err("expected an AttoLang GitHub repository".into());
    }

    let projection = ZedManifest {
        package: ZedPackage {
            org: "atto-lang",
            name: package.name,
            version: package.version,
            description: package.description,
            license: package.license,
            repository: package.repository,
        },
        bin: BTreeMap::from([(
            name.clone(),
            format!("bin/{name}{}", std::env::consts::EXE_SUFFIX),
        )]),
    };
    return Ok(toml::to_string_pretty(&projection)?);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_all_atto_cli_packages() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (source, executable) in [
            (".atto.cli.toml", "atto"),
            (
                "packaging/components/atto-build/.atto.cli.toml",
                "atto-build",
            ),
            ("packaging/components/atto-run/.atto.cli.toml", "atto-run"),
            ("packaging/components/atto-gen/.atto.cli.toml", "atto-gen"),
        ] {
            let zed = zed_manifest(&root.join(source)).unwrap();
            let zed: toml::Value = toml::from_str(&zed).unwrap();
            assert_eq!(zed["package"]["org"].as_str(), Some("atto-lang"));
            assert_eq!(zed["package"]["name"].as_str(), Some(executable));
            assert_eq!(
                zed["package"]["version"].as_str(),
                Some(env!("CARGO_PKG_VERSION"))
            );
            assert_eq!(
                zed["bin"][executable].as_str(),
                Some(format!("bin/{executable}{}", std::env::consts::EXE_SUFFIX).as_str())
            );
        }
    }

    #[test]
    fn rejects_ambiguous_package_kinds() {
        let directory = tempfile::tempdir().unwrap();
        let cli = directory.path().join(".atto.cli.toml");
        fs::write(&cli, "").unwrap();
        fs::write(directory.path().join(".atto.pkg.toml"), "").unwrap();
        let error = zed_manifest(&cli).unwrap_err();
        assert!(error.to_string().contains("ambiguous Atto manifests"));
    }
}

fn main() -> ExitCode {
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    let [input] = args.as_slice() else {
        eprintln!("usage: zed-cli-manifest .atto.cli.toml");
        return ExitCode::from(2);
    };
    match zed_manifest(Path::new(input)) {
        Ok(manifest) => {
            print!("{manifest}");
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            eprintln!("zed-cli-manifest: {error}");
            return ExitCode::from(2);
        }
    }
}
