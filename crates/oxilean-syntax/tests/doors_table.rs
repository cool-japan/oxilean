//! The door table of the user-code rule (`data/doors.tsv`, embedded as
//! [`oxilean_syntax::grammar::embedded::DOORS`]; W11 user-code decision D1.3, steps S4i entry 1
//! and S4k entry 0).
//!
//! The table is computed from the compiled IR of the pinned toolchain (`import Lean, Lake`) by
//! `tools/lean-grammar-dump` (`grammardump doors`, `GD/Doors*.lean`) with the hand files of
//! `tools/lean-grammar-dump/doors/` (seeds, sites, registration fields: every hand row cites
//! Lean's source line), the registry search `--reg-search bounded` (the tool's default; MANIFEST
//! `mode=bounded`). It is PROVISIONAL: the premises it rests on are listed in the crate's README
//! and in the report's `PREMISE` lines (P1, REG-BOUND, ATTRNOT, ATTREDGE, K1, K3, QPD, …).
//! Door round six (bundle `frozen-r6b`, seventh check: merge as provisional).
//!
//! The always-on tests read the embedded text: every line parses into one of the four row
//! types; one row per attribute, of exactly one form (`R <site>`, `R undecided`,
//! `R-if-simproc <site>`, `N attrnot:<source>`: an N row has no other form since round six);
//! the condition column of a kind row; the times of a site row (`parse` included); the counts
//! (pinned here, so that a regeneration that moves them changes this file on purpose); the
//! members the door rounds established; the sha256 of the table against `data/MANIFEST`.
//!
//! The live test (`doors_table_regenerates`, ignored: it needs real Lean) builds the tool, runs
//! `doors/run-doors.sh`, compares `doors.tsv` byte for byte with the embedded table, requires
//! the report's `PREMISE REG-BOUND`, `PREMISE BOUNDS` and `PREMISE RSITE` lines, and then runs
//! the fifteen planted gates of the door rounds (one hand row removed, added or doubled, or the
//! self-test plant `DOORS_PLANT=selftest-store`): each must fail the run with exit 4 and its own
//! report line, except `attrnot` / `attrnot2` (an attrnot row removed: the attribute must
//! become `R undecided`, never N) and `feed` (a feed row removed: exit 4 with an ERROR line, or
//! exit 0 without a new N row and without a lost non-N row). Every gate's outcome is printed
//! (`GATE <name> rc=<exit> …`) before the test asserts them all.
//! Environment: `OXILEAN_LEAN_SYSROOT` (the pinned toolchain) and `OXILEAN_LEAN_GUARD` (the
//! machine's Lean lock and memory guard, called as `<guard> <limit_mb> <command…>`), the same
//! variables as `tools/lean-grammar-dump/run.sh`. The build runs with a 7000 MB limit, each run
//! with 6000 MB. Every output goes below `std::env::temp_dir()`. `OXILEAN_DOORS_GATES` (a
//! comma-separated list of gate names, `regen` among them) restricts the live test to those
//! gates, so that a run cut short can be completed; unset, every gate runs.

use oxilean_syntax::grammar::embedded;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The rows of the embedded table, split at tabs.
fn rows() -> Vec<Vec<&'static str>> {
    embedded::DOORS
        .lines()
        .map(|line| line.split('\t').collect())
        .collect()
}

/// The counts of the shipped table, pinned: kind rows, attribute rows (all classes), R rows,
/// `R undecided` rows, R-if-simproc rows, N rows, registration rows, site rows.
const PINNED: [(&str, usize); 8] = [
    ("kind", 33),
    ("attr", 189),
    ("attr R", 128),
    ("attr R undecided", 45),
    ("attr R-if-simproc", 10),
    ("attr N", 51),
    ("reg", 123),
    ("site", 31),
];

/// The run times a site row may name (`doors.sites.tsv` legend of round six).
const SITE_TIMES: [&str; 9] = [
    "init",
    "parse",
    "import",
    "apply",
    "use",
    "print",
    "server",
    "verso-doc",
    "command",
];

fn counts() -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for row in rows() {
        *counts.entry(row[0].to_owned()).or_insert(0) += 1;
        if row[0] == "attr" {
            *counts.entry(format!("attr {}", row[2])).or_insert(0) += 1;
            if row[2] == "R" && row[3] == "undecided" {
                *counts.entry("attr R undecided".to_owned()).or_insert(0) += 1;
            }
        }
    }
    counts
}

#[test]
fn the_door_table_has_four_row_types_with_their_columns() {
    let rows = rows();
    assert!(!rows.is_empty(), "the table is empty");
    let lines: Vec<&str> = embedded::DOORS.lines().collect();
    let mut sorted = lines.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(
        lines, sorted,
        "the tool writes the rows sorted and without duplicates"
    );
    for row in &rows {
        assert!(row.iter().all(|c| !c.is_empty()), "empty column in {row:?}");
        match row[0] {
            "kind" => {
                assert_eq!(row[2], "C", "{row:?}");
                assert!(
                    row.len() == 4
                        || (row.len() == 5
                            && ["optconfig-native", "quot-parser-decl", "node"].contains(&row[4])),
                    "a kind row has 4 columns, or 5 with a condition: {row:?}"
                );
            }
            "attr" => {
                assert_eq!(row.len(), 4, "{row:?}");
                match row[2] {
                    "R" | "R-if-simproc" => {}
                    "N" => assert!(
                        row[3].starts_with("attrnot:") && row[3].len() > "attrnot:".len(),
                        "an N row has the single form attrnot:<source>: {row:?}"
                    ),
                    other => panic!("attribute class {other} in {row:?}"),
                }
                assert!(
                    !row[3].starts_with("data-fed:") && !row[3].starts_with("no-site-reachable:"),
                    "forms of earlier rounds no longer exist: {row:?}"
                );
            }
            "reg" => {
                assert_eq!(row.len(), 4, "{row:?}");
            }
            "site" => {
                assert_eq!(row.len(), 5, "{row:?}");
                assert_eq!(row[2], "R", "{row:?}");
                let by = row[3];
                assert!(
                    ["decl:", "attr:", "code:"]
                        .iter()
                        .any(|p| by.starts_with(p))
                        || by == "toolchain"
                        || by == "init",
                    "a site row names what feeds it: {row:?}"
                );
                assert!(
                    row[4].split(',').all(|t| SITE_TIMES.contains(&t)),
                    "the times of a site row: {row:?}"
                );
            }
            other => panic!("row type {other} in {row:?}"),
        }
    }
}

#[test]
fn the_door_table_counts_are_pinned() {
    let counts = counts();
    for (what, pinned) in PINNED {
        assert_eq!(counts.get(what).copied().unwrap_or(0), pinned, "{what}");
    }
    assert_eq!(rows().len(), 376, "rows");
}

#[test]
fn every_toolchain_attribute_is_in_exactly_one_row() {
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for row in rows().into_iter().filter(|r| r[0] == "attr") {
        *seen.entry(row[1]).or_insert(0) += 1;
    }
    let twice: Vec<_> = seen.iter().filter(|(_, n)| **n != 1).collect();
    assert!(
        twice.is_empty(),
        "attributes in more than one row: {twice:?}"
    );
    assert_eq!(seen.len(), 189, "distinct attributes");
    // since door round six an attribute is N only through a hand `attrnot` row; the former
    // `no-site-reachable` rows (cbv_eval, cbv_opaque) are attrnot rows now
    for attr in ["cbv_eval", "cbv_opaque"] {
        let row = row_of("attr", attr).unwrap_or_else(|| panic!("attr {attr}"));
        assert_eq!(row[2], "N", "{attr}");
        assert!(row[3].starts_with("attrnot:"), "{attr}: {row:?}");
    }
}

/// The row of `kind` / `attr` / `site` `name`, if any.
fn row_of(kind: &str, name: &str) -> Option<Vec<&'static str>> {
    rows().into_iter().find(|r| r[0] == kind && r[1] == name)
}

#[test]
fn the_door_table_has_the_expected_members() {
    for kind in [
        "Lean.Parser.Command.eval",
        "Lean.runCmd",
        "Lean.Parser.Command.guardCmd",
        "Lean.Parser.Tactic.nativeDecide",
        "Lean.Parser.Command.versoCommentBody",
    ] {
        let row = row_of("kind", kind).unwrap_or_else(|| panic!("kind {kind}"));
        assert_eq!(row.len(), 4, "{kind} is unconditional");
    }
    let decide = row_of("kind", "Lean.Parser.Tactic.decide").expect("kind decide");
    assert_eq!(decide.get(4).copied(), Some("optconfig-native"));
    let quot = row_of("kind", "Lean.Parser.Term.dynamicQuot").expect("kind dynamicQuot");
    assert_eq!(quot.get(3).copied(), Some("Lean.Parser.parserOfStackFn"));
    assert_eq!(quot.get(4).copied(), Some("quot-parser-decl"));
    // round six: these attributes write data only (read whole in Lean's source, checker C7-3)
    for attr in [
        "inherit_doc",
        "tactic_alt",
        "tactic_name",
        "tactic_tag",
        "pp_nodot",
        "defeq",
        "backward_defeq",
        "univ_out_params",
        "elab_without_expected_type",
        "incremental",
    ] {
        let row = row_of("attr", attr).unwrap_or_else(|| panic!("attr {attr}"));
        assert_eq!(row[2], "N", "{attr}");
        assert!(row[3].starts_with("attrnot:"), "{attr}: {row:?}");
    }
    // the renderers are the doors of a docstring (R rows), and attributes the table could not
    // decide stay R (the safe side)
    for (attr, site) in [
        (
            "doc_block_md",
            "_private.Lean.DocString.Markdown.0.Lean.Doc.blockRendererForUnsafe",
        ),
        (
            "doc_inline_md",
            "_private.Lean.DocString.Markdown.0.Lean.Doc.inlineRendererForUnsafe",
        ),
        ("code_action_provider", ""),
        ("builtin_doc", "undecided"),
        ("unification_hint", "undecided"),
    ] {
        let row = row_of("attr", attr).unwrap_or_else(|| panic!("attr {attr}"));
        assert_eq!(row[2], "R", "{attr}");
        if !site.is_empty() {
            assert_eq!(row[3], site, "{attr}");
        }
    }
    for (site, by, times) in [
        ("Lean.Parser.addBuiltinParser", "toolchain", "init,parse"),
        (
            "Lean.LibrarySuggestions.getSelectorImpl",
            "attr:library_suggestions",
            "use",
        ),
        (
            "Lean.ParserCompiler.registerParserCompiler",
            "attr:run_parser_attribute_hooks|run_builtin_parser_attribute_hooks",
            "apply",
        ),
        (
            "_private.Lean.DocString.Markdown.0.Lean.Doc.blockRendererForUnsafe",
            "attr:doc_block_md",
            "verso-doc,print",
        ),
    ] {
        let row = row_of("site", site).unwrap_or_else(|| panic!("site {site}"));
        assert_eq!((row[3], row[4]), (by, times), "{site}");
    }
    for attr in [
        "simprocAttr",
        "widget_module",
        "term_elab",
        "delab",
        "app_unexpander",
        "run_parser_attribute_hooks",
        "run_builtin_parser_attribute_hooks",
        "init",
        "macro",
        "tactic",
        "command_elab",
    ] {
        let row = row_of("attr", attr).unwrap_or_else(|| panic!("attr {attr}"));
        assert_eq!(row[2], "R", "{attr}");
    }
    for attr in ["simp", "seval"] {
        let row = row_of("attr", attr).unwrap_or_else(|| panic!("attr {attr}"));
        assert_eq!(row[2], "R-if-simproc", "{attr}");
    }
    for attr in [
        "inline",
        "reducible",
        "instance",
        "ext",
        "norm_cast",
        "coe",
        "implemented_by",
        "extern",
        "csimp",
    ] {
        let row = row_of("attr", attr).unwrap_or_else(|| panic!("attr {attr}"));
        assert_eq!(row[2], "N", "{attr}");
        assert!(row[3].starts_with("attrnot:"), "{attr}: {row:?}");
    }
    let deprecated = rows()
        .into_iter()
        .find(|r| r[0] == "site" && r[1].ends_with("evalReplacementUnsafe"))
        .expect("the deprecated_syntax site");
    assert_eq!(deprecated[3], "decl:deprecatedSyntax");
    assert_eq!(deprecated[4], "use,import");
    for by in [
        "decl:autoParam",
        "decl:parserDescr",
        "decl:simproc",
        "decl:show_panel_widgets",
    ] {
        assert!(
            rows().iter().any(|r| r[0] == "site" && r[3] == by),
            "site {by}"
        );
    }
    for (field, time) in [
        ("addImportedFn", "import"),
        ("addEntry", "import,open,apply"),
        ("erase", "erase"),
        ("add", "apply"),
    ] {
        assert!(
            rows()
                .iter()
                .any(|r| r[0] == "reg" && r[2] == field && r[3] == time),
            "reg field {field} {time}"
        );
    }
    // not doors in this table (no kind row): simp, omega, by, #check, #reduce, #synth
    for kind in [
        "Lean.Parser.Tactic.simp",
        "Lean.Parser.Tactic.omega",
        "Lean.Parser.Term.byTactic",
        "Lean.Parser.Command.check",
        "Lean.reduceCmd",
        "Lean.Parser.Command.synth",
    ] {
        assert!(row_of("kind", kind).is_none(), "{kind} has no kind row");
    }
}

/// SHA-256 of `data` (FIPS 180-4), for the check against `data/MANIFEST`.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut msg = data.to_vec();
    let bit_len = (data.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for (k, wi) in K.iter().zip(w.iter()) {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(*k)
                .wrapping_add(*wi);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v = [
                t1.wrapping_add(t2),
                v[0],
                v[1],
                v[2],
                v[3].wrapping_add(t1),
                v[4],
                v[5],
                v[6],
            ];
        }
        for (a, b) in h.iter_mut().zip(v) {
            *a = a.wrapping_add(b);
        }
    }
    h.iter().map(|x| format!("{x:08x}")).collect()
}

#[test]
fn the_door_table_is_the_manifests() {
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let sha = sha256_hex(embedded::DOORS.as_bytes());
    assert!(
        embedded::MANIFEST.contains(&format!("  {sha}  doors.tsv\n")),
        "the sha256 {sha} of data/doors.tsv is the one data/MANIFEST lists"
    );
    assert!(
        embedded::MANIFEST.contains(&format!("doors.tsv {sha} mode=bounded")),
        "data/MANIFEST names the registry search of the table (mode=bounded)"
    );
}

/// The dump tool's directory, relative to this crate.
fn tool_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tools/lean-grammar-dump")
}

/// Runs `bash <script> <args…>` with `OXILEAN_LEAN_LIMIT_MB = limit` and extra variables; a run
/// the guard refused (exit 75: the Lean lock was busy or the machine had no room) is repeated
/// after a pause, up to three hours (the Lean lock is shared with long jobs). Returns the exit
/// code.
fn guarded_run(script: &Path, args: &[&str], limit: &str, vars: &[(&str, &str)]) -> i32 {
    for _ in 0..540 {
        let mut cmd = Command::new("bash");
        cmd.arg(script)
            .args(args)
            .env("OXILEAN_LEAN_LIMIT_MB", limit);
        for (k, v) in vars {
            cmd.env(k, v);
        }
        let status = cmd
            .status()
            .unwrap_or_else(|e| panic!("{}: {e}", script.display()));
        match status.code() {
            Some(75) => std::thread::sleep(std::time::Duration::from_secs(20)),
            Some(code) => return code,
            None => panic!("{} was killed by a signal", script.display()),
        }
    }
    panic!(
        "{}: the guard refused for three hours (exit 75)",
        script.display()
    );
}

/// The planted change of a gate.
enum Plant {
    /// Drop every line of the hand file that starts with the prefix (at least one).
    Remove(&'static str, &'static str),
    /// Append a line to the hand file.
    Append(&'static str, &'static str),
    /// Append a second copy of the line that starts with the prefix (exactly one).
    Double(&'static str, &'static str),
    /// Set `DOORS_PLANT` to the value (the tool's own plant).
    Env(&'static str),
}

/// What a gate requires.
enum Want {
    /// Exit 4 and a report line that starts with the first text and contains the second.
    Error(&'static str, &'static str),
    /// Exit 0 or 4; the attribute's row is `R undecided`, never N; and, when given, a report
    /// line that starts with the text.
    Undecided(&'static str, Option<&'static str>),
    /// Exit 4 with an ERROR line, or exit 0 with no new N row and no lost non-N row.
    Feed,
}

/// The planted gates of the door rounds (`gates10/gates.v2.sh` of round six, part three).
const GATES: [(&str, Plant, Want); 15] = [
    (
        "seed",
        Plant::Remove("doors.seeds.tsv", "seed\tlean_eval_main\t"),
        Want::Error("EXTERN\tlean_eval_main\tUNLISTED", ""),
    ),
    (
        "registry",
        Plant::Remove("doors.seeds.tsv", "registry\tLean.Elab.Command.lintersRef\t"),
        Want::Error(
            "ERROR\tREGISTRY-UNDECIDED\tLean.Elab.Command.lintersRef\t",
            "",
        ),
    ),
    (
        "excuse",
        Plant::Remove("doors.sites.tsv", "excuse\tLean.Widget.getWidgets\t"),
        Want::Error("ERROR\tUNNAMED-SITE\tLean.Widget.getWidgets\t", ""),
    ),
    (
        "combfmt",
        Plant::Remove(
            "doors.sites.tsv",
            "rsite\tLean.ParserCompiler.CombinatorAttribute.runDeclFor\t",
        ),
        Want::Error(
            "ERROR\tRSITE-MISSING\tLean.ParserCompiler.CombinatorAttribute.runDeclFor\t",
            "",
        ),
    ),
    (
        "attredge",
        Plant::Remove("doors.sites.tsv", "attredge\tLean.registerBuiltinAttribute\t"),
        Want::Error(
            "ERROR\tATTR-PATH-REGISTRY-UNDECIDED\t",
            "Lean.registerBuiltinAttribute -> Lean.attributeMapRef",
        ),
    ),
    (
        "strlit",
        Plant::Remove("doors.sites.tsv", "strlit\tLean.Elab.Tactic.evalDecide\t"),
        Want::Error(
            "ERROR\tKIND-PART-UNREAD\tLean.Parser.Tactic.decide\tLean.Elab.Tactic.evalDecide\t",
            "",
        ),
    ),
    (
        "doorkind",
        Plant::Remove("doors.sites.tsv", "doorkind\tLean.Parser.Command.eval\n"),
        Want::Error(
            "ERROR\tDK-INCOMPLETE\tLean.Parser.Command.eval has a kind row but no doorkind row",
            "",
        ),
    ),
    (
        "stale",
        Plant::Append(
            "doors.sites.tsv",
            "strlit\tLean.Elab.Tactic.evalDecide\tnoSuchHit\tnotkind\tplanted\tplanted stale excuse",
        ),
        Want::Error(
            "ERROR\tSTALE strlit row Lean.Elab.Tactic.evalDecide|noSuchHit (planted) matches no hit",
            "",
        ),
    ),
    (
        "reg",
        Plant::Remove("doors.reg.tsv", "reg\tLean.Elab.Command.addLinter\trun\t"),
        Want::Error("ERROR\tREG-NO-HAND\t", "Lean.Elab.Command.addLinter"),
    ),
    (
        "selftest",
        Plant::Env("selftest-store"),
        Want::Error(
            "ERROR\tRUNGRAPH-SELFTEST\tstored value followed (initStore -> tStore)",
            "",
        ),
    ),
    (
        "condtime",
        Plant::Remove("doors.sites.tsv", "condtime\tquot-parser-decl\t"),
        Want::Error(
            "ERROR\tDK-INCOMPLETE\tLean.Parser.Tactic.declareSimpLikeTactic has a kind row",
            "",
        ),
    ),
    (
        "attrdup",
        Plant::Double("doors.sites.tsv", "attrnot\tdefeq\t"),
        Want::Error("ERROR\tATTR-ROW-COUNT\tdefeq\t2 hand rows", ""),
    ),
    (
        "attrnot",
        Plant::Remove("doors.sites.tsv", "attrnot\tpp_nodot\t"),
        Want::Undecided("pp_nodot", Some("ATTR-UNDECIDED-NO-REACH\tpp_nodot\t")),
    ),
    (
        "attrnot2",
        Plant::Remove("doors.sites.tsv", "attrnot\tinherit_doc\t"),
        Want::Undecided("inherit_doc", None),
    ),
    (
        "feed",
        Plant::Remove(
            "doors.sites.tsv",
            "feed\t_private.Lean.DocString.Markdown.0.Lean.Doc.blockRendererForUnsafe\t",
        ),
        Want::Feed,
    ),
];

/// The hand file `name` of the tool's `doors/` directory with the plant applied, written to
/// `dir`; `None` for an environment plant.
fn planted(dir: &Path, plant: &Plant) -> Option<(&'static str, PathBuf)> {
    let (name, text) = match plant {
        Plant::Remove(name, _) | Plant::Append(name, _) | Plant::Double(name, _) => {
            let path = tool_dir().join("doors").join(name);
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            (*name, text)
        }
        Plant::Env(_) => return None,
    };
    let lines: Vec<String> = text.lines().map(|l| format!("{l}\n")).collect();
    let out: Vec<String> = match plant {
        Plant::Remove(_, prefix) => {
            let kept: Vec<String> = lines
                .iter()
                .filter(|l| !l.starts_with(prefix))
                .cloned()
                .collect();
            assert!(
                kept.len() < lines.len(),
                "{name}: no line starts with {prefix:?}"
            );
            kept
        }
        Plant::Append(_, line) => {
            let mut all = lines.clone();
            all.push(format!("{line}\n"));
            all
        }
        Plant::Double(_, prefix) => {
            let hits: Vec<String> = lines
                .iter()
                .filter(|l| l.starts_with(prefix))
                .cloned()
                .collect();
            assert_eq!(hits.len(), 1, "{name}: lines starting with {prefix:?}");
            let mut all = lines.clone();
            all.extend(hits);
            all
        }
        Plant::Env(_) => unreachable!("handled above"),
    };
    let path = dir.join(name);
    std::fs::write(&path, out.concat()).unwrap_or_else(|e| panic!("{e}"));
    let var = match name {
        "doors.seeds.tsv" => "SEEDS",
        "doors.sites.tsv" => "SITES",
        _ => "REGS",
    };
    Some((var, path))
}

#[test]
#[ignore = "builds and runs tools/lean-grammar-dump against the pinned Lean (OXILEAN_LEAN_SYSROOT, OXILEAN_LEAN_GUARD)"]
fn doors_table_regenerates() {
    for var in ["OXILEAN_LEAN_SYSROOT", "OXILEAN_LEAN_GUARD"] {
        assert!(
            std::env::var_os(var).is_some(),
            "set {var} (see the module documentation)"
        );
    }
    let tool = tool_dir();
    let run_sh = tool.join("run.sh");
    let doors_sh = tool.join("doors").join("run-doors.sh");
    let only: Option<BTreeSet<String>> = std::env::var("OXILEAN_DOORS_GATES")
        .ok()
        .map(|v| v.split(',').map(|g| g.trim().to_owned()).collect());
    let wanted = |name: &str| only.as_ref().is_none_or(|set| set.contains(name));
    let work = std::env::temp_dir().join(format!("oxilean-doors-{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap_or_else(|e| panic!("{e}"));

    assert_eq!(
        guarded_run(&run_sh, &["build"], "7000", &[]),
        0,
        "the tool builds"
    );

    // the table regenerates byte for byte (run-doors.sh passes --reg-search bounded)
    if wanted("regen") {
        let out = work.join("run");
        let out_s = out.to_string_lossy().into_owned();
        let code = guarded_run(&doors_sh, &[&out_s], "6000", &[]);
        eprintln!("GATE regen rc={code}");
        assert_eq!(code, 0, "the run succeeds");
        let table =
            std::fs::read_to_string(out.join("doors.tsv")).unwrap_or_else(|e| panic!("{e}"));
        assert!(
            table == embedded::DOORS,
            "doors.tsv differs from data/doors.tsv"
        );
        let report =
            std::fs::read_to_string(out.join("doors.report.tsv")).unwrap_or_else(|e| panic!("{e}"));
        let counts = report.lines().next().unwrap_or_default();
        assert!(
            counts.starts_with("COUNTS\t"),
            "the report starts with its counts"
        );
        let field = |k: &str| {
            counts
                .split('\t')
                .find_map(|f| f.strip_prefix(&format!("{k}=")))
                .unwrap_or_else(|| panic!("{k} in COUNTS"))
                .to_owned()
        };
        assert_eq!(
            field("attrs"),
            "189",
            "every attribute the tool walked has its row"
        );
        assert_eq!(field("unclassified"), "0");
        assert_eq!(field("reg_search"), "bounded");
        for premise in ["REG-BOUND", "BOUNDS", "RSITE"] {
            assert!(
                report
                    .lines()
                    .any(|l| l.starts_with(&format!("PREMISE\t{premise}\t"))),
                "the report has PREMISE {premise}"
            );
        }
    }

    // the planted gates: all run, each outcome printed, then asserted together
    let mut failed = Vec::new();
    for (name, plant, want) in GATES.iter().filter(|(name, _, _)| wanted(name)) {
        let dir = work.join(format!("planted-{name}"));
        std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("{e}"));
        let out = dir.join("out");
        let out_s = out.to_string_lossy().into_owned();
        let mut vars: Vec<(&str, String)> = Vec::new();
        match planted(&dir, plant) {
            Some((var, path)) => vars.push((var, path.to_string_lossy().into_owned())),
            None => {
                if let Plant::Env(value) = plant {
                    vars.push(("DOORS_PLANT", (*value).to_owned()));
                }
            }
        }
        let vars_ref: Vec<(&str, &str)> = vars.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let code = guarded_run(&doors_sh, &[&out_s], "6000", &vars_ref);
        let report = std::fs::read_to_string(out.join("doors.report.tsv")).unwrap_or_default();
        let planted_table = std::fs::read_to_string(out.join("doors.tsv")).unwrap_or_default();
        let (ok, what) = match want {
            Want::Error(start, contains) => {
                let line = report
                    .lines()
                    .find(|l| l.starts_with(start) && l.contains(contains));
                (
                    code == 4 && line.is_some(),
                    format!(
                        "line={}",
                        line.map_or("none".to_owned(), |l| l.chars().take(160).collect())
                    ),
                )
            }
            Want::Undecided(attr, line) => {
                let undecided = planted_table
                    .lines()
                    .any(|l| l == format!("attr\t{attr}\tR\tundecided"));
                let n = planted_table
                    .lines()
                    .any(|l| l.starts_with(&format!("attr\t{attr}\tN\t")));
                let has_line = line.is_none_or(|w| report.lines().any(|l| l.starts_with(w)));
                (
                    (code == 0 || code == 4) && undecided && !n && has_line,
                    format!("undecided={undecided} N={n} line={has_line}"),
                )
            }
            Want::Feed => {
                let shipped: BTreeSet<&str> = embedded::DOORS.lines().collect();
                let now: BTreeSet<&str> = planted_table.lines().collect();
                let is_n = |l: &&&str| l.starts_with("attr\t") && l.split('\t').nth(2) == Some("N");
                let new_n = now.difference(&shipped).filter(is_n).count();
                let lost = shipped.difference(&now).filter(|l| !is_n(l)).count();
                let error = report.lines().any(|l| l.starts_with("ERROR\t"));
                (
                    (code == 4 && error) || (code == 0 && new_n == 0 && lost == 0),
                    format!("error_line={error} new_N_rows={new_n} lost_non_N_rows={lost}"),
                )
            }
        };
        eprintln!(
            "GATE {name} rc={code} {what} {}",
            if ok { "PASS" } else { "FAIL" }
        );
        if !ok {
            failed.push(*name);
        }
    }
    assert!(failed.is_empty(), "planted gates that failed: {failed:?}");
    let _ = std::fs::remove_dir_all(&work);
}
