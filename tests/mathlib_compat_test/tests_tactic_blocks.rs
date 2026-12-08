//! The tactic-block measurement over the whole Mathlib corpus (see [`super::tactic_blocks`]).

use std::path::Path;

use super::tactic_blocks::{measure_files, BlockStats};
use super::test_infra::mathlib4_root;
use super::tests_summary::corpus_groups;
use super::tests_tools::env_path;

/// The number of `by` blocks with no tactic in the corpus declarations the parser accepts.
///
/// Every such block is a defect (see [`super::tactic_blocks`]): the pin may only go down.
/// Measured on the local checkout (`mathlib4-head`, 272,981 declaration commands):
///
/// - 988 before the saved position of a command was ported (872 behind an attribute on the
///   keyword's line, 107 behind a doc comment and such an attribute, the rest behind a prefix
///   command, inside a `suffices` body or after a `fun` body that a `,` ends);
/// - 4 after it; 5 in round 3, where 114,045 commands are accepted (109,541 before): the fifth,
///   `Mathlib/RingTheory/Smooth/NoetherianDescent.lean:101` (a field of `instance hasCoeffs`),
///   was not among the 4. All of one class: Mathlib's tactic `#adaptation_note /-- … -/`
///   (`Mathlib/Tactic/AdaptationNote.lean`) as the first tactic of the block. It is syntax of
///   Mathlib, not of core Lean, and the present parser reads no tactic syntax that Mathlib adds
///   (the engine port reads Mathlib's grammar); e.g.
///   `Mathlib/Combinatorics/SimpleGraph/Matching.lean:309`.
const MAX_EMPTY_BLOCKS: usize = 5;

/// Print the measurement.
fn print_stats(stats: &BlockStats) {
    println!("\n========================================");
    println!("TACTIC BLOCKS OF THE MATHLIB4 CORPUS");
    println!("========================================");
    println!("Files read:                        {}", stats.files);
    println!("Declaration commands cut:          {}", stats.commands);
    println!("Accepted by the parser:            {}", stats.accepted);
    println!("  of them with leftover tokens:    {}", stats.leftover);
    println!("`by` blocks in accepted commands:  {}", stats.blocks);
    println!("`by` blocks with zero tactics:     {}", stats.empty);
    let mut classes: Vec<_> = stats.classes.iter().collect();
    classes.sort_by(|a, b| b.1 .0.cmp(&a.1 .0).then(a.0.cmp(b.0)));
    for (class, (count, examples)) in classes {
        println!("\n{count:>7}  {class}");
        for example in examples {
            println!("           {example}");
        }
    }
    println!("========================================");
}

/// Count the `by` blocks that come out with zero tactics, over the declarations of the Mathlib
/// checkout that the parser accepts, and hold the count at [`MAX_EMPTY_BLOCKS`].
///
/// Run like the summary: `MATHLIB4_ROOT` (or `.env.mathlib`) names the `Mathlib/` directory;
/// `cargo test --test mathlib_compat_test -- --ignored --nocapture
/// tests_tactic_blocks::test_zero_tactic_blocks`. `MATHLIB_ZERO_TACTIC_REPORT=<file>` also
/// writes the printed report to `<file>`; `MATHLIB_ZERO_TACTIC_LEFTOVER=<file>` writes where
/// the leftover tokens of each accepted command begin.
#[test]
#[ignore]
fn test_zero_tactic_blocks() {
    let Some(mathlib4_root) = mathlib4_root() else {
        println!("[SKIP] MATHLIB4_ROOT is not set and .env.mathlib does not name a checkout");
        return;
    };
    let root = Path::new(&mathlib4_root);
    if !root.is_dir() {
        println!("[SKIP] Mathlib4 not found at {mathlib4_root}");
        return;
    }
    let checkout = root.parent().unwrap_or(root);
    let mut total = BlockStats::default();
    for group in corpus_groups(root, checkout) {
        let stats = measure_files(checkout, &group.files);
        println!(
            "{:<34} files {:>5} commands {:>7} accepted {:>7} blocks {:>7} empty {:>5}",
            group.name, stats.files, stats.commands, stats.accepted, stats.blocks, stats.empty
        );
        total.add(stats);
    }
    print_stats(&total);
    if let Some(path) = env_path("MATHLIB_ZERO_TACTIC_REPORT") {
        let mut text = format!(
            "files {}\ncommands {}\naccepted {}\nleftover {}\nblocks {}\nempty {}\n",
            total.files, total.commands, total.accepted, total.leftover, total.blocks, total.empty
        );
        for (class, (count, examples)) in &total.classes {
            text.push_str(&format!("{count}\t{class}\n"));
            for example in examples {
                text.push_str(&format!("\t{example}\n"));
            }
        }
        if let Err(e) = std::fs::write(&path, text) {
            println!("[WARN] could not write {}: {e}", path.display());
        }
    }
    if let Some(path) = env_path("MATHLIB_ZERO_TACTIC_LEFTOVER") {
        let mut lines = total.leftover_at.clone();
        lines.sort();
        if let Err(e) = std::fs::write(&path, lines.join("\n") + "\n") {
            println!("[WARN] could not write {}: {e}", path.display());
        }
    }
    assert!(total.accepted > 0, "no declaration was accepted");
    assert!(
        total.empty <= MAX_EMPTY_BLOCKS,
        "{} `by` blocks with zero tactics (pinned at most {MAX_EMPTY_BLOCKS})",
        total.empty
    );
}
