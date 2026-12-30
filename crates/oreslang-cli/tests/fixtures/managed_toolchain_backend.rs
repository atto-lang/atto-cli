// Native fixture shared by the provider ZIPs.
use std::io::{self, Write};
use std::{env, fs, path::Path, process};

fn main() {
    let executable = env::current_exe().unwrap();
    let name = executable.file_stem().unwrap().to_str().unwrap();
    let args: Vec<_> = env::args_os().skip(1).collect();

    match name {
        "atto-env" | "ores-analyze" | "atto-profiler" => {
            println!(
                "{}",
                args.iter()
                    .map(|arg| arg.to_str().unwrap())
                    .collect::<Vec<_>>()
                    .join("|")
            );
        }
        "atto-index" => {
            assert_eq!(args, ["serve", "--mcp", "--repo", "proof project"]);
            let mut request = String::new();
            io::stdin().read_line(&mut request).unwrap();
            assert_eq!(
                request.trim_end(),
                r#"{"jsonrpc":"2.0","id":41,"method":"tools/list"}"#
            );
            println!(r#"{{"jsonrpc":"2.0","id":41,"result":{{"tools":[]}}}}"#);
            eprintln!("index fixture handled request 41");
        }
        "attoc" => {
            assert_eq!(args.len(), 2);
            assert_eq!(args[0], "--coverage=functions");
            let source = Path::new(&args[1]);
            assert_eq!(source.file_name().unwrap(), "program with spaces.atto");
            assert!(fs::read_to_string(source).unwrap().contains("return 42"));
            let module = fs::read(source.with_extension("wasm")).unwrap();
            io::stdout().write_all(&module).unwrap();
        }
        "oreslang-compiler" => {
            assert_eq!(args.len(), 3);
            assert_eq!(args[0], "--permission-check=runtime");
            assert_eq!(args[1], "--allow-read=./data");
            assert_eq!(
                Path::new(&args[2]).file_name().unwrap(),
                "program with spaces.atto"
            );
            assert!(fs::read_to_string(&args[2]).unwrap().contains("return 42"));
            println!("runtime fixture received the pinned run");
            eprintln!("runtime fixture kept stderr separate");
            process::exit(17);
        }
        _ => panic!("unexpected fixture entry point: {name}"),
    }
}
