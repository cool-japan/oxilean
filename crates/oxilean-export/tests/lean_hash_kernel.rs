//! Gate G-HASH-KERNEL (wave E1, step S3; decision K1.h): for every constant of Init and Std in
//! the library exports, Lean's hash of its type and of its value, computed by the kernel's
//! nodes (`Expr::lean_hash`, `oxilean_kernel::lean_hash::expr`) on the terms the reader
//! materializes from the records, equals Lean's own `Expr.hash` (the `expr_type` /
//! `expr_value` rows of `librarydump hash-vectors`, keyed by the constant's `nameKey`).
//!
//! The kernel decodes the records here (not in the kernel crate, which has no dependency and so
//! no reader). Before step S6 the reader erases `mdata` and the `nondep` flag of `letE`
//! (`materialize.rs`), so the rows whose Lean term holds one of them differ: that set is a
//! named outcome (`mdata/nondep not in kernel terms`), listed by name in the file
//! `OXILEAN_HASH_KERNEL_OUT` and compared, outside this test, with the design's lists
//! (`REV/premdata.{Init,Std}.tsv`). `Nat.repeat.eq_def`'s value row is the named outcome
//! `resolved copy not decodable before the Std cache` (the vector hashes Std's copy, which is
//! not a record of `Std.ndjson`): not compared.
//!
//! Ignored by default. Run (release, under the memory guard):
//!
//! ```text
//! OXILEAN_HASH_VECTORS=<vectors.run1.tsv> \
//! OXILEAN_HASH_KERNEL_EXPORTS=<Init.ndjson>:<Std.ndjson> \
//! OXILEAN_HASH_KERNEL_OUT=<out.tsv> \
//! [OXILEAN_HASH_KERNEL_EXPECT=118861,109146] \
//!   cargo test -p oxilean-export --release --test lean_hash_kernel -- --ignored --nocapture
//! ```
//!
//! With `OXILEAN_HASH_KERNEL_EXPECT=<types>,<values>` the test asserts those equal counts and
//! that no constant is oversized; without it, it only reports.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Write};

use oxilean_export::json::{parse, JsonValue};
use oxilean_export::{read_streaming, ExportDecl, Limits};
use oxilean_kernel::{Expr, Name, NameView};

/// One component of a `nameKey`: a string, or a number as its decimal text.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
enum Comp {
    Str(String),
    Num(String),
}

type Key = Vec<Comp>;

fn key_of_name(name: &Name) -> Key {
    let mut out = Vec::new();
    let mut cur = name.clone();
    loop {
        let next = match cur.view() {
            NameView::Anonymous => break,
            NameView::Str(p, s) => {
                out.push(Comp::Str(s.to_string()));
                p.clone()
            }
            NameView::Num(p, n) => {
                out.push(Comp::Num(n.to_string()));
                p.clone()
            }
        };
        cur = next;
    }
    out.reverse();
    out
}

fn key_of_json(text: &str) -> Option<Key> {
    let outer = parse(text.as_bytes()).ok()?;
    let inner = parse(outer.as_str()?.as_bytes()).ok()?;
    inner
        .as_array()?
        .iter()
        .map(|c| match c {
            JsonValue::Str(s) => Some(Comp::Str(s.clone())),
            JsonValue::Int(t) => Some(Comp::Num(t.clone())),
            _ => None,
        })
        .collect()
}

fn dotted(key: &Key) -> String {
    key.iter()
        .map(|c| match c {
            Comp::Str(s) | Comp::Num(s) => s.as_str(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// Whether a term contains a `Let` (for the prediction of the planted fault "let seed 37 -> 38").
fn has_let(e: &Expr) -> bool {
    let mut seen: HashSet<*const Expr> = HashSet::new();
    let mut stack: Vec<&Expr> = vec![e];
    while let Some(e) = stack.pop() {
        match e {
            Expr::Let(..) => return true,
            Expr::App(f, a) => {
                for c in [f, a] {
                    if seen.insert(c.as_ptr()) {
                        stack.push(c);
                    }
                }
            }
            Expr::Lam(_, _, t, b) | Expr::Pi(_, _, t, b) => {
                for c in [t, b] {
                    if seen.insert(c.as_ptr()) {
                        stack.push(c);
                    }
                }
            }
            Expr::Proj(_, _, c) => {
                if seen.insert(c.as_ptr()) {
                    stack.push(c);
                }
            }
            Expr::Sort(_) | Expr::BVar(_) | Expr::FVar(_) | Expr::Const(..) | Expr::Lit(_) => {}
        }
    }
    false
}

#[derive(Default)]
struct Tally {
    equal: usize,
    unequal: usize,
    no_vector: usize,
    equal_with_let: usize,
    named_repeat: usize,
}

const REPEAT_EQ_DEF: &str = "Nat.repeat.eq_def";

#[test]
#[ignore = "reads the library exports and the hash vectors of the corpus"]
fn g_hash_kernel() {
    let vectors = std::env::var("OXILEAN_HASH_VECTORS")
        .unwrap_or_else(|_| panic!("set OXILEAN_HASH_VECTORS"));
    let exports = std::env::var("OXILEAN_HASH_KERNEL_EXPORTS")
        .unwrap_or_else(|_| panic!("set OXILEAN_HASH_KERNEL_EXPORTS (paths joined by ':')"));
    let mut out = std::env::var("OXILEAN_HASH_KERNEL_OUT")
        .ok()
        .map(|p| File::create(&p).unwrap_or_else(|e| panic!("{p}: {e}")));

    // Lean's values, keyed by part ("type"/"value") and nameKey.
    let mut lean: HashMap<(bool, Key), u32> = HashMap::new();
    let text = std::fs::read_to_string(&vectors).unwrap_or_else(|e| panic!("{vectors}: {e}"));
    let mut bad_rows = 0usize;
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(kind), Some(input), Some(value)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let is_value = match kind {
            "expr_type" => false,
            "expr_value" => true,
            _ => continue,
        };
        match (key_of_json(input), value.parse::<u32>()) {
            (Some(k), Ok(v)) => {
                lean.insert((is_value, k), v);
            }
            _ => bad_rows += 1,
        }
    }
    drop(text);
    let vector_types = lean.keys().filter(|(v, _)| !v).count();
    let vector_values = lean.len() - vector_types;
    println!(
        "G-HASH-KERNEL\tvectors\ttypes={vector_types}\tvalues={vector_values}\tunparsed={bad_rows}"
    );

    let mut types = Tally::default();
    let mut values = Tally::default();
    let mut exported: HashSet<(bool, Key)> = HashSet::new();
    let mut seen_names: HashMap<Key, usize> = HashMap::new();
    let mut oversized = 0usize;
    let mut records = 0usize;
    for (file_index, path) in exports.split(':').enumerate() {
        let file = File::open(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let short = path.rsplit('/').next().unwrap_or(path).to_string();
        let mut check = |name: &Name, is_value: bool, e: &Expr| {
            let key = key_of_name(name);
            let tally = if is_value { &mut values } else { &mut types };
            if is_value && dotted(&key) == REPEAT_EQ_DEF {
                tally.named_repeat += 1;
                exported.insert((is_value, key));
                return;
            }
            let got = e.lean_hash();
            match lean.get(&(is_value, key.clone())) {
                None => {
                    tally.no_vector += 1;
                    if let Some(f) = out.as_mut() {
                        let _ =
                            writeln!(f, "NOVECTOR\t{short}\t{}\t{}", dotted(&key), part(is_value));
                    }
                }
                Some(&want) if want == got => {
                    tally.equal += 1;
                    if has_let(e) {
                        tally.equal_with_let += 1;
                    }
                }
                Some(&want) => {
                    tally.unequal += 1;
                    if let Some(f) = out.as_mut() {
                        let _ = writeln!(
                            f,
                            "UNEQUAL\t{short}\t{}\t{}\tlean={want}\tkernel={got}",
                            dotted(&key),
                            part(is_value)
                        );
                    }
                }
            }
            exported.insert((is_value, key));
        };
        let result = read_streaming(BufReader::new(file), Limits::corpus(), |decl| {
            let mut one = |name: &Name, ty: &Expr, value: Option<&Expr>| {
                records += 1;
                *seen_names.entry(key_of_name(name)).or_default() |= 1 << file_index;
                check(name, false, ty);
                if let Some(v) = value {
                    check(name, true, v);
                }
            };
            match &decl {
                ExportDecl::Axiom(v) => one(&v.common.name, &v.common.ty, None),
                ExportDecl::Definition(v) => one(&v.common.name, &v.common.ty, Some(&v.value)),
                ExportDecl::Theorem(v) => one(&v.common.name, &v.common.ty, Some(&v.value)),
                ExportDecl::Opaque(v) => one(&v.common.name, &v.common.ty, Some(&v.value)),
                ExportDecl::Quot(v) => one(&v.common.name, &v.common.ty, None),
                ExportDecl::Inductive(b) => {
                    for t in &b.types {
                        one(&t.common.name, &t.common.ty, None);
                    }
                    for c in &b.ctors {
                        one(&c.common.name, &c.common.ty, None);
                    }
                    for r in &b.recs {
                        one(&r.common.name, &r.common.ty, None);
                    }
                }
                ExportDecl::Oversized(o) => {
                    oversized += o.names.len();
                    println!("G-HASH-KERNEL\toversized\t{short}\t{:?}", o.names.first());
                }
            }
            Ok(())
        });
        if let Err(e) = result {
            panic!("{path}: {e}");
        }
        println!("G-HASH-KERNEL\tread\t{short}\trecords so far {records}");
    }
    let not_exported_types = lean
        .keys()
        .filter(|k| !k.0 && !exported.contains(*k))
        .count();
    let not_exported_values = lean
        .keys()
        .filter(|k| k.0 && !exported.contains(*k))
        .count();
    let in_both = seen_names.values().filter(|m| **m == 3).count();
    for (label, t) in [("types", &types), ("values", &values)] {
        println!(
            "G-HASH-KERNEL\t{label}\tequal={}\tunequal={}\tno_vector={}\tnamed_repeat_eq_def={}\tequal_containing_let={}",
            t.equal, t.unequal, t.no_vector, t.named_repeat, t.equal_with_let
        );
    }
    println!(
        "G-HASH-KERNEL\tnot_exported\ttypes={not_exported_types}\tvalues={not_exported_values}\tnames_in_both_exports={in_both}\toversized={oversized}\tconstant_records={records}"
    );
    if let Ok(expect) = std::env::var("OXILEAN_HASH_KERNEL_EXPECT") {
        let mut it = expect.split(',').map(|x| x.trim().parse::<usize>());
        let (Some(Ok(et)), Some(Ok(ev))) = (it.next(), it.next()) else {
            panic!("OXILEAN_HASH_KERNEL_EXPECT=<types>,<values>");
        };
        let ok = types.equal == et && values.equal == ev && oversized == 0 && bad_rows == 0;
        println!("G-HASH-KERNEL: {}", if ok { "PASS" } else { "FAIL" });
        assert!(
            ok,
            "G-HASH-KERNEL: expected {et} types and {ev} values equal"
        );
    }
}

fn part(is_value: bool) -> &'static str {
    if is_value {
        "value"
    } else {
        "type"
    }
}
