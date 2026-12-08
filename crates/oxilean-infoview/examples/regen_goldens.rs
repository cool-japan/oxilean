//! Regenerates the golden files of `tests/protocol.rs`:
//!
//! ```sh
//! cargo run -p oxilean-infoview --example regen_goldens -- crates/oxilean-infoview/tests/golden
//! ```
//!
//! Writes `messages.jsonl`, `snapshots.jsonl` and `flow.jsonl` into the directory given (nothing without an
//! argument: the lines go to standard output). Review the diff before keeping it.

#[path = "../tests/common/mod.rs"]
mod common;
#[path = "../tests/support/golden_build.rs"]
mod golden_build;

use std::io::Write;
use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let messages: Vec<String> = golden_build::example_messages()
        .iter()
        .map(|(_, f)| f())
        .collect();
    let snapshots: Vec<String> = golden_build::snapshot_lines()
        .into_iter()
        .map(|(_, l)| l)
        .collect();
    let flow = golden_build::flow_lines();
    match std::env::args_os().nth(1).map(PathBuf::from) {
        Some(dir) => {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join("messages.jsonl"), messages.join("\n") + "\n")?;
            std::fs::write(dir.join("snapshots.jsonl"), snapshots.join("\n") + "\n")?;
            std::fs::write(dir.join("flow.jsonl"), flow.join("\n") + "\n")?;
            println!(
                "wrote {}, {} and {}",
                dir.join("messages.jsonl").display(),
                dir.join("snapshots.jsonl").display(),
                dir.join("flow.jsonl").display()
            );
        }
        None => {
            let mut out = std::io::stdout().lock();
            for l in messages.iter().chain(&snapshots).chain(&flow) {
                writeln!(out, "{l}")?;
            }
        }
    }
    Ok(())
}
