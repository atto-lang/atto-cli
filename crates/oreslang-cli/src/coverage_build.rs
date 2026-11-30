//! Restricted, compile-only bridge to the Rust/Wasm function coverage pilot.
//! The installed backend is trusted; this is structural admission, not proof.
use clap::{Args, ValueEnum};
use oreslang_compiler_client::CompilerCommand;
use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

const MAX_ARTIFACT: u64 = 128 * 1024 * 1024;
const MAX_FUNCTIONS: usize = 4096;
const SECTION: &str = "atto.coverage.functions.v1";

#[derive(Clone, Copy, Debug, ValueEnum)]
enum CoverageMode {
    Functions,
}

#[derive(Debug, Args)]
pub struct BuildArgs {
    /// Source file (single checked synchronous Wasm module).
    file: PathBuf,
    /// New artifact path; existing files are never replaced.
    #[arg(short, long)]
    output: PathBuf,
    /// Only the function-entry pilot is supported; full coverage fails closed.
    #[arg(long, value_enum)]
    coverage: CoverageMode,
    /// Explicit trusted compiler executable, e.g. attoc.
    #[arg(long)]
    compiler: Option<OsString>,
}

fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
    if n > bytes.len() {
        return Err("truncated Wasm".into());
    }
    let (head, tail) = bytes.split_at(n);
    *bytes = tail;
    Ok(head)
}

fn leb(bytes: &mut &[u8], canonical: bool) -> Result<usize, String> {
    let mut n = 0u32;
    for i in 0..5 {
        let b = take(bytes, 1)?[0];
        if i == 4 && b > 15 {
            return Err("Wasm length overflow".into());
        }
        n |= u32::from(b & 127) << (7 * i);
        if b & 128 == 0 {
            if canonical && i > 0 && b == 0 {
                return Err("noncanonical inventory length".into());
            }
            return Ok(n as usize);
        }
    }
    Err("Wasm length overflow".into())
}

fn name<'a>(bytes: &mut &'a [u8], canonical: bool) -> Result<&'a str, String> {
    let n = leb(bytes, canonical)?;
    std::str::from_utf8(take(bytes, n)?).map_err(|_| "invalid UTF-8".into())
}

fn validate(mut bytes: &[u8]) -> Result<(), String> {
    if take(&mut bytes, 8)? != b"\0asm\x01\0\0\0" {
        return Err("compiler did not emit Wasm v1".into());
    }
    let mut count = None;
    let mut getters = None;
    while !bytes.is_empty() {
        let id = take(&mut bytes, 1)?[0];
        let len = leb(&mut bytes, false)?;
        let mut body = take(&mut bytes, len)?;
        if id == 0 && name(&mut body, false)? == SECTION {
            if count.is_some() {
                return Err("duplicate coverage inventory".into());
            }
            let n = leb(&mut body, true)?;
            if !(1..=MAX_FUNCTIONS).contains(&n) {
                return Err("invalid coverage inventory count".into());
            }
            for _ in 0..n {
                let symbol = name(&mut body, true)?;
                if symbol.is_empty() || symbol.len() > 512 || symbol.chars().any(char::is_control) {
                    return Err("invalid coverage symbol".into());
                }
            }
            if !body.is_empty() {
                return Err("trailing coverage inventory bytes".into());
            }
            count = Some(n);
        } else if id == 7 {
            if getters.is_some() {
                return Err("duplicate Wasm exports".into());
            }
            let n = leb(&mut body, false)?;
            if n > 65_536 {
                return Err("too many Wasm exports".into());
            }
            let mut slots = std::collections::BTreeSet::new();
            let mut indices = std::collections::BTreeSet::new();
            let mut main = None;
            let mut exports = std::collections::BTreeSet::new();
            for _ in 0..n {
                let key = name(&mut body, false)?;
                let kind = take(&mut body, 1)?[0];
                let index = leb(&mut body, false)?;
                if !exports.insert(key) {
                    return Err("duplicate Wasm export name".into());
                }
                if key == "main" && kind == 0 {
                    main = Some(index);
                }
                if key.starts_with("__atto_cov_") {
                    let ordinal = key.strip_prefix("__atto_cov_fn_").ok_or("mixed coverage ABI")?;
                    let slot: usize = ordinal.parse().map_err(|_| "invalid getter ordinal")?;
                    if kind != 0 || slot >= MAX_FUNCTIONS || slot.to_string() != ordinal
                        || !slots.insert(slot) || !indices.insert(index) {
                        return Err("invalid coverage getter export".into());
                    }
                }
            }
            if !body.is_empty() || main.is_none() || indices.contains(&main.unwrap()) {
                return Err("invalid main or export framing".into());
            }
            getters = Some(slots);
        }
    }
    let count = count.ok_or("missing function coverage inventory")?;
    let getters = getters.ok_or("missing Wasm export section")?;
    if !getters.iter().copied().eq(0..count) {
        return Err("coverage inventory and getters disagree".into());
    }
    Ok(())
}

struct Staging(PathBuf);
impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn publish(output: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let parent = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let (stage, mut file) = (0..128)
        .find_map(|i| {
            let path = parent.join(format!(".atto-build-{}-{i}.tmp", std::process::id()));
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(f) => Some(Ok((Staging(path), f))),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            }
        })
        .unwrap_or_else(|| Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "no staging path")))?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    // Atomic no-clobber publication on filesystems supporting hard links.
    fs::hard_link(&stage.0, output)
}

fn build(args: BuildArgs) -> Result<(), Box<dyn std::error::Error>> {
    let source = fs::canonicalize(&args.file)?;
    if !source.is_file() {
        return Err("source must be a regular file".into());
    }
    if fs::symlink_metadata(&args.output).is_ok() {
        return Err("output already exists; choose a new artifact path".into());
    }
    let compiler = args.compiler.map(CompilerCommand::from_program).unwrap_or_else(CompilerCommand::discover);
    let flag = match args.coverage {
        CoverageMode::Functions => "--coverage=functions",
    };
    let mut child = Command::new(&compiler.program)
        .args(&compiler.prefix_args)
        .arg(flag)
        .arg(source)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    let mut bytes = Vec::new();
    let read = child.stdout.take().ok_or("missing compiler stdout")?
        .take(MAX_ARTIFACT + 1).read_to_end(&mut bytes);
    if read.is_err() || bytes.len() as u64 > MAX_ARTIFACT {
        let _ = child.kill();
        let _ = child.wait();
        read?;
        return Err("artifact exceeds 128 MiB".into());
    }
    if !child.wait()?.success() {
        return Err("compiler failed; no artifact published".into());
    }
    validate(&bytes)?;
    publish(&args.output, &bytes)?;
    Ok(())
}

pub fn run(args: BuildArgs) -> ExitCode {
    match build(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("atto build: {error}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn section(id: u8, body: &[u8], out: &mut Vec<u8>) {
        assert!(body.len() < 128);
        out.extend([id, body.len() as u8]);
        out.extend(body);
    }
    fn put_name(s: &str, bytes: &mut Vec<u8>) {
        bytes.push(s.len() as u8);
        bytes.extend(s.as_bytes());
    }
    fn fixture(slot: &str, kind: u8, n: u8) -> Vec<u8> {
        let mut b = b"\0asm\x01\0\0\0".to_vec();
        let mut exp = vec![2];
        put_name("main", &mut exp);
        exp.extend([0, 0]);
        put_name(slot, &mut exp);
        exp.extend([kind, 1]);
        section(7, &exp, &mut b);
        let mut meta = Vec::new();
        put_name(SECTION, &mut meta);
        meta.push(n);
        for _ in 0..n {
            put_name("main", &mut meta);
        }
        section(0, &meta, &mut b);
        b
    }
    #[test]
    fn inventory_admission() {
        let good = fixture("__atto_cov_fn_0", 0, 1);
        assert!(validate(&good).is_ok());
        for b in [
            fixture("__atto_cov_fn_1", 0, 1),
            fixture("__atto_cov_fn_00", 0, 1),
            fixture("__atto_cov_0", 3, 1),
            fixture("__atto_cov_fn_0", 3, 1),
            fixture("__atto_cov_fn_0", 0, 2),
            fixture("__atto_cov_fn_0", 0, 0),
            b"\0asm\x01\0\0\0".to_vec(),
            b"text".to_vec(),
        ] {
            assert!(validate(&b).is_err());
        }
        for i in 0..good.len() {
            assert!(validate(&good[..i]).is_err(), "truncation {i}");
        }
    }
}
