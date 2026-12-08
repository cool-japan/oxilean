//! The writer round trip on a full export (gate G-5 of the elaborator-core
//! plan, wave E0): read every record of the export while replaying it on an
//! empty environment, write the records back, read what was written, and
//! compare the two stores constant by constant — names, levels, expressions
//! with binder names and infos, `mdata` payloads and `nondep` flags.
//!
//! ```sh
//! OXILEAN_LIBRARY_EXPORT=…/library-4.37/Init.ndjson \
//!   cargo test --release -p oxilean-export --test writer_round_trip -- --ignored
//! ```
//!
//! For a file written by LeanExport the written file is also the same file,
//! byte for byte; the test checks that too.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

use oxilean_export::{
    compare_stores, leanexport_order, read_records, read_streaming_records, write_export,
    ReplayLimits, ReplayOutcome, Replayer, WriteOptions,
};

const STACK_BYTES: usize = 512 << 20;

fn same_bytes(a: &Path, b: &Path) -> Result<bool, String> {
    let open = |p: &Path| {
        File::open(p)
            .map(|f| BufReader::with_capacity(1 << 20, f))
            .map_err(|e| format!("{p:?}: {e}"))
    };
    let (mut x, mut y) = (open(a)?, open(b)?);
    let (mut bx, mut by) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let n = x.read(&mut bx).map_err(|e| e.to_string())?;
        let mut filled = 0;
        while filled < n {
            let m = y.read(&mut by[filled..n]).map_err(|e| e.to_string())?;
            if m == 0 {
                return Ok(false);
            }
            filled += m;
        }
        if bx[..n] != by[..n] {
            return Ok(false);
        }
        if n == 0 {
            return Ok(y.read(&mut by).map_err(|e| e.to_string())? == 0);
        }
    }
}

fn round_trip(export: PathBuf, out: PathBuf) -> Result<Vec<String>, String> {
    let mut report = Vec::new();
    let mut replayer = Replayer::new()?;
    let limits = ReplayLimits::corpus();
    replayer.set_per_decl_fuel(limits.per_decl_fuel);
    let (mut checked, mut not_checked) = (0usize, Vec::new());
    let file = File::open(&export).map_err(|e| format!("{export:?}: {e}"))?;
    let (store, _) = read_streaming_records(
        BufReader::with_capacity(1 << 20, file),
        limits.read,
        |decl, _| {
            match replayer.replay(&decl).outcome {
                ReplayOutcome::Checked => checked += 1,
                other => not_checked.push(format!("{}: {other:?}", decl.primary_name())),
            }
            Ok(())
        },
    )
    .map_err(|e| format!("{export:?}: {e}"))?;
    report.push(format!(
        "read and replayed: {} declaration records, {checked} checked, {} not; {} mdata, {} nondep lets",
        store.decls.len(),
        not_checked.len(),
        store.mdata_count(),
        store.nondep_let_count()
    ));
    if !not_checked.is_empty() {
        return Err(format!(
            "not every declaration checked: {}",
            not_checked
                .iter()
                .take(10)
                .cloned()
                .collect::<Vec<_>>()
                .join("; ")
        ));
    }

    let w = File::create(&out).map_err(|e| format!("{out:?}: {e}"))?;
    write_export(
        &store,
        &leanexport_order(&store),
        WriteOptions::default(),
        BufWriter::with_capacity(1 << 20, w),
    )
    .map_err(|e| format!("{out:?}: {e}"))?;

    let back_file = File::open(&out).map_err(|e| format!("{out:?}: {e}"))?;
    let (back, _) = read_records(BufReader::with_capacity(1 << 20, back_file))
        .map_err(|e| format!("{out:?}: {e}"))?;
    let c = compare_stores(&store, &back);
    report.push(format!(
        "compared {} constants: {} only in the export, {} only in the copy, {} differ",
        c.compared,
        c.only_in_first.len(),
        c.only_in_second.len(),
        c.differing.len()
    ));
    if !c.is_equal() {
        let firsts: Vec<String> = c
            .differing
            .iter()
            .take(10)
            .map(|(n, why)| format!("{n}: {why}"))
            .collect();
        return Err(format!("the copy differs: {}", firsts.join("; ")));
    }
    if c.compared != store.decls.len() {
        return Err(format!(
            "{} constants compared of {} declaration records",
            c.compared,
            store.decls.len()
        ));
    }
    if back.mdata_count() != store.mdata_count()
        || back.nondep_let_count() != store.nondep_let_count()
    {
        return Err("mdata or nondep counts changed".to_string());
    }
    let identical = same_bytes(&export, &out)?;
    report.push(format!("byte-identical: {identical}"));
    if !identical {
        return Err("the copy is not the export byte for byte".to_string());
    }
    Ok(report)
}

#[test]
#[ignore = "needs a full export: OXILEAN_LIBRARY_EXPORT"]
fn writer_round_trip() {
    let Some(export) = std::env::var_os("OXILEAN_LIBRARY_EXPORT").map(PathBuf::from) else {
        panic!("OXILEAN_LIBRARY_EXPORT is not set");
    };
    let out = std::env::temp_dir().join(format!(
        "oxilean-writer-round-trip-{}.ndjson",
        std::process::id()
    ));
    let out_thread = out.clone();
    let worker = std::thread::Builder::new()
        .stack_size(STACK_BYTES)
        .spawn(move || round_trip(export, out_thread));
    let result = match worker.map(std::thread::JoinHandle::join) {
        Ok(Ok(r)) => r,
        Ok(Err(_)) => Err("the round-trip thread panicked".to_string()),
        Err(e) => Err(format!("cannot start the round-trip thread: {e}")),
    };
    let _ = std::fs::remove_file(&out);
    match result {
        Ok(lines) => {
            // On the process's stderr itself: libtest captures the print
            // macros of a passing test.
            let mut err = std::io::stderr().lock();
            for l in lines {
                let _ = writeln!(err, "writer_round_trip: {l}");
            }
        }
        Err(e) => panic!("writer round trip failed: {e}"),
    }
}
