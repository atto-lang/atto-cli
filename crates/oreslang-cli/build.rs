use std::{env, fs, path::PathBuf};

const CATALOG: &str = "ATTO_COMPONENT_CATALOG";
const MAX_CATALOG_BYTES: u64 = 64 * 1024;

fn main() {
    println!("cargo:rerun-if-env-changed={CATALOG}");
    println!(
        "cargo:rustc-env=ATTO_COMPONENT_TARGET={}",
        env::var("TARGET").unwrap()
    );

    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("component-catalog.json");
    let Some(input) = env::var_os(CATALOG) else {
        fs::write(output, []).expect("write empty component catalog");
        return;
    };

    let input = PathBuf::from(input);
    println!("cargo:rerun-if-changed={}", input.display());
    let metadata = fs::metadata(&input).expect("read component catalog metadata");
    assert!(
        metadata.is_file() && (1..=MAX_CATALOG_BYTES).contains(&metadata.len()),
        "component catalog must be a nonempty file of at most 64 KiB"
    );
    fs::copy(input, output).expect("embed release component catalog");
}
