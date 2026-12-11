use clap::Parser;
use oreslang_cli::{components::COMPILER_ENV, coverage_build};
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about = "Compile the function-coverage Wasm profile")]
struct Cli {
    #[command(flatten)]
    args: coverage_build::BuildArgs,
}

fn main() -> ExitCode {
    return coverage_build::run(Cli::parse().args, std::env::var_os(COMPILER_ENV));
}
