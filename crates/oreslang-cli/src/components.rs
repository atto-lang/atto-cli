use fs2::FileExt;
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;

const CATALOG_BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/component-catalog.json"));
const TARGET: &str = env!("ATTO_COMPONENT_TARGET");
const SCHEMA: &str = "atto.components.v1";
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const MAX_DESCRIPTOR_BYTES: u64 = 64 * 1024;
const ZED_API: &str = "https://api.zpkg.net";
const ZED_ARTIFACTS: &str = "https://registry.zpkg.net/v1/artifacts/";

pub const COMPILER_ENV: &str = "ATTO_MANAGED_COMPILER";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum Component {
    Build,
    Run,
    Index,
    Gen,
    Test,
    Coverage,
    Debugger,
    Debug,
    Format,
    Replay,
    Env,
    Analyze,
    Profile,
    Compiler,
    WasmCompiler,
    Runtime,
}

impl Component {
    pub fn name(self) -> &'static str {
        return match self {
            Self::Build => "build",
            Self::Run => "run",
            Self::Index => "index",
            Self::Gen => "gen",
            Self::Test => "test",
            Self::Coverage => "coverage",
            Self::Debugger => "debugger",
            Self::Debug => "debug",
            Self::Format => "format",
            Self::Replay => "replay",
            Self::Env => "env",
            Self::Analyze => "analyze",
            Self::Profile => "profile",
            Self::Compiler => "compiler",
            Self::WasmCompiler => "wasm-compiler",
            Self::Runtime => "runtime",
        };
    }

    fn executable_name(self) -> String {
        return match self {
            Self::Compiler | Self::WasmCompiler => String::from("attoc"),
            Self::Runtime => String::from("oreslang-compiler"),
            Self::Analyze => String::from("ores-analyze"),
            Self::Profile => String::from("atto-profiler"),
            _ => format!("atto-{}", self.name()),
        };
    }

    pub fn binary(self) -> String {
        return self.executable_name() + std::env::consts::EXE_SUFFIX;
    }

    fn is_backend(self) -> bool {
        return matches!(self, Self::Compiler | Self::WasmCompiler | Self::Runtime);
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    schema: String,
    launcher_version: String,
    target: String,
    components: Vec<Package>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Package {
    component: Component,
    version: String,
    archive: Fingerprint,
    executable: Fingerprint,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    zed_package: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    urls: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    compiler: Option<Component>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Fingerprint {
    size: u64,
    sha256: String,
}

fn invalid(message: impl Into<String>) -> io::Error {
    return io::Error::new(io::ErrorKind::InvalidData, message.into());
}

impl Fingerprint {
    fn read(mut input: impl Read) -> io::Result<Self> {
        let mut hash = Sha256::new();
        let size = io::copy(&mut input.by_ref().take(MAX_BYTES + 1), &mut hash)?;
        let fingerprint = Self {
            size,
            sha256: format!("{:x}", hash.finalize()),
        };
        fingerprint.validate()?;
        return Ok(fingerprint);
    }

    fn validate(&self) -> io::Result<()> {
        if (1..=MAX_BYTES).contains(&self.size)
            && self.sha256.len() == 64
            && self
                .sha256
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Ok(());
        }
        return Err(invalid("invalid component length or SHA-256"));
    }

    fn copy_verified(&self, input: impl Read, mut output: impl Write) -> io::Result<()> {
        let mut digest = Sha256::new();
        let mut buffer = [0u8; 16 * 1024];
        let mut copied = 0;
        let mut input = input.take(self.size + 1);
        loop {
            let read = input.read(&mut buffer)?;
            if read == 0 {
                break;
            }
            copied += read as u64;
            if copied > self.size {
                return Err(invalid("component exceeds its pinned length"));
            }
            digest.update(&buffer[..read]);
            output.write_all(&buffer[..read])?;
        }
        if copied != self.size || format!("{:x}", digest.finalize()) != self.sha256 {
            return Err(invalid(
                "component differs from its pinned length or SHA-256",
            ));
        }
        return Ok(());
    }
}

impl Catalog {
    pub fn embedded() -> io::Result<Option<Self>> {
        if CATALOG_BYTES.is_empty() {
            return Ok(None);
        }
        return Self::parse(CATALOG_BYTES).map(Some);
    }

    fn parse(bytes: &[u8]) -> io::Result<Self> {
        let catalog: Self = serde_json::from_slice(bytes).map_err(io::Error::other)?;
        if catalog.schema != SCHEMA
            || catalog.launcher_version != env!("CARGO_PKG_VERSION")
            || catalog.target != TARGET
        {
            return Err(invalid(
                "component catalog does not match this launcher version and target",
            ));
        }

        let mut ids = HashSet::new();
        for package in &catalog.components {
            if !ids.insert(package.component) {
                return Err(invalid("duplicate component in release catalog"));
            }
            Version::parse(&package.version).map_err(io::Error::other)?;
            package.archive.validate()?;
            package.executable.validate()?;
            if package.urls.len() > 3
                || (package.urls.is_empty() && package.zed_package.is_none())
                || package
                    .urls
                    .iter()
                    .any(|url| !approved_url(url, &package.archive.sha256))
            {
                return Err(invalid(
                    "component catalog requires approved HTTPS download URLs",
                ));
            }
            if package
                .zed_package
                .as_deref()
                .is_some_and(|name| !is_package_name(name))
            {
                return Err(invalid("invalid Zed package name in component catalog"));
            }
            if matches!(package.component, Component::Build | Component::Run)
                && package.compiler.is_none()
            {
                return Err(invalid(
                    "build and run must name a pinned compiler dependency",
                ));
            }
            if let Some(compiler) = package.compiler {
                if !compiler.is_backend()
                    || !matches!(
                        package.component,
                        Component::Build | Component::Run | Component::Index
                    )
                {
                    return Err(invalid("invalid component compiler dependency"));
                }
            }
        }
        if catalog
            .components
            .iter()
            .filter_map(|package| package.compiler)
            .any(|compiler| !ids.contains(&compiler))
        {
            return Err(invalid("component catalog omits the required compiler"));
        }
        return Ok(catalog);
    }

    fn get(&self, component: Component) -> Option<&Package> {
        return self
            .components
            .iter()
            .find(|package| package.component == component);
    }

    pub fn versions(&self) -> impl Iterator<Item = (Component, &str)> {
        return self
            .components
            .iter()
            .map(|package| (package.component, package.version.as_str()));
    }

    pub fn preinstall(&self, components: &[Component]) -> io::Result<()> {
        for &component in components {
            if self.get(component).is_none() {
                return Err(invalid(format!(
                    "{} is unavailable in the selected toolchain",
                    component.name()
                )));
            }
        }
        for &component in components {
            let needs_compiler = self
                .get(component)
                .and_then(|package| package.compiler)
                .is_some();
            self.resolve(component, needs_compiler)?;
        }
        return Ok(());
    }

    /// Check selected release-pinned executables without downloading or installing.
    /// An empty selection requires every catalog entry to be present and verified.
    pub fn verify(&self, components: &[Component]) -> io::Result<()> {
        let root = cache_root()?;
        let selected: Vec<_> = if components.is_empty() {
            self.components
                .iter()
                .map(|package| package.component)
                .collect()
        } else {
            components.to_vec()
        };
        for component in selected {
            let package = self.get(component).ok_or_else(|| {
                invalid(format!(
                    "{} is unavailable in the selected toolchain",
                    component.name()
                ))
            })?;
            verify_installed(package, &root)?;
            if let Some(backend) = package.compiler {
                let dependency = self.get(backend).expect("validated compiler dependency");
                verify_installed(dependency, &root)?;
            }
        }
        return Ok(());
    }

    pub fn import(&self, component: Component, archive: &Path) -> io::Result<()> {
        let package = self.get(component).ok_or_else(|| {
            invalid(format!(
                "{} is unavailable in the selected toolchain",
                component.name()
            ))
        })?;
        if !fs::metadata(archive)?.is_file() {
            return Err(invalid("component archive must be a regular file"));
        }
        let mut file = File::open(archive)?;
        package.archive.copy_verified(&mut file, io::sink())?;
        file.seek(SeekFrom::Start(0))?;
        let root = cache_root()?;
        install_from(package, &root, false, || Ok(Box::new(file)))?;
        return Ok(());
    }

    pub fn resolve(
        &self,
        component: Component,
        needs_compiler: bool,
    ) -> io::Result<Option<Resolved>> {
        let Some(package) = self.get(component) else {
            return Ok(None);
        };
        let root = cache_root()?;
        let offline = std::env::var_os("ATTO_COMPONENTS_OFFLINE").as_deref() == Some("1".as_ref());
        return self
            .resolve_package(package, needs_compiler, &root, offline, download)
            .map(Some);
    }

    fn resolve_package(
        &self,
        package: &Package,
        needs_compiler: bool,
        root: &Path,
        offline: bool,
        fetch: impl Fn(&str) -> io::Result<Box<dyn Read>>,
    ) -> io::Result<Resolved> {
        let executable = install(package, root, offline, &fetch)?;
        let compiler = if needs_compiler {
            let backend = package.compiler.ok_or_else(|| {
                invalid(
                    "the selected component has no pinned compiler; specify an explicit compiler",
                )
            })?;
            let package = self.get(backend).expect("validated compiler dependency");
            Some(install(package, root, offline, fetch)?)
        } else {
            None
        };
        return Ok(Resolved {
            executable,
            compiler,
        });
    }
}

/// Assemble the release catalog from a local publisher inventory. The input
/// archives must already have passed the publisher's provenance and Zed checks.
pub fn assemble_catalog(inventory: &Path) -> io::Result<Vec<u8>> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Candidate {
        component: Component,
        version: String,
        archive: PathBuf,
        #[serde(default)]
        urls: Vec<String>,
        #[serde(default)]
        zed: bool,
        compiler: Option<Component>,
    }

    let input: Vec<Candidate> =
        serde_json::from_reader(File::open(inventory)?).map_err(io::Error::other)?;
    let relative_to = inventory.parent().unwrap_or_else(|| Path::new("."));
    let mut packages = Vec::new();
    for candidate in input {
        let mut archive = File::open(relative_to.join(candidate.archive))?;
        let fingerprint = Fingerprint::read(&mut archive)?;
        archive.seek(SeekFrom::Start(0))?;
        let mut zip = zip::ZipArchive::new(archive).map_err(io::Error::other)?;
        let executable = Fingerprint::read(entrypoint(&mut zip, candidate.component)?)?;
        let package_name = verify_descriptor(
            &mut zip,
            candidate.component,
            &candidate.version,
            &executable,
        )?;
        packages.push(Package {
            component: candidate.component,
            version: candidate.version,
            archive: fingerprint,
            executable,
            zed_package: candidate.zed.then_some(package_name),
            urls: candidate.urls,
            compiler: candidate.compiler,
        });
    }
    let catalog = Catalog {
        schema: SCHEMA.into(),
        launcher_version: env!("CARGO_PKG_VERSION").into(),
        target: TARGET.into(),
        components: packages,
    };
    let bytes = serde_json::to_vec_pretty(&catalog).map_err(io::Error::other)?;
    Catalog::parse(&bytes)?;
    return Ok(bytes);
}

fn verify_descriptor<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    component: Component,
    version: &str,
    executable: &Fingerprint,
) -> io::Result<String> {
    #[derive(Deserialize)]
    struct Descriptor {
        schema: String,
        package: Identity,
        platform: Platform,
        entrypoints: BTreeMap<String, String>,
        files: Vec<Payload>,
    }

    #[derive(Deserialize)]
    struct Identity {
        org: String,
        name: String,
        version: String,
    }

    #[derive(Deserialize)]
    struct Platform {
        target: String,
    }

    #[derive(Deserialize)]
    struct Payload {
        path: String,
        executable: bool,
        size: u64,
        sha256: String,
    }

    let descriptor = zip
        .by_name("pkg/.zpkg-binary.json")
        .map_err(io::Error::other)?;
    if !descriptor.is_file() || descriptor.is_symlink() || descriptor.size() > MAX_DESCRIPTOR_BYTES
    {
        return Err(invalid("invalid Zed binary descriptor"));
    }
    let descriptor: Descriptor = serde_json::from_reader(descriptor.take(MAX_DESCRIPTOR_BYTES + 1))
        .map_err(io::Error::other)?;
    let path = format!("bin/{}", component.binary());
    if descriptor.schema != "zpkg.binary-artifact/v1"
        || descriptor.package.org != "atto-lang"
        || (!component.is_backend() && descriptor.package.name != component.executable_name())
        || descriptor.package.version != version
        || descriptor.platform.target != TARGET
        || descriptor.entrypoints.len() != 1
        || descriptor.entrypoints.get(&component.executable_name()) != Some(&path)
    {
        return Err(invalid(
            "Zed binary metadata does not match the component, version and target",
        ));
    }
    let bin = descriptor
        .files
        .iter()
        .find(|file| file.path == path)
        .ok_or_else(|| invalid("Zed binary descriptor omits the component executable"))?;
    if !bin.executable || bin.size != executable.size || bin.sha256 != executable.sha256 {
        return Err(invalid(
            "Zed binary descriptor does not match the component executable",
        ));
    }
    if descriptor.files.iter().any(|file| {
        file.path != path
            && (file.executable || file.path.starts_with("bin/") || file.path.starts_with("lib/"))
    }) {
        return Err(invalid(
            "component entrypoint must be a standalone executable",
        ));
    }
    return Ok(descriptor.package.name);
}

pub struct Resolved {
    pub executable: PathBuf,
    pub compiler: Option<PathBuf>,
}

fn approved_url(url: &str, sha256: &str) -> bool {
    if let Some(digest) = url.strip_prefix(ZED_ARTIFACTS) {
        return digest == sha256;
    }
    let Some(path) = url.strip_prefix("https://github.com/atto-lang/") else {
        return false;
    };
    let parts: Vec<_> = path.split('/').collect();
    let [repo, "releases", "download", tag, asset] = parts.as_slice() else {
        return false;
    };
    return [repo, tag, asset].iter().all(|part| {
        !part.is_empty()
            && *part != &"."
            && *part != &".."
            && part
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"._+-".contains(&byte))
    });
}

fn is_package_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    return bytes
        .next()
        .is_some_and(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
}

fn cache_root() -> io::Result<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
    };
    let base = base.filter(|path| path.is_absolute()).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "no absolute per-user Atto cache directory",
        )
    })?;
    return Ok(base.join("atto").join("components-v1").join(TARGET));
}

fn download(url: &str) -> io::Result<Box<dyn Read>> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(5)
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    let response = agent.get(url).call().map_err(io::Error::other)?;
    if response.status() != 200 {
        return Err(invalid("component server did not return HTTP 200"));
    }
    return Ok(Box::new(response.into_body().into_reader()));
}

fn open_archive(
    package: &Package,
    fetch: impl Fn(&str) -> io::Result<Box<dyn Read>>,
) -> io::Result<Box<dyn Read>> {
    let mut last_error = None;
    if let Some(name) = &package.zed_package {
        let route = format!(
            "{ZED_API}/v1/packages/atto-lang/{name}/versions/{}/artifacts/{TARGET}/zip",
            package.version,
        );
        if let Ok(metadata) = fetch(&route) {
            verify_zed_metadata(metadata, name, package)?;
        }
        // Older registry deployments can serve the pinned blob without the
        // qualified metadata route. The embedded catalog still binds its bytes.
        match fetch(&format!("{ZED_ARTIFACTS}{}", package.archive.sha256)) {
            Ok(artifact) => return Ok(artifact),
            Err(error) => last_error = Some(error),
        }
    }
    for url in &package.urls {
        match fetch(url) {
            Ok(artifact) => return Ok(artifact),
            Err(error) => last_error = Some(error),
        }
    }
    return Err(last_error.unwrap_or_else(|| invalid("component has no download source")));
}

fn verify_zed_metadata(metadata: impl Read, name: &str, package: &Package) -> io::Result<()> {
    #[derive(Deserialize)]
    struct Metadata {
        schema: String,
        org: String,
        name: String,
        version: String,
        platform: Platform,
        format: String,
        sha256: String,
        size: u64,
    }

    #[derive(Deserialize)]
    struct Platform {
        target: String,
    }

    let mut bytes = Vec::new();
    metadata
        .take(MAX_DESCRIPTOR_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_DESCRIPTOR_BYTES {
        return Err(invalid("Zed artifact metadata exceeds its size limit"));
    }
    let metadata: Metadata = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    if metadata.schema != "zpkg.binary-artifact-metadata/v1"
        || metadata.org != "atto-lang"
        || metadata.name != name
        || metadata.version != package.version
        || metadata.platform.target != TARGET
        || metadata.format != "zip"
        || metadata.sha256 != package.archive.sha256
        || metadata.size != package.archive.size
    {
        return Err(invalid(
            "Zed artifact metadata differs from the pinned component",
        ));
    }
    return Ok(());
}

fn verify_installed(package: &Package, root: &Path) -> io::Result<()> {
    let executable = root
        .join(package.component.name())
        .join(&package.executable.sha256)
        .join(package.component.binary());
    if !verify_cached(&executable, &package.executable)? {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{} {} is missing from the offline cache",
                package.component.binary(),
                package.version
            ),
        ));
    }
    return Ok(());
}

fn install(
    package: &Package,
    root: &Path,
    offline: bool,
    fetch: impl Fn(&str) -> io::Result<Box<dyn Read>>,
) -> io::Result<PathBuf> {
    return install_from(package, root, offline, || open_archive(package, fetch));
}

fn install_from(
    package: &Package,
    root: &Path,
    offline: bool,
    open: impl FnOnce() -> io::Result<Box<dyn Read>>,
) -> io::Result<PathBuf> {
    let component_dir = root
        .join(package.component.name())
        .join(&package.executable.sha256);
    let executable = component_dir.join(package.component.binary());
    if verify_cached(&executable, &package.executable)? {
        return Ok(executable);
    }
    if offline {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "{} {} is missing from the offline cache",
                package.component.binary(),
                package.version
            ),
        ));
    }

    let mut directories = fs::DirBuilder::new();
    directories.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        directories.mode(0o700);
    }
    directories.create(&component_dir)?;
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(component_dir.join("install.lock"))?;
    FileExt::lock_exclusive(&lock)?;
    if verify_cached(&executable, &package.executable)? {
        return Ok(executable);
    }

    eprintln!(
        "atto: installing {} {}",
        package.component.binary(),
        package.version
    );
    let mut archive = NamedTempFile::new_in(&component_dir)?;
    package.archive.copy_verified(open()?, &mut archive)?;

    archive.seek(SeekFrom::Start(0))?;
    let mut zip = zip::ZipArchive::new(archive.as_file_mut()).map_err(io::Error::other)?;
    let file = entrypoint(&mut zip, package.component)?;

    let mut staging = NamedTempFile::new_in(&component_dir)?;
    package.executable.copy_verified(file, &mut staging)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        staging
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o700))?;
    }
    staging.as_file().sync_all()?;
    staging
        .persist_noclobber(&executable)
        .map_err(|error| error.error)?;
    return Ok(executable);
}

fn entrypoint<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    component: Component,
) -> io::Result<zip::read::ZipFile<'_>> {
    let member = format!("pkg/bin/{}", component.binary());
    let file = zip.by_name(&member).map_err(io::Error::other)?;
    if !file.is_file() || file.is_symlink() {
        return Err(invalid("invalid entrypoint in component archive"));
    }
    return Ok(file);
}

fn verify_cached(path: &Path, fingerprint: &Fingerprint) -> io::Result<bool> {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error),
    };
    if !metadata.is_file() || metadata.len() != fingerprint.size {
        return Err(invalid(
            "invalid cached component; remove the cache entry before retrying",
        ));
    }
    fingerprint.copy_verified(File::open(path)?, io::sink())?;
    return Ok(true);
}

#[cfg(test)]
mod tests;
