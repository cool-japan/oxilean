//! Re-export tool: read a lean4export NDJSON file and write it back.
//!
//! Usage:
//! ```sh
//! cargo run -p oxilean-export --release --example reexport -- \
//!     IN.ndjson OUT.ndjson [--strip-mdata | --exact] [--kernel KERNEL_OUT.ndjson] [--compare]
//! ```
//!
//! * `OUT.ndjson` — every declaration record of `IN`, written from the
//!   records (lossless: `mdata` and `nondep` kept), in file order. For a file
//!   written by LeanExport this reproduces the file byte for byte.
//!   `--strip-mdata` writes what LeanExport writes without `--export-mdata`.
//!   `--exact` shares expression records by their written text (Lean's
//!   `Expr.equal`), as the library dump does; with it the kernel export is
//!   built with exact sharing too (binder names and infos kept apart).
//! * `--kernel KERNEL_OUT.ndjson` — replay `IN` on an empty environment and
//!   write the constants the kernel installed for every declaration that
//!   checked (recursors as the kernel derived them), from the kernel's terms.
//!   This is OxiLean's own export, for an independent checker such as
//!   `nanoda_bin`.
//! * `--compare` — read `OUT` back and compare it with `IN` constant by
//!   constant (exit 1 on any difference).
//!
//! `reexport --diff A.ndjson B.ndjson` only compares two files constant by
//! constant (exit 1 on any difference).

use std::fs::File;
use std::io::{BufReader, BufWriter};
use std::time::Instant;

use oxilean_export::{
    compare_stores, decl_from_env, leanexport_order, read_records, read_streaming_records,
    write_export, KernelRecords, ReplayLimits, ReplayOutcome, Replayer, WriteOptions,
};

/// The checking thread's stack (the kernel walks terms by recursion; the
/// `oxilean-verify` command-line tool uses the same default).
const STACK_BYTES: usize = 512 << 20;

fn main() {
    let worker = std::thread::Builder::new()
        .name("reexport".to_string())
        .stack_size(STACK_BYTES)
        .spawn(run);
    let code = match worker.map(std::thread::JoinHandle::join) {
        Ok(Ok(Ok(code))) => code,
        Ok(Ok(Err(e))) => {
            eprintln!("reexport: {e}");
            2
        }
        Ok(Err(_)) => {
            eprintln!("reexport: the worker thread panicked");
            3
        }
        Err(e) => {
            eprintln!("reexport: cannot start the worker thread: {e}");
            3
        }
    };
    std::process::exit(code);
}

fn open(path: &str) -> Result<BufReader<File>, String> {
    File::open(path)
        .map(|f| BufReader::with_capacity(1 << 20, f))
        .map_err(|e| format!("cannot open {path}: {e}"))
}

fn create(path: &str) -> Result<BufWriter<File>, String> {
    File::create(path)
        .map(|f| BufWriter::with_capacity(1 << 20, f))
        .map_err(|e| format!("cannot create {path}: {e}"))
}

fn run() -> Result<i32, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut positional = Vec::new();
    let mut strip = false;
    let mut exact = false;
    let mut compare = false;
    let mut kernel_out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--strip-mdata" => strip = true,
            "--exact" => exact = true,
            "--compare" => compare = true,
            "--kernel" => kernel_out = it.next().cloned(),
            "--diff" => positional.insert(0, a.clone()),
            _ => positional.push(a.clone()),
        }
    }
    if positional.first().map(String::as_str) == Some("--diff")
        || args.first().map(String::as_str) == Some("--diff")
    {
        let files: Vec<&String> = positional
            .iter()
            .filter(|a| a.as_str() != "--diff")
            .collect();
        let [a, b] = files.as_slice() else {
            return Err("usage: reexport --diff A B".to_string());
        };
        let (sa, _) = read_records(open(a)?).map_err(|e| format!("{a}: {e}"))?;
        let (sb, _) = read_records(open(b)?).map_err(|e| format!("{b}: {e}"))?;
        return Ok(report_comparison(&compare_stores(&sa, &sb), a, b));
    }
    let [input, output] = positional.as_slice() else {
        return Err(
            "usage: reexport IN OUT [--strip-mdata | --exact] [--kernel KERNEL_OUT] [--compare]"
                .to_string(),
        );
    };
    let start = Instant::now();

    // Records, and (with --kernel) the replay, in one pass over IN.
    let mut replayer = Replayer::new()?;
    let limits = ReplayLimits::corpus();
    replayer.set_per_decl_fuel(limits.per_decl_fuel);
    let mut checked = Vec::new();
    let mut not_checked = 0usize;
    let (store, _stats) = if kernel_out.is_some() {
        read_streaming_records(open(input)?, limits.read, |decl, span| {
            let entry = replayer.replay(&decl);
            if matches!(entry.outcome, ReplayOutcome::Checked) {
                checked.push(span);
            } else {
                not_checked += 1;
            }
            Ok(())
        })
    } else {
        read_records(open(input)?)
    }
    .map_err(|e| format!("{input}: {e}"))?;
    eprintln!(
        "read {input}: {} names, {} levels, {} exprs ({} mdata, {} nondep lets), {} declaration records, {:.1}s",
        store.names.len(),
        store.levels.len(),
        store.exprs.len(),
        store.mdata_count(),
        store.nondep_let_count(),
        store.decls.len(),
        start.elapsed().as_secs_f64()
    );

    let selection = leanexport_order(&store);
    let ws = write_export(
        &store,
        &selection,
        WriteOptions {
            strip_mdata: strip,
            exact,
        },
        create(output)?,
    )
    .map_err(|e| format!("{output}: {e}"))?;
    eprintln!(
        "wrote {output}: {} names, {} levels, {} exprs, {} declaration records, {:.1}s",
        ws.names,
        ws.levels,
        ws.exprs,
        ws.decl_records,
        start.elapsed().as_secs_f64()
    );

    if let Some(kout) = kernel_out {
        let mut kr = if exact {
            KernelRecords::new_exact(store.meta.clone())
        } else {
            KernelRecords::new(store.meta.clone())
        };
        for span in &checked {
            let rec = store
                .decls
                .get(span.first)
                .ok_or_else(|| "declaration span out of range".to_string())?;
            let decl = decl_from_env(replayer.env(), &store, rec)?;
            kr.add_decl(&decl)?;
        }
        let kstore = kr.finish();
        let ksel: Vec<usize> = (0..kstore.decls.len()).collect();
        let kopts = WriteOptions {
            strip_mdata: false,
            exact,
        };
        let ks = write_export(&kstore, &ksel, kopts, create(&kout)?)
            .map_err(|e| format!("{kout}: {e}"))?;
        eprintln!(
            "wrote {kout}: {} declarations checked and written ({} not checked), {} exprs, {:.1}s",
            ks.decls,
            not_checked,
            ks.exprs,
            start.elapsed().as_secs_f64()
        );
    }

    if compare {
        let (back, _) = read_records(open(output)?).map_err(|e| format!("{output}: {e}"))?;
        return Ok(report_comparison(
            &compare_stores(&store, &back),
            input,
            output,
        ));
    }
    Ok(0)
}

fn report_comparison(c: &oxilean_export::StoreComparison, a: &str, b: &str) -> i32 {
    eprintln!(
        "compare: {} compared, {} only in {a}, {} only in {b}, {} differ",
        c.compared,
        c.only_in_first.len(),
        c.only_in_second.len(),
        c.differing.len()
    );
    let shown = if std::env::var_os("REEXPORT_SHOW_ALL").is_some() {
        usize::MAX
    } else {
        20
    };
    for (n, why) in c.differing.iter().take(shown) {
        eprintln!("  differs: {n}: {why}");
    }
    for n in c.only_in_first.iter().take(10) {
        eprintln!("  only in {a}: {n}");
    }
    for n in c.only_in_second.iter().take(10) {
        eprintln!("  only in {b}: {n}");
    }
    i32::from(!c.is_equal())
}
