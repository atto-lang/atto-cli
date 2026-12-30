//! Preview adapter for the provisional Theater workspace graph, not a TOML parser,
//! Git resolver, compiler, release authorizer, or deployment command.
mod planner;
use clap::Args;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const MAX_BYTES: u64 = 1_048_576;
const MAX_MEMBERS: usize = 256;
const MAX_CHANGED: usize = 4096;
#[derive(Debug, Args)]
pub struct PlanArgs {
    #[arg(long)]
    base_graph: PathBuf,
    #[arg(long)]
    head_graph: PathBuf,
    #[arg(long)]
    changed_paths: PathBuf,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Graph {
    version: u32,
    members: Vec<MemberInput>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MemberInput {
    id: String,
    root: String,
    deps: Vec<String>,
    deployable: bool,
}
#[derive(Serialize)]
struct Preview {
    version: u32,
    status: &'static str,
    rebuild: Vec<String>,
    retirement_candidates: Vec<String>,
    release_authorized: bool,
}
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    // Explicit local inputs only. This is not a hostile-filesystem sandbox:
    // the caller must keep these paths stable during the preview.
    if !std::fs::symlink_metadata(path)
        .map_err(|e| e.to_string())?
        .is_file()
    {
        return Err("input must be a regular non-symlink file".into());
    }
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("input must be a regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("input exceeds size limit".into());
    }
    serde_json::from_slice(&bytes).map_err(|e| e.to_string())
}
fn normalize(g: Graph) -> Result<Vec<planner::Member>, String> {
    if g.version != 1 || g.members.len() > MAX_MEMBERS {
        return Err("unsupported graph version or member limit".into());
    }
    g.members
        .into_iter()
        .map(|m| {
            if m.id.len() > 128
                || m.root.len() > 1024
                || m.deps.len() > MAX_MEMBERS
                || m.deps.iter().any(|d| d.len() > 128)
            {
                return Err("member limit exceeded".into());
            }
            Ok(planner::Member {
                id: m.id,
                root: m.root,
                deps: m.deps,
                deployable: m.deployable,
            })
        })
        .collect()
}
fn preview(base: Graph, head: Graph, changes: Vec<String>) -> Result<Preview, String> {
    if changes.len() > MAX_CHANGED || changes.iter().any(|p| p.len() > 1024) {
        return Err("changed path limit exceeded".into());
    }
    let p = planner::plan_between(&normalize(base)?, &normalize(head)?, &changes)
        .map_err(str::to_owned)?;
    Ok(Preview {
        version: 1,
        status: "UNVERIFIED_INPUT_PREVIEW",
        rebuild: p.rebuild,
        retirement_candidates: p.retirement_candidates,
        release_authorized: false,
    })
}
pub fn run(args: PlanArgs) -> ExitCode {
    let result: Result<String, String> = (|| {
        let plan = preview(
            read_json(&args.base_graph)?,
            read_json(&args.head_graph)?,
            read_json(&args.changed_paths)?,
        )?;
        serde_json::to_string_pretty(&plan).map_err(|e| e.to_string())
    })();
    match result {
        Ok(json) => {
            println!("{json}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("atto workspace-plan: {e}");
            ExitCode::from(2)
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn graph(s: &str) -> Graph {
        serde_json::from_str(s).unwrap()
    }
    const ONE: &str = r#"{"version":1,"members":[{"id":"orders","root":"apps/orders","deps":[],"deployable":true}]}"#;
    const EMPTY: &str = r#"{"version":1,"members":[]}"#;
    #[test]
    fn leaf_preview() {
        let p = preview(graph(ONE), graph(ONE), vec!["apps/orders/main.atto".into()]).unwrap();
        assert_eq!(p.rebuild, vec!["orders"]);
        assert!(!p.release_authorized);
        assert_eq!(p.status, "UNVERIFIED_INPUT_PREVIEW");
    }
    #[test]
    fn retirement_not_authorized() {
        let p = preview(graph(ONE), graph(EMPTY), vec![]).unwrap();
        assert_eq!(p.retirement_candidates, vec!["orders"]);
        assert!(!p.release_authorized);
    }
    #[test]
    fn reject_unknown_and_duplicate_fields() {
        assert!(
            serde_json::from_str::<Graph>(r#"{"version":1,"version":2,"members":[]}"#).is_err()
        );
        assert!(
            serde_json::from_str::<Graph>(r#"{"version":1,"members":[],"deploy":true}"#).is_err()
        );
    }
    #[test]
    fn reject_invalid_paths_and_version() {
        assert!(preview(graph(ONE), graph(ONE), vec!["../x".into()]).is_err());
        assert!(preview(graph(ONE), graph(r#"{"version":2,"members":[]}"#), vec![]).is_err());
    }
    #[test]
    fn reject_oversized_change_list() {
        assert!(preview(graph(ONE), graph(ONE), vec!["x".into(); MAX_CHANGED + 1]).is_err());
    }
}
