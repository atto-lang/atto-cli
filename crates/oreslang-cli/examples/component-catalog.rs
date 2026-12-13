use std::{ffi::OsString, io::Write, path::PathBuf, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let [inventory] = args.as_slice() else {
        eprintln!("usage: component-catalog INVENTORY.json");
        return ExitCode::from(2);
    };
    let result =
        oreslang_cli::components::assemble_catalog(&PathBuf::from(inventory)).and_then(|catalog| {
            let mut stdout = std::io::stdout().lock();
            stdout.write_all(&catalog)?;
            return stdout.write_all(b"\n");
        });
    if let Err(error) = result {
        eprintln!("component-catalog: {error}");
        return ExitCode::from(2);
    }
    return ExitCode::SUCCESS;
}
