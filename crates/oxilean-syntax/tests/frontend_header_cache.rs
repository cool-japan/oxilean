//! **The proof of the header-state cache** (wave W11, step S3; `src/frontend/cache.rs`): the
//! state a cache serves equals the state filed afresh, for every header of the inputs.
//!
//! * `served_equals_filed_on_the_probes` (default run): the 31 header probes of
//!   `tests/fixtures/frontend/header/src` and the headers written for the test below, each built
//!   with [`HeaderState::build_from`] (no cache) and with [`HeaderState::build_cached`] through
//!   one cache, twice over (the second round is served); compared: every entry in order with its
//!   time, category, declaration, leading flag and priority, the token table, the kinds and the
//!   tables of every category, the issues. Expected: every header equal, and the cache served
//!   both kinds of hit (same times; re-stamped with the file's times), so that the proof covers
//!   the re-stamping.
//! * `planted_no_retier_is_caught` (feature `instrument-faults`): a cache that serves a hit with
//!   the times it was filed with must make at least one header differ.
//! * `served_equals_filed_on_the_toolchain_only_gold_files` (`#[ignore]`: `OXILEAN_GOLD_ROOT`,
//!   `MATHLIB4_ROOT`): the same on the headers of the 152 gold files whose imports are toolchain
//!   modules.

mod gold;

use oxilean_syntax::api::CommandParser;
use oxilean_syntax::frontend::cache::HeaderStateCache;
use oxilean_syntax::frontend::header::HeaderState;
use oxilean_syntax::frontend::imports::HeaderSyntax;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, ParserEnv};
use std::path::PathBuf;

/// Headers whose filing sequences coincide with another's at other times: a module without
/// parser registrations imported first moves every later module of the order.
const SHIFTED: &[(&str, &str)] = &[
    (
        "shift_a",
        "import Init.Data.Nat.Basic\nimport Std.Data.HashMap\n",
    ),
    (
        "shift_b",
        "import Init.Data.List.Basic\nimport Std.Data.HashMap\n",
    ),
    (
        "shift_c",
        "import Std.Data.HashMap\nimport Init.Data.Nat.Basic\n",
    ),
    ("shift_d", "import Init.Data.Array.Basic\nimport Init\n"),
    ("shift_e", "import Init.Data.String.Basic\nimport Init\n"),
];

/// The probes' sources and the shifted headers, as (name, text).
fn inputs() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/frontend/header/src");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "lean"))
        .map(|p| {
            let text =
                std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
            (
                p.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                text,
            )
        })
        .collect();
    out.sort();
    out.extend(
        SHIFTED
            .iter()
            .map(|(n, t)| ((*n).to_owned(), (*t).to_owned())),
    );
    out
}

/// What the state after a header is, as text: entries in order with their times, the token
/// table, every category with its kinds and tables, the issues.
fn digest(state: &HeaderState) -> String {
    let mut out = String::new();
    for (tier, entry) in state.env.state.entries() {
        out.push_str(&format!(
            "E {tier:?} {}:{} {} {}\n",
            entry.cat, entry.decl, entry.leading, entry.prio
        ));
    }
    let tokens: Vec<String> = state
        .env
        .token_table()
        .values()
        .iter()
        .map(|t| t.to_string())
        .collect();
    out.push_str(&format!("T {tokens:?}\n"));
    for c in state.env.category_names() {
        if let Some(cat) = state.env.category(&c) {
            out.push_str(&format!("C {c} {cat:?}\n"));
        }
    }
    out.push_str(&format!("I {:?}\n", state.issues));
    out
}

fn header_of(toolchain: &Toolchain, name: &str, text: &str) -> HeaderSyntax {
    let input = InputContext::new(text, name);
    HeaderSyntax::read(&toolchain.frontend().parse_header(&input).syntax)
}

/// (headers compared, headers that differ) of `cache` against fresh builds, over two rounds.
fn compare(cache: &HeaderStateCache, inputs: &[(String, String)]) -> (usize, Vec<String>) {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let (mut compared, mut differ) = (0, Vec::new());
    for round in 0..2 {
        for (name, text) in inputs {
            let header = header_of(&toolchain, name, text);
            let main = Name::anonymous();
            let fresh = HeaderState::build_from(&*toolchain, &header, main.clone());
            let served = HeaderState::build_cached(&*toolchain, &header, main, cache);
            compared += 1;
            if digest(&fresh) != digest(&served) {
                differ.push(format!("round {round}: {name}"));
            }
        }
    }
    (compared, differ)
}

#[test]
fn served_equals_filed_on_the_probes() {
    let inputs = inputs();
    let cache = HeaderStateCache::new(64);
    let (compared, differ) = compare(&cache, &inputs);
    let stats = cache.stats();
    eprintln!(
        "header cache proof: {compared} headers, {} differ, {stats:?}",
        differ.len()
    );
    assert_eq!(compared, 2 * inputs.len());
    assert!(differ.is_empty(), "{differ:?}");
    assert!(stats.served_same_times > 0, "{stats:?}");
    assert!(stats.served_retiered > 0, "no re-stamped hit: {stats:?}");
}

#[cfg(feature = "instrument-faults")]
#[test]
fn planted_no_retier_is_caught() {
    use oxilean_syntax::frontend::cache::CacheFault;
    let cache = HeaderStateCache::new(64).with_fault(CacheFault::NoRetier);
    let (_, differ) = compare(&cache, &inputs());
    eprintln!("under NoRetier: {} headers differ", differ.len());
    assert!(!differ.is_empty());
}

#[test]
#[ignore = "reads the gold dump and the corpus sources (OXILEAN_GOLD_ROOT, MATHLIB4_ROOT)"]
fn served_equals_filed_on_the_toolchain_only_gold_files() {
    use gold::reader::{corpus_files, GoldFile};
    let gold_root = gold::gold_root();
    let mathlib = gold::dir_var(gold::ENV_MATHLIB4_ROOT);
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let mut inputs = Vec::new();
    for path in corpus_files(&gold_root) {
        let file = GoldFile::open(&gold_root, &path);
        if file.header.import_failed {
            continue;
        }
        let toolchain_only = file.header.imports.iter().all(|i| {
            Name::from_display(&i.module)
                .ok()
                .is_some_and(|m| toolchain.graph().get(&m).is_some())
        });
        if toolchain_only {
            let source = gold::sources::read_source(&mathlib, &file.key);
            inputs.push((file.key.clone(), source.text.clone()));
        }
    }
    let cache = HeaderStateCache::new(64);
    let (compared, differ) = compare(&cache, &inputs);
    eprintln!(
        "header cache proof (gold): {compared} headers, {} differ, {:?}",
        differ.len(),
        cache.stats()
    );
    assert_eq!(inputs.len(), 152);
    assert!(differ.is_empty(), "{differ:?}");
}
