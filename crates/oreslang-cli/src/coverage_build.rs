//! Experimental single-file function-coverage build. The compiler is trusted;
//! inventory validation is not a full Wasm verifier or compiler attestation.
use clap::{Args, ValueEnum};
use std::{
    ffi::OsString,
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode, Stdio},
};

const MAX_ARTIFACT: usize = 128 * 1024 * 1024;
const INVENTORY: &str = "atto.coverage.functions.v1";

#[derive(Clone, Debug, ValueEnum)]
enum Mode {
    Functions,
}

#[derive(Debug, Args)]
pub struct BuildArgs {
    #[command(flatten)]
    pub lints: crate::cycles::Options,
    #[arg(value_name = "FILE")]
    file: PathBuf,
    /// Only the verified synchronous scalar function profile is admitted.
    #[arg(long, value_enum)]
    coverage: Mode,
    /// New output file. Existing files are never overwritten.
    #[arg(short, long, value_name = "WASM")]
    output: PathBuf,
    /// Compiler executable implementing --coverage=functions (uses the pinned compiler when available).
    #[arg(long, value_name = "PROGRAM")]
    compiler: Option<OsString>,
}

impl BuildArgs {
    /// Construct the verified scalar coverage profile from parsed component arguments.
    pub fn function_coverage(file: PathBuf, output: PathBuf, compiler: Option<OsString>) -> Self {
        Self {
            lints: Default::default(),
            file,
            coverage: Mode::Functions,
            output,
            compiler,
        }
    }

    pub fn needs_compiler(&self) -> bool {
        return self.compiler.is_none();
    }
}

fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn take<'a>(data: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    if n > data.len() {
        return Err(invalid("truncated Wasm section"));
    }
    let (head, tail) = data.split_at(n);
    *data = tail;
    Ok(head)
}
fn leb(data: &mut &[u8], canonical: bool) -> io::Result<usize> {
    let mut v = 0u32;
    for i in 0..5 {
        let b = take(data, 1)?[0];
        if i == 4 && b > 15 {
            return Err(invalid("u32 LEB overflow"));
        }
        v |= ((b & 127) as u32) << (7 * i);
        if b & 128 == 0 {
            if canonical && i > 0 && b == 0 {
                return Err(invalid("noncanonical inventory LEB"));
            }
            return Ok(v as usize);
        }
    }
    Err(invalid("u32 LEB overflow"))
}
fn name<'a>(data: &mut &'a [u8], canonical: bool) -> io::Result<&'a str> {
    let n = leb(data, canonical)?;
    std::str::from_utf8(take(data, n)?).map_err(|_| invalid("invalid UTF-8"))
}
fn inventory(mut bytes: &[u8]) -> io::Result<()> {
    if take(&mut bytes, 8)? != b"\0asm\x01\0\0\0" {
        return Err(invalid("not a Wasm artifact"));
    }
    let mut count = None;
    let mut exports = None;
    while !bytes.is_empty() {
        let id = take(&mut bytes, 1)?[0];
        let n = leb(&mut bytes, false)?;
        let mut payload = take(&mut bytes, n)?;
        if id == 0 && name(&mut payload, false)? == INVENTORY {
            if count.is_some() {
                return Err(invalid("duplicate function inventory"));
            }
            let n = leb(&mut payload, true)?;
            if !(1..=4096).contains(&n) {
                return Err(invalid("invalid inventory count"));
            }
            for _ in 0..n {
                let s = name(&mut payload, true)?;
                if s.is_empty() || s.len() > 512 || s.chars().any(char::is_control) {
                    return Err(invalid("invalid inventory symbol"));
                }
            }
            if !payload.is_empty() {
                return Err(invalid("trailing inventory bytes"));
            }
            count = Some(n);
        } else if id == 7 {
            if exports.is_some() {
                return Err(invalid("duplicate export section"));
            }
            let n = leb(&mut payload, false)?;
            if n > 8192 {
                return Err(invalid("export budget exceeded"));
            }
            let mut slots = std::collections::BTreeSet::new();
            let mut main = None;
            let mut names = std::collections::BTreeSet::new();
            let mut getter_indices = std::collections::BTreeSet::new();
            for _ in 0..n {
                let s = name(&mut payload, false)?;
                let kind = take(&mut payload, 1)?[0];
                let index = leb(&mut payload, false)?;
                if !names.insert(s) {
                    return Err(invalid("duplicate export name"));
                }
                if s == "main" {
                    if kind != 0 || main.is_some() {
                        return Err(invalid("invalid main export"));
                    }
                    main = Some(index);
                }
                if s.starts_with("__atto_cov_") {
                    let suffix = s
                        .strip_prefix("__atto_cov_fn_")
                        .ok_or_else(|| invalid("mixed counter ABI"))?;
                    let ordinal = suffix
                        .parse::<usize>()
                        .map_err(|_| invalid("invalid counter ordinal"))?;
                    if kind != 0
                        || ordinal >= 4096
                        || suffix != ordinal.to_string()
                        || !slots.insert(ordinal)
                        || !getter_indices.insert(index)
                    {
                        return Err(invalid("invalid function counter export"));
                    }
                }
            }
            if main.is_none()
                || main.is_some_and(|i| getter_indices.contains(&i))
                || !payload.is_empty()
            {
                return Err(invalid("invalid export inventory"));
            }
            exports = Some(slots);
        }
    }
    let count = count.ok_or_else(|| invalid("missing function inventory"))?;
    let slots = exports.ok_or_else(|| invalid("missing export section"))?;
    if !slots.iter().copied().eq(0..count) {
        return Err(invalid("sparse or mismatched counter inventory"));
    }
    Ok(())
}
fn publish(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Stage in the output directory, then atomically create a new name.
    // hard_link fails if the target already exists; never replace it.
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    for i in 0..128 {
        let stage = dir.join(format!(".atto-build-{}-{i}.tmp", std::process::id()));
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&stage) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        };
        let result = (|| {
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::hard_link(&stage, path)
        })();
        let cleanup = fs::remove_file(&stage);
        // The publication succeeded even if removal of the staging name fails.
        if result.is_ok() && cleanup.is_err() {
            eprintln!(
                "atto build: could not remove staging file {}",
                stage.display()
            );
        }
        return result;
    }
    Err(invalid("unable to allocate staging file"))
}
fn compile(args: BuildArgs, pinned_compiler: Option<OsString>) -> io::Result<()> {
    let compiler = args
        .compiler
        .or(pinned_compiler)
        .ok_or_else(|| invalid("specify --compiler or use a pinned toolchain"))?;
    if compiler.is_empty() {
        return Err(invalid("compiler path is empty"));
    }
    let source = fs::canonicalize(&args.file)?;
    if !source.is_file() {
        return Err(invalid("source must be a regular file"));
    }
    if fs::symlink_metadata(&args.output).is_ok() {
        return Err(invalid("output already exists"));
    }
    let mode = match args.coverage {
        Mode::Functions => "--coverage=functions",
    };
    let mut child = Command::new(compiler)
        .arg(mode)
        .arg(&source)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut bytes = Vec::new();
    let read = child
        .stdout
        .take()
        .expect("piped stdout")
        .take((MAX_ARTIFACT + 1) as u64)
        .read_to_end(&mut bytes);
    if read.is_err() || bytes.len() > MAX_ARTIFACT {
        let _ = child.kill();
        let _ = child.wait();
        read?;
        return Err(invalid("artifact exceeds 128 MiB"));
    }
    if !child.wait()?.success() {
        return Err(invalid("compiler did not successfully complete"));
    }
    inventory(&bytes)?;
    publish(&args.output, &bytes)
}
pub fn run(args: BuildArgs, pinned_compiler: Option<OsString>) -> ExitCode {
    if !crate::cycles::preflight(std::slice::from_ref(&args.file), &args.lints, false) {
        return ExitCode::from(1);
    }
    match compile(args, pinned_compiler) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("atto build: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
        assert!(payload.len() < 128);
        out.extend([id, payload.len() as u8]);
        out.extend(payload);
    }
    fn fixture(slot: &str, count: u8) -> Vec<u8> {
        let mut b = b"\0asm\x01\0\0\0".to_vec();
        let mut exp = vec![2, 4];
        exp.extend(b"main");
        exp.extend([0, 0, slot.len() as u8]);
        exp.extend(slot.as_bytes());
        exp.extend([0, 1]);
        section(7, &exp, &mut b);
        let mut meta = vec![INVENTORY.len() as u8];
        meta.extend(INVENTORY.as_bytes());
        meta.push(count);
        for _ in 0..count {
            meta.extend([1, b'f']);
        }
        section(0, &meta, &mut b);
        b
    }
    #[test]
    fn publication_is_atomic_no_clobber() {
        let root =
            std::env::temp_dir().join(format!("atto-build-publication-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let output = root.join("out.wasm");
        let a = vec![1u8; 4096];
        let b = vec![2u8; 8192];
        let (x, y) = std::thread::scope(|scope| {
            let x = scope.spawn(|| publish(&output, &a));
            let y = scope.spawn(|| publish(&output, &b));
            (x.join().unwrap(), y.join().unwrap())
        });
        assert_ne!(x.is_ok(), y.is_ok());
        assert_eq!(fs::read(&output).unwrap(), if x.is_ok() { a } else { b });
        let before = fs::read(&output).unwrap();
        assert!(publish(&output, b"other").is_err());
        assert_eq!(fs::read(&output).unwrap(), before);
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn inventory_fails_closed() {
        assert!(inventory(&fixture("__atto_cov_fn_0", 1)).is_ok());
        for (slot, count) in [
            ("__atto_cov_fn_1", 1),
            ("__atto_cov_fn_00", 1),
            ("__atto_cov_0", 1),
            ("__atto_cov_fn_0", 2),
            ("__atto_cov_fn_0", 0),
        ] {
            assert!(inventory(&fixture(slot, count)).is_err());
        }
        assert!(inventory(b"\0asm\x01\0\0\0").is_err());
        let good = fixture("__atto_cov_fn_0", 1);
        for n in 0..good.len() {
            assert!(inventory(&good[..n]).is_err(), "truncated at {n}");
        }
        let mut alias = good.clone();
        let offset = alias
            .windows(b"__atto_cov_fn_0".len())
            .position(|w| w == b"__atto_cov_fn_0")
            .unwrap();
        alias[offset + b"__atto_cov_fn_0".len() + 1] = 0;
        assert!(inventory(&alias).is_err(), "getter aliases main");
        let mut wrong_kind = good;
        wrong_kind[offset + b"__atto_cov_fn_0".len()] = 3;
        assert!(inventory(&wrong_kind).is_err(), "getter is a global");
    }
}
