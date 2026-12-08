//! **Gates G-N1 and G-E of mode N on the toolchain-only gold files** (wave W11, step S2): the
//! gold files whose imports are all toolchain modules, read by [`Frontend::parse_file`] from
//! their source alone (`MATHLIB4_ROOT`) and compared with the gold dump (`OXILEAN_GOLD_ROOT`).
//!
//! Per command record: the outcome of mode G's comparison (`gold::context::classify`: the tree,
//! the parse messages), the end position (gold's `range[1]` after whitespace, unless Lean
//! reported a parse error), the range (G-E: `getPos?` .. `getTailPos?`), and the state the
//! command was parsed in (tokens, every category's kinds, categories) against gold's header sets
//! plus the deltas up to the record. Rows after a command whose effect the driver does not know
//! are counted apart (a carried gap).
//!
//! Expected (design W11, M7, written into the step's log before the first run): 152 files,
//! 2,178 command records, every one identical with its range and state equal. Measured on the
//! first run and kept: every record identical, but 8 of them under one of two named gaps the
//! design did not predict ([`GAPS`]): a command `aesop/Aesop/Check.lean` defines itself with a
//! macro (the no-handler rule's class 2) and a header importing `Lake.Load.Manifest`, a module
//! whose data is not shipped (step S1's `data_not_shipped`).
//! With `--features instrument-faults`, the planted fault `FrontendFault::NoScopedActivation`
//! must make rows differ.
//!
//! Both tests are ignored (they read the gold dump and the corpus sources):
//! `cargo test -p oxilean-syntax --test frontend_files_gold -- --ignored`.

mod gold;

use gold::context::{after_whitespace, classify, Outcome};
use gold::reader::{corpus_files, GoldFile, GoldState, SetCache};
use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::{FileConfig, Frontend, FrontendState};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, ParserEnv};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicU64;
use std::sync::Arc;

/// Toolchain-only gold files.
const FILES: usize = 152;
/// Their command records.
const COMMANDS: usize = 2_178;
/// The records parsed in a known state (all identical); the other 8 are under [`GAPS`] and are
/// identical too.
const KNOWN: usize = 2_170;
/// The files with a state gap: the first command whose effect is not known (`None`: the header).
const GAPS: [(&str, Option<usize>); 2] = [
    ("aesop/Aesop/Check.lean", Some(11)),
    ("importGraph/ImportGraphLake/CurrentModule.lean", None),
];

fn sets(env: &dyn ParserEnv) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut cats = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    for c in env.category_names() {
        cats.insert(c.to_string());
        if let Some(cat) = env.category(&c) {
            for kind in cat.kinds.iter() {
                kinds.insert(format!("{c}:{kind}"));
            }
        }
    }
    let tokens = env
        .token_table()
        .values()
        .iter()
        .map(|t| t.to_string())
        .collect();
    (tokens, kinds, cats)
}

fn state_equal(ours: &FrontendState, gold: &GoldState) -> bool {
    let env = ours.env(Arc::new(AtomicU64::new(0)));
    let (tokens, kinds, cats) = sets(&env);
    tokens == gold.tokens && kinds == gold.kinds && cats == gold.categories
}

/// The counts of one pass: `(state, what) -> n`, with samples of what is not identical.
struct Pass {
    files: usize,
    counts: BTreeMap<(&'static str, String), usize>,
    samples: Vec<String>,
    gaps: BTreeSet<(String, Option<usize>)>,
}

fn run(frontend: &Frontend) -> Pass {
    let gold_root = gold::gold_root();
    let mathlib = gold::dir_var(gold::ENV_MATHLIB4_ROOT);
    let toolchain = oxilean_syntax::frontend::toolchain::Toolchain::shipped()
        .expect("the shipped toolchain builds");
    let mut cache = SetCache::new(&gold_root, 64);
    let mut pass = Pass {
        files: 0,
        counts: BTreeMap::new(),
        samples: Vec::new(),
        gaps: BTreeSet::new(),
    };
    for path in corpus_files(&gold_root) {
        let mut file = GoldFile::open(&gold_root, &path);
        let h = file.header.clone();
        if h.import_failed {
            continue;
        }
        let toolchain_imports = h.imports.iter().all(|i| {
            Name::from_display(&i.module)
                .ok()
                .is_some_and(|m| toolchain.graph().get(&m).is_some())
        });
        if !toolchain_imports {
            continue;
        }
        pass.files += 1;
        let source = gold::sources::read_source(&mathlib, &file.key);
        let config = FileConfig {
            main_module: Name::from_display(&h.module).unwrap_or_else(|_| Name::anonymous()),
            ..FileConfig::plain(&file.key)
        };
        let out = frontend.parse_file(&source.text, &config);
        let input = InputContext::new(&source.text, &file.key);
        let add = |pass: &mut Pass, state: &'static str, what: &str, sample: String| {
            *pass.counts.entry((state, what.to_owned())).or_default() += 1;
            if !sample.is_empty() && pass.samples.len() < 40 {
                pass.samples.push(sample);
            }
        };
        if print(&out.header.output.syntax) == h.header_tree {
            add(&mut pass, "header", "identical", String::new());
        } else {
            add(&mut pass, "header", "different", file.key.clone());
        }
        let mut want = GoldState::after_header(&h, &mut cache);
        let mut k = 0;
        while let Some(c) = file.next_command() {
            want.apply(&c);
            let (_, oracle) = c.split();
            let before = if k == 0 {
                &out.header.after
            } else {
                match out.commands.get(k - 1) {
                    Some(s) => &s.after,
                    None => &out.header.after,
                }
            };
            let state = if before.unknown.is_some() {
                "carried"
            } else {
                "known"
            };
            let Some(step) = out.commands.get(k) else {
                add(&mut pass, state, "missing", format!("{} #{k}", file.key));
                k += 1;
                continue;
            };
            let outcome = classify(&step.output, &before.parser_state, &oracle);
            let end_ok = oracle.has_parse_error()
                || step.output.state.pos.byte_idx() == after_whitespace(&input, oracle.range[1]);
            let range = step.range.map(|(a, b)| [a.byte_idx(), b.byte_idx()]);
            let what = if outcome != Outcome::Identical {
                outcome.name().to_owned()
            } else if !end_ok {
                "end different".to_owned()
            } else if range != Some(oracle.range) {
                "range different (G-E)".to_owned()
            } else if !state_equal(before, &want) {
                "state different".to_owned()
            } else {
                "identical".to_owned()
            };
            let sample = if what == "identical" {
                String::new()
            } else {
                format!("{} #{k} [{state}] {what}", file.key)
            };
            add(&mut pass, state, &what, sample);
            k += 1;
        }
        let ours = out.commands.len().saturating_sub(1);
        if ours != k {
            add(
                &mut pass,
                "file",
                "command count different",
                format!("{}: ours {ours}, gold {k}", file.key),
            );
        }
        if let Some(gap) = out.commands.last().and_then(|s| s.after.unknown.as_ref()) {
            pass.gaps.insert((file.key.clone(), gap.command_index));
            add(
                &mut pass,
                "file",
                "state gap",
                format!("{}: #{:?} {:?}", file.key, gap.command_index, gap.cause),
            );
        }
    }
    for ((state, what), n) in &pass.counts {
        eprintln!("G-N1: {state}\t{what}\t{n}");
    }
    for s in &pass.samples {
        eprintln!("  {s}");
    }
    pass
}

/// G-N1 and G-E: the 152 toolchain-only gold files from their text alone.
#[test]
#[ignore = "reads the gold dump and the corpus sources (OXILEAN_GOLD_ROOT, MATHLIB4_ROOT)"]
fn g_n1_g_e_toolchain_only_gold_files() {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let pass = run(&frontend);
    assert_eq!(pass.files, FILES, "toolchain-only files");
    let identical = pass
        .counts
        .get(&("known", "identical".to_owned()))
        .copied()
        .unwrap_or(0);
    let headers = pass
        .counts
        .get(&("header", "identical".to_owned()))
        .copied()
        .unwrap_or(0);
    assert_eq!(headers, FILES, "identical headers");
    let carried_identical = pass
        .counts
        .get(&("carried", "identical".to_owned()))
        .copied()
        .unwrap_or(0);
    let expected: BTreeSet<(String, Option<usize>)> =
        GAPS.iter().map(|(f, i)| ((*f).to_owned(), *i)).collect();
    assert_eq!(pass.gaps, expected, "the named state gaps");
    assert_eq!(
        identical, KNOWN,
        "identical known-state records (G-N1, G-E)"
    );
    assert_eq!(
        identical + carried_identical,
        COMMANDS,
        "identical command records, carried ones included"
    );
    let total: usize = pass
        .counts
        .iter()
        .filter(|((s, _), _)| *s == "known" || *s == "carried")
        .map(|(_, n)| n)
        .sum();
    assert_eq!(total, COMMANDS, "command records");
}

/// The planted fault `NoScopedActivation`: rows of G-N1 differ.
#[cfg(feature = "instrument-faults")]
#[test]
#[ignore = "reads the gold dump and the corpus sources (OXILEAN_GOLD_ROOT, MATHLIB4_ROOT)"]
fn g_n1_fault_no_scoped_activation_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let frontend = Frontend::toolchain()
        .expect("the shipped toolchain builds")
        .with_fault(FrontendFault::NoScopedActivation);
    let pass = run(&frontend);
    let identical = pass
        .counts
        .get(&("known", "identical".to_owned()))
        .copied()
        .unwrap_or(0);
    eprintln!("NoScopedActivation: {identical} of {COMMANDS} identical");
    assert!(identical < COMMANDS, "the fault shows");
}
