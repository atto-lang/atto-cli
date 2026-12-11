use clap::Parser;
use oreslang_cli::{backend, components::COMPILER_ENV};
use std::process::ExitCode;

#[derive(Parser)]
#[command(version, about = "Execute AttoLang with explicit host-I/O permissions")]
struct Cli {
    #[command(flatten)]
    args: backend::RunArgs,
}

fn main() -> ExitCode {
    return backend::run(Cli::parse().args, std::env::var_os(COMPILER_ENV));
}
