//! **The planted faults of the native family `verso_quot`** (gate G-ORC of the W10 native design:
//! "vquot: `metadataContentsLit` without `%%%` in the token table", and at least one per native;
//! decision N2.6). Feature `instrument-faults`.
//!
//! Each fault is an `EngineFault::Native { family: "verso_quot", fault }` id of
//! `oxilean_syntax::native::verso_quot` (the table in its module documentation). For each, the
//! cases it must break and the cases it may break were written before its first run
//! (2026-12-08, progress log of w10-q1), from real Lean's answers and the case expressions, not
//! from the code under test:
//!
//! * **must break**: named witnesses whose answer of real Lean depends on exactly what the fault
//!   changes (for example `aq1-ba-plus`, `"+ a"` read by `bulletAtom`: Lean's answer is `ok` at 2,
//!   and with `+` refused it cannot be);
//! * **may break**: the cases whose expression names the native or a grammar constant that
//!   applies it; a case outside that set that the fault changes would show that the native is
//!   reached from somewhere its Lean source does not reach it.
//!
//! The 5 cases of AQ1 whose expression writes `\r` differed without any fault in step Q1 (the
//! shared case reader's escape, then not Lean's) and were left out of both sides; since the merge
//! (the reader has Lean's escape) they are ordinary cases on both sides.

mod common;
#[path = "engine/mod.rs"]
mod engine;
#[path = "grammar/mod.rs"]
mod grammar;
#[path = "native/harness/mod.rs"]
mod harness;

use harness::cases::{read_dir, OUT_FILE};
use harness::oracle::{parse_answers, replay, Outcome};
use oxilean_syntax::engine::faults::{with_fault, EngineFault};
use oxilean_syntax::native::verso_quot as vq;
use oxilean_syntax::native::verso_quot::{
    FAMILY_NAME, FAULT_ATOM_OF_POS, FAULT_BULLET_NO_PLUS, FAULT_CHAR_RUN_ONE,
    FAULT_DESC_NOT_ATOMIC, FAULT_INLINE_CODE_NO_ANTIQUOT, FAULT_MDL_CLOSER_LENGTH,
    FAULT_NO_PERCENTS, FAULT_NUMBER_NO_PAREN, FAULT_ON_FIRST_USE_ATOMIC,
};
use std::collections::BTreeSet;

/// The private prefix of the family's natives.
const P: &str = "_private.Lean.DocString.Syntax.0.Lean.Doc.Parser.";

/// The ids of the cases of `verso_quot/AQ1` whose line differs from real Lean's (no case is
/// unported; the cases at the engine's depth limit are not counted).
fn different() -> BTreeSet<String> {
    let dir = common::fixtures_dir()
        .join("native")
        .join("verso_quot")
        .join("AQ1");
    let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
    let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
    let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
    let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
    let mut out = BTreeSet::new();
    for (case, outcome) in &results {
        match outcome {
            Outcome::Identical => {}
            // The 4 cases at the engine's depth limit (`AQ1_DEPTH_GAPS` of
            // `tests/native_verso_quot.rs`) stay there under every fault of the family.
            Outcome::Gap(..) => {}
            Outcome::Different(..) => {
                out.insert(case.id.clone());
            }
            other => panic!("{}: {other:?}", case.id),
        }
    }
    out
}

/// The ids of the cases whose expression contains one of `names`.
fn naming(names: &[String]) -> BTreeSet<String> {
    let dir = common::fixtures_dir()
        .join("native")
        .join("verso_quot")
        .join("AQ1");
    let text = std::fs::read_to_string(dir.join("cases.tsv")).unwrap_or_else(|e| panic!("{e}"));
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            let (id, expr) = (cells.first()?, cells.get(2)?);
            let hit = names.iter().any(|n| expr.contains(n.as_str()));
            hit.then(|| (*id).to_owned())
        })
        .collect()
}

/// The private natives `names` with their prefix.
fn private(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| format!("{P}{n}")).collect()
}

/// The public grammar constants `names` (`Lean.Doc.Parser.<name>`).
fn public(names: &[&str]) -> Vec<String> {
    names
        .iter()
        .map(|n| format!("Lean.Doc.Parser.{n}"))
        .collect()
}

/// Switches `fault` on, replays, and checks `must ⊆ broken ⊆ may`.
fn check(fault: &'static str, must: &[&str], may: &BTreeSet<String>) {
    assert_eq!(different(), BTreeSet::new(), "fault off");
    let broken = with_fault(
        EngineFault::Native {
            family: FAMILY_NAME,
            fault,
        },
        different,
    );
    eprintln!("verso_quot/{fault}: {} cases differ", broken.len());
    let must: BTreeSet<String> = must.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(
        must.difference(&broken).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{fault}: expected but not broken"
    );
    assert_eq!(
        broken.difference(may).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{fault}: broken outside the cases that reach the native"
    );
}

/// N7's fault for the family: `%%%` not in the token table. `x := 1 %%%` stops after `1 ` in
/// Lean (the `%%%` token ends the term); without the token, `%` is read as the modulo operator.
#[test]
fn no_percents() {
    let may = naming(&private(&["metadataContentsLit"]));
    check(
        FAULT_NO_PERCENTS,
        &[
            "aq1-mc-percent3-after-value",
            "aq1-mc-percent3-then-text",
            "aq1-mc-token-table-after",
        ],
        &may,
    );
}

/// `atomOf` reporting where the scan stopped: `"$$"` on `"$x"` fails at the second character,
/// Lean reports position 0.
#[test]
fn atom_of_error_pos() {
    let mut names = private(&["atomOf", "descItemMarker"]);
    names.extend(public(&["inlineMathMarker", "displayMathMarker"]));
    check(
        FAULT_ATOM_OF_POS,
        &["aq1-ao-dd-mismatch-second", "aq1-ao-ddd-mismatch-third"],
        &naming(&names),
    );
}

/// `charRun` reading one character: `######` is one atom of six in Lean.
#[test]
fn char_run_one() {
    let mut names = private(&["charRun", "inlineCode", "matchingDelimiterLengths"]);
    names.extend(public(&[
        "headerMarker",
        "emphDelimiter",
        "boldDelimiter",
        "codeDelimiter",
        "codeBlockFence",
        "directiveDelimiter",
    ]));
    check(
        FAULT_CHAR_RUN_ONE,
        &["aq1-cr-hash-many", "aq1-cr-hash-start1"],
        &naming(&names),
    );
}

/// `bulletAtom` refusing `+`.
#[test]
fn bullet_no_plus() {
    let mut names = private(&["bulletAtom", "unorderedListMarker"]);
    names.extend(public(&["listMarker"]));
    check(
        FAULT_BULLET_NO_PLUS,
        &["aq1-ba-plus", "aq1-ba-plus-plus"],
        &naming(&names),
    );
}

/// `numberAtom` refusing `)`.
#[test]
fn number_no_paren() {
    let mut names = private(&["numberAtom", "orderedListMarker"]);
    names.extend(public(&["listMarker"]));
    check(
        FAULT_NUMBER_NO_PAREN,
        &["aq1-na-paren", "aq1-na-leading-zeros"],
        &naming(&names),
    );
}

/// `descItemMarker` without `atomic`: `::` fails at position 0 in Lean (atomic resets it).
#[test]
fn desc_not_atomic() {
    check(
        FAULT_DESC_NOT_ATOMIC,
        &["aq1-dm-double", "aq1-dm-double-ws"],
        &naming(&private(&["descItemMarker"])),
    );
}

/// `matchingDelimiterLengths` writing the closer's length: Lean writes the opener's twice.
#[test]
fn mdl_closer_length() {
    check(
        FAULT_MDL_CLOSER_LENGTH,
        &["aq1-mdl-closer-longer", "aq1-mdl-closer-shorter"],
        &naming(&private(&["matchingDelimiterLengths", "inlineCode"])),
    );
}

/// `inlineCode` without its antiquotation: `$x:code` is the node's own antiquotation in Lean.
#[test]
fn inline_code_no_antiquot() {
    check(
        FAULT_INLINE_CODE_NO_ANTIQUOT,
        &["aq1-ic-aq-whole", "aq1-ic-aq-whole-nested"],
        &naming(&private(&["inlineCode"])),
    );
}

/// `onFirstUse` wrapping its parser in `atomic`: `Arg.named` on `"(x := 1"` fails at 7 in Lean.
#[test]
fn on_first_use_atomic() {
    let mut names = public(&[""]);
    names.extend(private(&["unorderedListMarker", "orderedListMarker"]));
    check(
        FAULT_ON_FIRST_USE_ATOMIC,
        &["aq1-d-Arg.named-p-no-close", "aq1-d-Arg.named-p-bad-value"],
        &naming(&names),
    );
}

// ---------------------------------------------------------------------------------------------
// Step Q2: the faults of the Quot natives (one per native at least). Expectations written before
// the first run (2026-12-08 13:28, progress log of w10-q2), from real Lean's answers in AQ2's
// `cases.out` and the case expressions:
//
// * every `<x>-no-antiquot` fault drops the antiquotation of the native `<x>`
//   (`nodeWithAntiquot`'s, or `inline`/`block`'s `withAntiquotFn`): the cases `aq2-gaq-<x>-q0-own`
//   and `-q1-own` (`$x:<name>`, real Lean `ok`: the node's own antiquotation) must break, and for
//   `inline`/`block` also `-q0-plain`/`-q1-plain` (`$x`, anonymous, real Lean `ok`);
// * may break: for a native of the inline block, the AQ2 cases that name any constant reaching
//   `inlineQuot` (every `Inline.*`, `inline`, every `Block.*`, `block`, `ListItem.item`,
//   `DescItem.item`, `document`); for a native of the block block, the same without the
//   `Inline.*` constants and `inline` (no inline function reaches a block function); no case of
//   AQ1 (its README: no AQ1 case reaches lines 634-1000).
// ---------------------------------------------------------------------------------------------

/// The ids of the cases of the steps `steps` whose line differs from real Lean's (gaps are not
/// counted).
fn different_in(steps: &[&str]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for step in steps {
        let dir = common::fixtures_dir()
            .join("native")
            .join("verso_quot")
            .join(step);
        let cases = read_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
        let text = std::fs::read_to_string(dir.join(OUT_FILE)).unwrap_or_else(|e| panic!("{e}"));
        let answers = parse_answers(&text).unwrap_or_else(|e| panic!("{e}"));
        let results = replay(&cases, &answers, None).unwrap_or_else(|e| panic!("{e}"));
        for (case, outcome) in &results {
            match outcome {
                Outcome::Identical | Outcome::Gap(..) => {}
                Outcome::Different(..) => {
                    out.insert(case.id.clone());
                }
                other => panic!("{}: {other:?}", case.id),
            }
        }
    }
    out
}

/// The ids of the AQ2 cases whose expression names one of `names` (as a whole constant: the
/// name followed by a character that cannot continue it).
fn naming_aq2(names: &[&str]) -> BTreeSet<String> {
    let dir = common::fixtures_dir()
        .join("native")
        .join("verso_quot")
        .join("AQ2");
    let text = std::fs::read_to_string(dir.join("cases.tsv")).unwrap_or_else(|e| panic!("{e}"));
    let continues = |c: char| c.is_alphanumeric() || c == '_' || c == '.' || c == '\'';
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('\t').collect();
            let (id, expr) = (cells.first()?, cells.get(2)?);
            let hit = names.iter().any(|n| {
                expr.match_indices(n)
                    .any(|(i, _)| !expr[i + n.len()..].starts_with(continues))
            });
            hit.then(|| (*id).to_owned())
        })
        .collect()
}

/// The block-level constants (reach `blockQuot`, and through `para` and the others `inlineQuot`).
const BLOCK_LEVEL: &[&str] = &[
    "Lean.Doc.Parser.Block.para",
    "Lean.Doc.Parser.Block.ul",
    "Lean.Doc.Parser.Block.ol",
    "Lean.Doc.Parser.Block.dl",
    "Lean.Doc.Parser.Block.blockquote",
    "Lean.Doc.Parser.Block.codeblock",
    "Lean.Doc.Parser.Block.directive",
    "Lean.Doc.Parser.Block.header",
    "Lean.Doc.Parser.Block.link_ref",
    "Lean.Doc.Parser.Block.footnote_ref",
    "Lean.Doc.Parser.Block.metadata_block",
    "Lean.Doc.Parser.Block.command",
    "Lean.Doc.Parser.ListItem.item",
    "Lean.Doc.Parser.DescItem.item",
    "Lean.Doc.Parser.block",
    "Lean.Doc.Parser.document",
];

/// The inline-level constants.
const INLINE_LEVEL: &[&str] = &[
    "Lean.Doc.Parser.Inline.text",
    "Lean.Doc.Parser.Inline.emph",
    "Lean.Doc.Parser.Inline.bold",
    "Lean.Doc.Parser.Inline.code",
    "Lean.Doc.Parser.Inline.display_math",
    "Lean.Doc.Parser.Inline.inline_math",
    "Lean.Doc.Parser.Inline.link",
    "Lean.Doc.Parser.Inline.image",
    "Lean.Doc.Parser.Inline.footnote",
    "Lean.Doc.Parser.Inline.linebreak",
    "Lean.Doc.Parser.Inline.role",
    "Lean.Doc.Parser.inline",
];

/// Switches the Q2 `fault` on, replays AQ1 and AQ2, and checks `must ⊆ broken ⊆ may`.
fn check_q2(fault: &'static str, must: &[String], may: &BTreeSet<String>) {
    assert_eq!(different_in(&["AQ1", "AQ2"]), BTreeSet::new(), "fault off");
    let broken = with_fault(
        EngineFault::Native {
            family: FAMILY_NAME,
            fault,
        },
        || different_in(&["AQ1", "AQ2"]),
    );
    eprintln!("verso_quot/{fault}: {} cases differ", broken.len());
    let must: BTreeSet<String> = must.iter().cloned().collect();
    assert_eq!(
        must.difference(&broken).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{fault}: expected but not broken"
    );
    assert_eq!(
        broken.difference(may).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "{fault}: broken outside the cases that reach the native"
    );
}

/// The witnesses of a no-antiquot fault of the native whose AQ2 case stem is `stem`.
fn own(stem: &str) -> Vec<String> {
    vec![
        format!("aq2-gaq-{stem}-q0-own"),
        format!("aq2-gaq-{stem}-q1-own"),
    ]
}

/// `may` for a native of the inline block.
fn may_inline() -> BTreeSet<String> {
    let mut names: Vec<&str> = INLINE_LEVEL.to_vec();
    names.extend_from_slice(BLOCK_LEVEL);
    naming_aq2(&names)
}

/// `may` for a native of the block block.
fn may_block() -> BTreeSet<String> {
    naming_aq2(BLOCK_LEVEL)
}

/// The no-antiquot faults of the inline natives, each with its case stem.
#[test]
fn inline_natives_without_their_antiquotation() {
    let may = may_inline();
    for (fault, stem) in [
        (vq::FAULT_TEXT_NO_ANTIQUOT, "text"),
        (vq::FAULT_EMPH_NO_ANTIQUOT, "emph"),
        (vq::FAULT_BOLD_NO_ANTIQUOT, "bold"),
        (vq::FAULT_DISPLAY_MATH_NO_ANTIQUOT, "display_math"),
        (vq::FAULT_INLINE_MATH_NO_ANTIQUOT, "inline_math"),
        (vq::FAULT_LINK_NO_ANTIQUOT, "link"),
        (vq::FAULT_IMAGE_NO_ANTIQUOT, "image"),
        (vq::FAULT_FOOTNOTE_NO_ANTIQUOT, "footnote"),
        (vq::FAULT_LINEBREAK_NO_ANTIQUOT, "linebreak"),
        (vq::FAULT_ROLE_NO_ANTIQUOT, "role"),
    ] {
        check_q2(fault, &own(stem), &may);
    }
}

/// `inline` without its antiquotation: `$x` and `$x:inline` are `ok` in Lean.
#[test]
fn inline_without_its_antiquotation() {
    let mut must = own("inline");
    must.push("aq2-gaq-inline-q0-plain".to_owned());
    must.push("aq2-gaq-inline-q1-plain".to_owned());
    check_q2(vq::FAULT_INLINE_NO_ANTIQUOT, &must, &may_inline());
}

/// `mathQuot` without `atomic` around `displayMathQuot`: after `$$` the code fails; Lean resets
/// to the start and reports the inline math's error at 1.
#[test]
fn math_not_atomic() {
    check_q2(
        vq::FAULT_MATH_NOT_ATOMIC,
        &[
            "aq2-mth-display-late-1".to_owned(),
            "aq2-mth-display-late-5".to_owned(),
        ],
        &may_inline(),
    );
}

/// The no-antiquot faults of the block natives, each with its case stem.
#[test]
fn block_natives_without_their_antiquotation() {
    let may = may_block();
    for (fault, stem) in [
        (vq::FAULT_PARA_NO_ANTIQUOT, "para"),
        (vq::FAULT_LIST_ITEM_NO_ANTIQUOT, "listitem"),
        (vq::FAULT_DESC_ITEM_NO_ANTIQUOT, "descitem"),
        (vq::FAULT_UL_NO_ANTIQUOT, "ul"),
        (vq::FAULT_OL_NO_ANTIQUOT, "ol"),
        (vq::FAULT_DL_NO_ANTIQUOT, "dl"),
        (vq::FAULT_BLOCKQUOTE_NO_ANTIQUOT, "blockquote"),
        (vq::FAULT_CODEBLOCK_NO_ANTIQUOT, "codeblock"),
        (vq::FAULT_DIRECTIVE_NO_ANTIQUOT, "directive"),
        (vq::FAULT_HEADER_NO_ANTIQUOT, "header"),
        (vq::FAULT_LINK_REF_NO_ANTIQUOT, "link_ref"),
        (vq::FAULT_FOOTNOTE_REF_NO_ANTIQUOT, "footnote_ref"),
        (vq::FAULT_METADATA_BLOCK_NO_ANTIQUOT, "metadata_block"),
        (vq::FAULT_COMMAND_NO_ANTIQUOT, "command"),
    ] {
        check_q2(fault, &own(stem), &may);
    }
}

/// `block` without its antiquotation: `$x` and `$x:block` are `ok` in Lean.
#[test]
fn block_without_its_antiquotation() {
    let mut must = own("block");
    must.push("aq2-gaq-block-q0-plain".to_owned());
    must.push("aq2-gaq-block-q1-plain".to_owned());
    check_q2(vq::FAULT_BLOCK_NO_ANTIQUOT, &must, &may_block());
}
