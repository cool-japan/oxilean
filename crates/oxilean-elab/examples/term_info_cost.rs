//! The cost of recording term information (`FrontendOptions::term_info`): every step fixture
//! (and a generated file of nested terms) elaborated with recording off and on, alternately,
//! `ROUNDS` times; prints the total time of each side and their ratio.
//!
//! Run with `cargo run --release -p oxilean-elab --example term_info_cost [ROUNDS]`.

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FrontendOptions};
use std::path::PathBuf;
use std::time::{Duration, Instant};

fn inputs() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/steps");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .map(|d| {
            d.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|x| x == "lean"))
                .filter_map(|p| {
                    let name = p.file_name()?.to_string_lossy().to_string();
                    Some((name, std::fs::read_to_string(&p).ok()?))
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    // Deeply nested terms: the printed text of every node costs the size of its subterm.
    let mut nested = String::new();
    for k in 0..40 {
        let mut body = "x".to_string();
        for i in 0..k {
            body = format!("(fun (y{i} : Nat) => {body}) x");
        }
        nested.push_str(&format!("def nested{k} (x : Nat) : Nat := {body}\n"));
    }
    out.push(("generated_nested.lean".to_string(), nested));
    out
}

fn run(src: &str, term_info: bool) -> Duration {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let mut opts = FrontendOptions::default();
    opts.term_info = term_info;
    opts.timing = false;
    let start = Instant::now();
    let file = elaborate_source(src, &mut env, &opts);
    let elapsed = start.elapsed();
    std::hint::black_box(file);
    elapsed
}

fn main() {
    let rounds: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(20);
    let inputs = inputs();
    // Warm up (the prelude is built once per thread).
    for (_, src) in &inputs {
        run(src, false);
        run(src, true);
    }
    let mut total_off = Duration::ZERO;
    let mut total_on = Duration::ZERO;
    println!("input\toff_ms\ton_ms\tfactor");
    for (name, src) in &inputs {
        let mut off = Duration::ZERO;
        let mut on = Duration::ZERO;
        for _ in 0..rounds {
            off += run(src, false);
            on += run(src, true);
        }
        total_off += off;
        total_on += on;
        println!(
            "{name}\t{:.3}\t{:.3}\t{:.2}",
            off.as_secs_f64() * 1000.0 / rounds as f64,
            on.as_secs_f64() * 1000.0 / rounds as f64,
            on.as_secs_f64() / off.as_secs_f64().max(f64::MIN_POSITIVE)
        );
    }
    println!(
        "TOTAL\t{:.3}\t{:.3}\t{:.2}",
        total_off.as_secs_f64() * 1000.0 / rounds as f64,
        total_on.as_secs_f64() * 1000.0 / rounds as f64,
        total_on.as_secs_f64() / total_off.as_secs_f64().max(f64::MIN_POSITIVE)
    );
}
