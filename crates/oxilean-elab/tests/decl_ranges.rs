//! GK-B05: every declaration's byte range equals real Lean's.
//!
//! For every declaration record of every step fixture (`tests/fixtures/steps/`), the OxiLean
//! command of the same name (Lean's full name, or its last components as written inside a
//! `namespace`; for an `example` or an anonymous `instance`, the nameless command starting at
//! Lean's start byte) must have Lean's byte range `[start, end)`: the end is the end of the
//! command's last token, never the start of the next command. Declarations the present parser
//! does not read as a command (or reads with another extent because of a parse error inside
//! it) are pinned by fixture and name in [`NOT_PARSED_ALIKE`] with the reason; the pin fails
//! when it grows or when a pinned declaration starts to match (then it must be removed).

mod data_gate;
#[path = "step_oracle/records.rs"]
#[allow(dead_code)]
mod records;

use oxilean_elab::frontend::{elaborate_source, environment, EnvSetup, FileElab, FrontendOptions};
use records::LeanDecl;
use std::collections::BTreeSet;

/// `(fixture, declaration label, reason)` of the declarations whose OxiLean extent differs
/// from Lean's for a reason outside the range computation (a parse gap of the present parser,
/// to be replaced by the engine port).
const LEAN_STOPS: &str = "Lean stops the command at a parse error inside it (a Mathlib or unknown tactic name, tactic `show … by`, a tab, an identifier Lean rejects); the present parser reads on";
const LEAN_CONTINUES: &str = "Lean's grammar continues the declaration with a token the present parser does not read there (`$`, `|>.`, `termination_by`): the command is a parse error and is not elaborated (round 3, R3-P2)";
const EQUATIONS: &str = "equation-style definition `| pat => …`: not read by the present parser (deferred: engine port)";
const CDOT_FUNCTION: &str =
    "`(· + 1)` function shorthand: not read by the present parser (deferred: engine port)";
const STRUCTURE_INSTANCE: &str = "structure instance `{ x := … }` or its surroundings lost by parse-error recovery (deferred: engine port)";
const WHERE_CLAUSE: &str = "`where` clause: not read by the present parser (deferred: engine port)";
const STRING_INTERPOLATION: &str =
    "`s!` interpolation: not read by the present parser (deferred: engine port)";
const SUBTYPE: &str = "subtype `{ x : α // p }`: not read by the present parser, the parse error drops the command (deferred: engine port)";
const PARTIAL_COMMAND: &str = "Lean keeps a partial command after a lexical or syntax error at its end; the present parser drops it";

const NOT_PARSED_ALIKE: &[(&str, &str, &str)] = &[
    ("r3_cut_declarations", "r3", LEAN_CONTINUES),
    ("r3_cut_declarations", "r4", LEAN_CONTINUES),
    ("r3_cut_declarations", "r5", WHERE_CLAUSE),
    ("r3_cut_declarations", "r6", LEAN_CONTINUES),
    ("r3_local_layout", "s1", PARTIAL_COMMAND),
    ("r3_unclosed_bracket", "a", PARTIAL_COMMAND),
    ("r3_unclosed_bracket", "c", PARTIAL_COMMAND),
    ("r3_error_position", "nums", PARTIAL_COMMAND),
    ("r3_error_position", "empty_body", PARTIAL_COMMAND),
    ("r3_error_position", "no_body", PARTIAL_COMMAND),
    ("r3_error_position", "anon", PARTIAL_COMMAND),
    ("r3_error_position", "commented", PARTIAL_COMMAND),
    ("r3_error_position", "U.broken_ns", PARTIAL_COMMAND),
    ("r3_error_position", "at_eof", PARTIAL_COMMAND),
    ("r3_scope_errors", "Geo.nums", PARTIAL_COMMAND),
    ("gk01_legacy", "k_absurd", LEAN_STOPS),
    ("gk01_legacy", "k_trans", LEAN_STOPS),
    ("v07_unknown_unsolved", "unknown_name", LEAN_STOPS),
    ("v13_unicode_text", "after_tab", LEAN_STOPS),
    ("v13_unicode_text", "cafe", LEAN_STOPS),
    ("v13_unicode_text", "[anonymous]", LEAN_STOPS),
    ("gk04_syntax", "s06", EQUATIONS),
    ("s02_term_match_calc", "pred_le_match", EQUATIONS),
    ("s15_defs_match", "fib", EQUATIONS),
    ("s15_defs_match", "sumList", EQUATIONS),
    ("s15_defs_match", "headOr", EQUATIONS),
    ("s16_structures", "Color.next", EQUATIONS),
    ("v11_term_functional", "isZero", EQUATIONS),
    ("v11_term_functional", "len", EQUATIONS),
    ("r3_scope_errors", "Geo.dbl", EQUATIONS),
    ("r3_scope_errors", "Geo.pick", EQUATIONS),
    ("r3e_d6_classes", "Tone.swap", EQUATIONS),
    // The class fixtures of round 3's second elaborator fixer (`r3f_*`) were written as natural
    // Lean around structures, namespaces and sections; their equation-style definitions are
    // the same deferred parser gap.
    ("r3f_indexed_self", "Vec.head", EQUATIONS),
    ("r3f_inductive_plain", "Color.next", EQUATIONS),
    ("r3f_namespace_gap", "N.bad", EQUATIONS),
    ("r3f_scopes_parse_error", "broken", EQUATIONS),
    ("r3f_struct_namespace", "Geo.Vec2.zeroX", EQUATIONS),
    ("s13_do_io", "main", STRING_INTERPOLATION),
    ("s14_do_state", "tick", CDOT_FUNCTION),
    ("s14_do_state", "labelled", STRING_INTERPOLATION),
    ("v12_do_code", "loopWhile", STRING_INTERPOLATION),
    ("v12_do_code", "unlessDemo", STRING_INTERPOLATION),
    ("v12_do_code", "stateDo", CDOT_FUNCTION),
    ("v12_do_code", "main", STRING_INTERPOLATION),
    ("s16_structures", "Point.origin", STRUCTURE_INSTANCE),
    ("s18_term_forms", "swapPair", STRUCTURE_INSTANCE),
    ("v11_term_functional", "swapPair", STRUCTURE_INSTANCE),
    ("s18_term_forms", "sumSquares", WHERE_CLAUSE),
    ("v11_term_functional", "area", WHERE_CLAUSE),
    ("s15_defs_match", "describe", STRING_INTERPOLATION),
    ("v08_parse_errors", "oops", PARTIAL_COMMAND),
    ("v10_unterminated_string", "greeting", PARTIAL_COMMAND),
    // The literal errors of round 3 (S2-03, `r3h_lit_*`): Lean keeps the command up to the
    // literal; OxiLean's error stands at Lean's place and the commands after it are read.
    ("r3h_lit_string", "msg", PARTIAL_COMMAND),
    ("r3h_lit_string", "[anonymous]", PARTIAL_COMMAND),
    ("r3h_lit_string", "c", PARTIAL_COMMAND),
    ("r3h_lit_escape", "s", PARTIAL_COMMAND),
    ("r3h_lit_raw", "r", PARTIAL_COMMAND),
    ("r3h_lit_tactic", "t_str", PARTIAL_COMMAND),
    ("r3h_lit_multiline", "s3", PARTIAL_COMMAND),
    ("r3h_lit_interp_eof", "greet", PARTIAL_COMMAND),
    ("r3h_lit_char_eof", "c3", PARTIAL_COMMAND),
    ("r3h_do_layout", "interp", STRING_INTERPOLATION),
    ("r3i_pairs", "sub_anon", SUBTYPE),
];

fn elaborate(src: &str) -> FileElab {
    let (mut env, _) = environment(EnvSetup::Prelude);
    elaborate_source(src, &mut env, &FrontendOptions::default())
}

fn label(d: &LeanDecl) -> String {
    d.name
        .clone()
        .unwrap_or_else(|| format!("<anonymous cmd {}>", d.cmd))
}

/// The OxiLean declaration that stands for Lean's `lean`, by name.
fn find<'a>(file: &'a FileElab, lean: &LeanDecl) -> Option<&'a oxilean_elab::frontend::DeclElab> {
    match &lean.name {
        Some(full) => file
            .decls
            .iter()
            .filter(|d| {
                // Lean's record prints the name with `Name.toString` (`«my weird name»`).
                d.name
                    .as_deref()
                    .map(oxilean_parse::lean_name::to_lean_string)
                    .is_some_and(|n| *full == n || full.ends_with(&format!(".{n}")))
            })
            .min_by_key(|d| d.bytes.start.abs_diff(lean.bytes.0)),
        None => file.decls.iter().find(|d| {
            (d.name.is_none() || d.kind == oxilean_elab::frontend::CommandKind::Example)
                && d.bytes.start == lean.bytes.0
        }),
    }
}

/// Every declaration that differs: `(fixture, label, detail)`.
fn differing() -> (usize, Vec<(String, String, String)>) {
    let mut compared = 0;
    let mut out = Vec::new();
    for name in records::fixture_names() {
        let recs = records::load(&name);
        let file = elaborate(&records::source(&name));
        for lean in &recs.decls {
            match find(&file, lean) {
                Some(d) if (d.bytes.start, d.bytes.end) == lean.bytes => compared += 1,
                Some(d) => out.push((
                    name.clone(),
                    label(lean),
                    format!(
                        "bytes {}..{}, Lean {}..{}",
                        d.bytes.start, d.bytes.end, lean.bytes.0, lean.bytes.1
                    ),
                )),
                None => out.push((name.clone(), label(lean), "no command".to_string())),
            }
        }
    }
    (compared, out)
}

#[test]
fn declaration_ranges_equal_lean() {
    if crate::data_gate::absent() {
        return;
    }
    let (compared, diffs) = differing();
    let pinned: BTreeSet<(String, String)> = NOT_PARSED_ALIKE
        .iter()
        .map(|(f, d, _)| (f.to_string(), d.to_string()))
        .collect();
    let found: BTreeSet<(String, String)> = diffs
        .iter()
        .map(|(f, d, _)| (f.clone(), d.clone()))
        .collect();
    let unexpected: Vec<_> = diffs
        .iter()
        .filter(|(f, d, _)| !pinned.contains(&(f.clone(), d.clone())))
        .collect();
    let stale: Vec<_> = pinned.difference(&found).collect();
    assert!(
        unexpected.is_empty() && stale.is_empty(),
        "{} declarations equal Lean's range; differing and not pinned: {unexpected:#?}; pinned but now equal: {stale:#?}",
        compared
    );
    assert!(compared > 100, "only {compared} declarations compared");
}
