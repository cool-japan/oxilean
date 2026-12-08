//! **Edge oracles of the engine** (adopted from the W9 verification, verifier 1 `w9c-real`, by
//! the gatekeeper's fix GK-6a): the verifier's own cases,
//! written after counting the builders' lines per primitive (`tests/engine/cases.rs`,
//! `tests/engine/quot.rs`): literals at their edges, the token reader's whitespace and comments,
//! identifiers, the position checks, forbidden tokens, quotation depth, precedence contexts and
//! whole categories at several precedences. The machinery is the builders' (`tests/engine/`):
//! the program is generated from the cases with `engine::lean`, run once through
//! `lean-guarded.sh` (`LEAN_BACKTRACE=0`, both streams), stored as
//! `tests/fixtures/w9c/oracle.out`, and every case is replayed with `engine::oracle::run_case`.
//!
//! The cases expected to reach a named gap were listed before the first run ([`GAP_CASES`]).
//!
//! * `w9c_program_is_current`: the stored program is what the cases generate.
//! * `w9c_oracles_agree`: every case gives Lean's line, except the listed gap cases.
//! * `w9c_program_writes` (ignored; `OXILEAN_SYNTAX_OUT`): writes the program there.
//! * `w9c_oracle_regenerates` (`OXILEAN_LEAN_BIN`; skipped without it): real Lean prints the
//!   stored output again (run with `--test-threads=1`, like every regeneration test).

mod common;
#[path = "engine/mod.rs"]
mod engine;

use engine::cases::{at, case, ctx, Case, Ctx};
use engine::lean::{case_line, PRELUDE, PRELUDE_3D};
use engine::oracle::{decode_line, run_case, state_line};
use std::collections::BTreeMap;

const PROGRAM: &str = include_str!("fixtures/w9c/oracle.lean");
const OUT: &str = include_str!("fixtures/w9c/oracle.out");

/// Written before the first run: the inputs that reach a named gap. Until the merge of the
/// family `interp` (W10, 2026-12-08) `w-term-sbang` and `w-term-sbang-hole` reached
/// `interpolatedStrNoAntiquot` (phase 3e); it is ported since, so both must give real Lean's
/// line and no case may reach a gap.
const GAP_CASES: &[(&str, &str)] = &[];

const T: &str = "(termParser 0)";

pub const CASES: &[Case] = &[
    // --- numeric literals --------------------------------------------------------------------
    case("w-num-zero", &["numLitNoAntiquot"], "numLit", "0"),
    case("w-num-00", &["numLitNoAntiquot"], "numLit", "00"),
    case("w-num-hex", &["numLitNoAntiquot"], "numLit", "0xFF"),
    case("w-num-hex-up", &["numLitNoAntiquot"], "numLit", "0X1f"),
    case("w-num-hex-empty", &["numLitNoAntiquot"], "numLit", "0x"),
    case("w-num-hex-bad", &["numLitNoAntiquot"], "numLit", "0xg"),
    case("w-num-bin", &["numLitNoAntiquot"], "numLit", "0b101"),
    case("w-num-bin-bad", &["numLitNoAntiquot"], "numLit", "0b102"),
    case("w-num-bin-empty", &["numLitNoAntiquot"], "numLit", "0b"),
    case("w-num-oct", &["numLitNoAntiquot"], "numLit", "0o17"),
    case("w-num-oct-bad", &["numLitNoAntiquot"], "numLit", "0o78"),
    case("w-num-underscore", &["numLitNoAntiquot"], "numLit", "1_000"),
    case("w-num-hex-underscore", &["numLitNoAntiquot"], "numLit", "0x_FF"),
    case("w-num-alpha", &["numLitNoAntiquot"], "numLit", "12abc"),
    case("w-num-sci", &["numLitNoAntiquot"], "numLit", "1e5"),
    case("w-num-dot", &["numLitNoAntiquot"], "numLit", "1."),
    case("w-num-big", &["numLitNoAntiquot"], "numLit", "123456789012345678901234567890 x"),
    case("w-num-arabic", &["numLitNoAntiquot"], "numLit", "١٢"),
    case("w-sci-dot", &["scientificLitNoAntiquot"], "scientificLit", "1."),
    case("w-sci-dot-e", &["scientificLitNoAntiquot"], "scientificLit", "1.e5"),
    case("w-sci-e", &["scientificLitNoAntiquot"], "scientificLit", "1e"),
    case("w-sci-e-plus", &["scientificLitNoAntiquot"], "scientificLit", "1e+"),
    case("w-sci-upper", &["scientificLitNoAntiquot"], "scientificLit", "1.5E-3"),
    case("w-sci-zero", &["scientificLitNoAntiquot"], "scientificLit", "0.0"),
    case("w-sci-twodots", &["scientificLitNoAntiquot"], "scientificLit", "1.5.3"),
    case("w-sci-trail", &["scientificLitNoAntiquot"], "scientificLit", "2e10x"),
    case("w-sci-field", &["scientificLitNoAntiquot"], "scientificLit", "1.x"),
    case("w-sci-hex", &["scientificLitNoAntiquot"], "scientificLit", "0x1.5"),
    // --- string literals ---------------------------------------------------------------------
    case("w-str-empty", &["strLitNoAntiquot"], "strLit", "\"\""),
    case("w-str-escapes", &["strLitNoAntiquot"], "strLit", "\"\\n\\t\\\\\\\"\\r\""),
    case("w-str-x", &["strLitNoAntiquot"], "strLit", "\"\\x41\""),
    case("w-str-x-bad", &["strLitNoAntiquot"], "strLit", "\"\\xZZ\""),
    case("w-str-u", &["strLitNoAntiquot"], "strLit", "\"\\u03B1\""),
    case("w-str-u-short", &["strLitNoAntiquot"], "strLit", "\"\\u03B\""),
    case("w-str-u-brace", &["strLitNoAntiquot"], "strLit", "\"\\u{41}\""),
    case("w-str-gap", &["strLitNoAntiquot"], "strLit", "\"a\\\n    b\""),
    case("w-str-gap-noline", &["strLitNoAntiquot"], "strLit", "\"a\\   b\""),
    case("w-str-unterminated", &["strLitNoAntiquot"], "strLit", "\"abc"),
    case("w-str-bad-escape", &["strLitNoAntiquot"], "strLit", "\"\\q\""),
    case("w-str-newline", &["strLitNoAntiquot"], "strLit", "\"a\nb\" x"),
    case("w-str-brace", &["strLitNoAntiquot"], "strLit", "\"\\{\""),
    case("w-str-unicode", &["strLitNoAntiquot"], "strLit", "\"αβ😀\"  y"),
    case("w-raw-plain", &["strLitNoAntiquot"], "strLit", "r\"a\\nb\""),
    case("w-raw-hash", &["strLitNoAntiquot"], "strLit", "r#\"a\"b\"#"),
    case("w-raw-hash2", &["strLitNoAntiquot"], "strLit", "r##\"x\"#y\"##"),
    case("w-raw-unterminated", &["strLitNoAntiquot"], "strLit", "r#\"abc\""),
    case("w-raw-empty", &["strLitNoAntiquot"], "strLit", "r\"\""),
    case("w-raw-ident", &["identNoAntiquot"], "ident", "r x"),
    // --- character literals ------------------------------------------------------------------
    case("w-char-nl", &["charLitNoAntiquot"], "charLit", "'\\n'"),
    case("w-char-x", &["charLitNoAntiquot"], "charLit", "'\\x41'"),
    case("w-char-u", &["charLitNoAntiquot"], "charLit", "'\\u03B1'"),
    case("w-char-two", &["charLitNoAntiquot"], "charLit", "'ab'"),
    case("w-char-empty", &["charLitNoAntiquot"], "charLit", "''"),
    case("w-char-quote", &["charLitNoAntiquot"], "charLit", "'\\''"),
    case("w-char-unicode", &["charLitNoAntiquot"], "charLit", "'😀'"),
    case("w-char-open", &["charLitNoAntiquot"], "charLit", "'a"),
    case("w-char-bad-escape", &["charLitNoAntiquot"], "charLit", "'\\z'"),
    case("w-char-dq", &["charLitNoAntiquot"], "charLit", "'\\\"'"),
    // --- name literals and identifiers -------------------------------------------------------
    case("w-name-three", &["nameLitNoAntiquot"], "nameLit", "`a.b.c d"),
    case("w-name-double", &["nameLitNoAntiquot"], "nameLit", "``a"),
    case("w-name-guillemet", &["nameLitNoAntiquot"], "nameLit", "`«a b».c"),
    case("w-name-num", &["nameLitNoAntiquot"], "nameLit", "`a.1"),
    case("w-name-space", &["nameLitNoAntiquot"], "nameLit", "` a"),
    case("w-name-digit", &["nameLitNoAntiquot"], "nameLit", "`1"),
    case("w-name-op", &["nameLitNoAntiquot"], "nameLit", "`+"),
    case("w-ident-guillemet", &["identNoAntiquot"], "ident", "«a b»"),
    case("w-ident-mixed", &["identNoAntiquot"], "ident", "a.«b c».d"),
    case("w-ident-fieldnum", &["identNoAntiquot"], "ident", "x.1"),
    case("w-ident-fieldnum2", &["identNoAntiquot"], "ident", "x.1.2"),
    case("w-ident-sub", &["identNoAntiquot"], "ident", "α₁ x"),
    case("w-ident-underscore", &["identNoAntiquot"], "ident", "_x"),
    case("w-ident-prime", &["identNoAntiquot"], "ident", "x'"),
    case("w-ident-bang", &["identNoAntiquot"], "ident", "x! y"),
    case("w-ident-question", &["identNoAntiquot"], "ident", "x?"),
    case("w-ident-trailing-dot", &["identNoAntiquot"], "ident", "a.b."),
    case("w-ident-guillemet-open", &["identNoAntiquot"], "ident", "«abc"),
    case("w-ident-dot-start", &["identNoAntiquot"], "ident", ".x"),
    case("w-ident-kw-part", &["identNoAntiquot"], "ident", "a.fun"),
    case("w-ident-hole", &["identNoAntiquot"], "ident", "_"),
    case("w-ident-greek-lambda", &["identNoAntiquot"], "ident", "λx"),
    case("w-ident-dot-space", &["identNoAntiquot"], "ident", "a. b"),
    case("w-fieldidx-lead0", &["fieldIdx"], "fieldIdx", "007"),
    case("w-fieldidx-alpha", &["fieldIdx"], "fieldIdx", "1a"),
    // --- whitespace and comments in the token reader -----------------------------------------
    case("w-ws-block", &["symbolNoAntiquot"], "(symbol \"(\")", "  /- c -/ ("),
    case("w-ws-line", &["symbolNoAntiquot"], "(symbol \"(\")", "-- c\n("),
    case("w-ws-nested", &["symbolNoAntiquot"], "(symbol \"(\")", "/- a /- b -/ c -/ ("),
    case("w-ws-unterminated", &["symbolNoAntiquot"], "(symbol \"(\")", "/- open"),
    case("w-ws-doc", &["symbolNoAntiquot"], "(symbol \"(\")", "/-- doc -/ ("),
    case("w-ws-moddoc", &["symbolNoAntiquot"], "(symbol \"(\")", "/-! mod -/ ("),
    case("w-ws-tab", &["symbolNoAntiquot"], "(symbol \"(\")", "\t("),
    case("w-ws-trailing", &["symbolNoAntiquot"], "(symbol \"(\")", "( -- after\n  /- more -/ x"),
    case("w-ws-dash-dash-eoi", &["symbolNoAntiquot"], "(symbol \"(\")", "( --"),
    case("w-ws-block-end-eoi", &["symbolNoAntiquot"], "(symbol \"(\")", "( /- x"),
    // --- symbols and the longest token -------------------------------------------------------
    case("w-sym-arrow-glued", &["symbolNoAntiquot"], "(symbol \"=>\")", "=>x"),
    case("w-sym-arrow-split", &["symbolNoAntiquot"], "(symbol \"=>\")", "= >"),
    case("w-sym-assign-longer", &["symbolNoAntiquot"], "(symbol \":=\")", ":=="),
    case("w-sym-lt-le", &["symbolNoAntiquot"], "(symbol \"<\")", "<="),
    case("w-sym-unknown-op", &["symbolNoAntiquot"], "(symbol \"+\")", "+++"),
    case("w-nrs-at", &["nonReservedSymbolNoAntiquot"], "(nonReservedSymbol \"at\" false)", "at h"),
    case("w-nrs-partial", &["nonReservedSymbolNoAntiquot"], "(nonReservedSymbol \"at\" false)", "atom"),
    case("w-uni-fun", &["unicodeSymbolNoAntiquot"], "(unicodeSymbol \"λ\" \"fun\" false)", "fun x"),
    case("w-uni-lambda", &["unicodeSymbolNoAntiquot"], "(unicodeSymbol \"λ\" \"fun\" false)", "λ x"),
    case("w-uni-prefix", &["unicodeSymbolNoAntiquot"], "(unicodeSymbol \"→\" \"->\" false)", "->>"),
    // --- position checks and their combinations ----------------------------------------------
    case("w-colge-more", &["checkColGe", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkColGe \"checkColGe\") ident)))", "(\n  foo"),
    case("w-colge-nosaved", &["checkColGe"], "(andthen (checkColGe \"checkColGe\") ident)", "x"),
    case("w-coleq-less", &["checkColEq", "withPosition"], "(andthen ident (withPosition (andthen (symbol \"(\") (andthen (checkColEq \"checkColEq\") ident))))", "ab (\nfoo"),
    case("w-coleq-unicode", &["checkColEq", "withPosition"], "(andthen ident (withPosition (andthen (symbol \"(\") (andthen (checkColEq \"checkColEq\") ident))))", "αβ (\n   x"),
    case("w-coleq-nosaved", &["checkColEq"], "(andthen (checkColEq \"checkColEq\") ident)", "x"),
    case("w-lineeq-nosaved", &["checkLineEq"], "(andthen (checkLineEq \"checkLineEq\") ident)", "x"),
    case("w-lineeq-comment", &["checkLineEq", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkLineEq \"checkLineEq\") ident)))", "( /- c\n -/ foo"),
    case("w-colgt-many", &["checkColGt", "withPosition", "manyNoAntiquot"], "(withPosition (andthen ident (many (andthen (checkColGt \"checkColGt\") ident))))", "a b\n c\nd"),
    case("w-colge-many", &["checkColGe", "withPosition", "manyNoAntiquot"], "(withPosition (andthen ident (many (andthen (checkColGe \"checkColGe\") ident))))", "a b\nc\n d"),
    case("w-withpos-nested", &["withPosition", "checkColGt"], "(withPosition (andthen ident (withPosition (andthen ident (andthen (checkColGt \"checkColGt\") ident)))))", "a b\n  c"),
    case("w-withoutpos-colge", &["withoutPosition", "checkColGe"], "(withPosition (andthen ident (withoutPosition (andthen (checkColGe \"checkColGe\") ident))))", "  a\nb"),
    case("w-afterlb-colge", &["withPositionAfterLinebreak", "checkColGe"], "(andthen ident (withPositionAfterLinebreak (andthen ident (andthen (checkColGe \"checkColGe\") ident))))", "a\n  b\n c"),
    case("w-nows-ident", &["checkNoWsBefore"], "(andthen ident (andthen (checkNoWsBefore \"no space before\") (symbol \"(\")))", "f("),
    case("w-nows-ident-space", &["checkNoWsBefore"], "(andthen ident (andthen (checkNoWsBefore \"no space before\") (symbol \"(\")))", "f ("),
    case("w-nows-comment", &["checkNoWsBefore"], "(andthen ident (andthen (checkNoWsBefore \"no space before\") (symbol \"(\")))", "f/- c -/("),
    case("w-ws-comment", &["checkWsBefore"], "(andthen ident (andthen (checkWsBefore \"space before\") ident))", "a/- c -/b"),
    case("w-lb-comment", &["checkLinebreakBefore"], "(andthen ident (andthen (checkLinebreakBefore \"line break\") ident))", "a -- c\nb"),
    case("w-nocolon-ws", &["checkNoImmediateColon"], "(andthen ident checkNoImmediateColon)", "x  :"),
    // --- repetition and separators -----------------------------------------------------------
    case("w-sepby1-antiquot", &["sepBy1NoAntiquot", "withAntiquotSuffixSplice"], "(sepBy1 ident \",\" (symbol \",\") false)", "$xs,*"),
    case("w-sepby-mixed-antiquot", &["sepByNoAntiquot", "withAntiquot"], "(sepBy ident \",\" (symbol \",\") false)", "a, $b, c"),
    case("w-sepby-double-sep", &["sepByNoAntiquot"], "(sepBy ident \",\" (symbol \",\") true)", "a,, b"),
    case("w-sepby-sep-first", &["sepByNoAntiquot"], "(sepBy ident \",\" (symbol \",\") true)", ", a"),
    case("w-sepby1-semicolon", &["sepBy1NoAntiquot"], "(sepBy1 ident \";\" (symbol \";\") false)", "a; b ; c"),
    case("w-many1-antiquot-splice", &["many1NoAntiquot", "withAntiquotSuffixSplice"], "(many1 ident)", "$xs*"),
    case("w-many-antiquot", &["manyNoAntiquot", "withAntiquot"], "(many ident)", "a $b c"),
    case("w-many1-error-late", &["many1NoAntiquot"], "(many1 (andthen ident (symbol \"!\")))", "a ! b ! c"),
    case("w-opt-antiquot", &["optionalNoAntiquot", "withAntiquot"], "(optional ident)", "$x"),
    case("w-nfb-ident", &["notFollowedBy"], "(andthen (notFollowedBy (identEq `bad) \"bad\") ident)", "bad"),
    case("w-nfb-ident-ok", &["notFollowedBy"], "(andthen (notFollowedBy (identEq `bad) \"bad\") ident)", "good"),
    case("w-atomic-nested", &["atomic", "orelse"], "(orelse (atomic (andthen ident (atomic (andthen (symbol \"(\") ident)))) numLit)", "f ( 1"),
    case("w-atomic-ok-nested", &["atomic"], "(atomic (andthen ident (atomic (andthen (symbol \"(\") ident))))", "f ( x"),
    case("w-look-ident", &["lookahead"], "(andthen (lookahead ident) numLit)", "x"),
    case("w-or-both-consume", &["orelse"], "(orelse (andthen ident (symbol \"+\")) (andthen ident (symbol \"-\")))", "a -"),
    // --- forbidden tokens, precedence and quotation contexts ---------------------------------
    ctx(case("w-forbid-then", &["withForbidden", "categoryParser"], T, "a then b"), Ctx::Forbid("then")),
    ctx(case("w-forbid-do", &["withForbidden", "categoryParser"], T, "f do x"), Ctx::Forbid("do")),
    ctx(case("w-forbid-paren", &["withForbidden", "categoryParser"], T, "f (a then b)"), Ctx::Forbid("then")),
    case("w-without-forbid-term", &["withoutForbidden", "withForbidden", "categoryParser"], "(withForbidden \"then\" (withoutForbidden (termParser 0)))", "a then"),
    ctx(case("w-prec-app", &["categoryParser", "checkPrec"], T, "f x"), Ctx::Prec(1024)),
    ctx(case("w-prec-add", &["categoryParser"], T, "1 + 2 * 3"), Ctx::Prec(66)),
    ctx(case("w-prec-eq", &["categoryParser"], T, "a = b"), Ctx::Prec(51)),
    case("w-termprec-66", &["categoryParser"], "(termParser 66)", "1 + 2 * 3"),
    case("w-termprec-max", &["categoryParser"], "(termParser 1024)", "-x"),
    case("w-termprec-arg", &["categoryParser"], "(termParser 1023)", "f x"),
    case("w-termprec-lead", &["categoryParser"], "(termParser 1022)", "fun x => x"),
    ctx(case("w-quot-antiquot", &["categoryParser", "withAntiquot"], T, "$x + 1"), Ctx::Quot(1)),
    ctx(case("w-quot-dollar-dollar", &["categoryParser", "withAntiquot"], T, "$$x + 1"), Ctx::Quot(2)),
    ctx(case("w-quot-antiquot-kind", &["categoryParser", "withAntiquot"], T, "$x:term + $y:ident"), Ctx::Quot(1)),
    ctx(case("w-quot-antiquot-paren", &["categoryParser", "withAntiquot"], T, "$(f x) * 2"), Ctx::Quot(1)),
    ctx(case("w-quot-splice-opt", &["categoryParser", "withAntiquot"], T, "f $[x]?"), Ctx::Quot(1)),
    ctx(case("w-quot-splice-many", &["categoryParser", "withAntiquot"], T, "f $[$xs]*"), Ctx::Quot(1)),
    ctx(case("w-quot-hole", &["categoryParser", "withAntiquot"], T, "fun $_ => 0"), Ctx::Quot(1)),
    ctx(case("w-quot-tk", &["categoryParser", "tokenWithAntiquot"], "(categoryParser `tactic 0)", "exact%$tk x"), Ctx::Quot(1)),
    ctx(case("w-quot-trailing-pos", &["categoryParser", "withAntiquot"], T, "x |>.$f"), Ctx::Quot(1)),
    // --- whole terms -------------------------------------------------------------------------
    case("w-term-mixed-ops", &["categoryParser"], T, "a + b * c - d / e % f ^ g ^ h"),
    case("w-term-logic", &["categoryParser"], T, "a ∧ b ∨ c → d ↔ e"),
    case("w-term-neg-pow", &["categoryParser"], T, "-x ^ 2"),
    case("w-term-not-eq", &["categoryParser"], T, "¬ a = b"),
    case("w-term-pipe", &["categoryParser"], T, "f x |>.g <| y"),
    case("w-term-pipe-dot", &["categoryParser"], T, "xs |>.map f |>.sum"),
    case("w-term-fun-match", &["categoryParser"], T, "fun | 0 => 1 | _ => 2"),
    case("w-term-fun-anon", &["categoryParser"], T, "fun ⟨a, b⟩ => a"),
    case("w-term-fun-mapsto", &["categoryParser"], T, "fun x ↦ x"),
    case("w-term-match2", &["categoryParser"], T, "match a, b with | 0, _ => 1 | _, _ => 2"),
    case("w-term-if-let", &["categoryParser"], T, "if let some x := o then x else 0"),
    case("w-term-if-h", &["categoryParser"], T, "if h : c then a else b"),
    case("w-term-let", &["categoryParser"], T, "let x := 1; x + 1"),
    case("w-term-have", &["categoryParser"], T, "have h : p := e; h"),
    case("w-term-show", &["categoryParser"], T, "show T from e"),
    case("w-term-anon", &["categoryParser"], T, "⟨1, 2, 3⟩"),
    case("w-term-structinst", &["categoryParser"], T, "{ s with x := 1, y := 2 }"),
    case("w-term-structinst-dots", &["categoryParser"], T, "{ x := 1, .. }"),
    case("w-term-ascription", &["categoryParser"], T, "(e : T)"),
    case("w-term-ascription-empty", &["categoryParser"], T, "(e :)"),
    case("w-term-explicit", &["categoryParser"], T, "@f x (y := 1)"),
    case("w-term-dotident", &["categoryParser"], T, ".some 1"),
    case("w-term-proj", &["categoryParser"], T, "x.1.2.f"),
    case("w-term-num-field", &["categoryParser"], T, "2.foo"),
    case("w-term-sci-field", &["categoryParser"], T, "1.5.foo"),
    case("w-term-cdot", &["categoryParser"], T, "(· + 1)"),
    case("w-term-cdot2", &["categoryParser"], T, "(f · (g ·))"),
    case("w-term-dollar", &["categoryParser"], T, "f $ g $ x"),
    case("w-term-subst", &["categoryParser"], T, "h ▸ e"),
    case("w-term-sorts", &["categoryParser"], T, "Sort (max u v) → Type 1"),
    case("w-term-do", &["categoryParser"], T, "do let x ← f; return x"),
    case("w-term-by", &["categoryParser"], T, "by simp"),
    case("w-term-list", &["categoryParser"], T, "[1, 2, 3][0]!"),
    case("w-term-array", &["categoryParser"], T, "#[1, 2]"),
    case("w-term-sbang", &["categoryParser"], T, "s!\"a\""),
    case("w-term-sbang-hole", &["categoryParser"], T, "s!\"a{x}b\""),
    case("w-term-err-plus", &["categoryParser"], T, "1 +"),
    case("w-term-err-paren", &["categoryParser"], T, "(1"),
    case("w-term-err-fun", &["categoryParser"], T, "fun => 1"),
    case("w-term-err-if", &["categoryParser"], T, "if then"),
    case("w-term-eq-chain", &["categoryParser"], T, "a = b = c"),
    case("w-term-lt-chain", &["categoryParser"], T, "a < b < c"),
    case("w-term-arrow-chain", &["categoryParser"], T, "a → b → c"),
    case("w-term-sub-chain", &["categoryParser"], T, "a - b - c"),
    case("w-term-forall", &["categoryParser"], T, "∀ x y, ∃ z, x = z"),
    case("w-term-binderpred", &["categoryParser"], T, "∃ x > 0, x = 1"),
    case("w-term-sigma", &["categoryParser"], T, "(n : Nat) × Fin n"),
    case("w-term-typed-hole", &["categoryParser"], T, "?_"),
    case("w-term-synth-hole", &["categoryParser"], T, "?m"),
    case("w-term-instbinder", &["categoryParser"], T, "fun [Inhabited α] => default"),
    case("w-term-strict", &["categoryParser"], T, "fun ⦃x⦄ => x"),
    case("w-term-nested-quot", &["categoryParser"], T, "`(`($$x))"),
    case("w-term-quot-cmd", &["categoryParser"], T, "`(command| def x := 1)"),
    case("w-term-dynquot", &["categoryParser", "parserOfStack"], T, "`(Lean.Parser.Term.binderIdent| x)"),
    case("w-term-ws-call", &["categoryParser"], T, "f\n  x\ny"),
    // --- other categories --------------------------------------------------------------------
    case("w-tac-seq", &["categoryParser"], "(categoryParser `tactic 0)", "exact x; rfl"),
    case("w-tac-bullet", &["categoryParser"], "(categoryParser `tactic 0)", "· rfl"),
    case("w-tac-then", &["categoryParser"], "(categoryParser `tactic 0)", "constructor <;> rfl"),
    case("w-tac-first", &["categoryParser"], "(categoryParser `tactic 0)", "first | rfl | simp"),
    case("w-tac-case", &["categoryParser"], "(categoryParser `tactic 0)", "case inl h => exact h"),
    case("w-tac-induction", &["categoryParser"], "(categoryParser `tactic 0)", "induction n with\n| zero => rfl\n| succ k ih => simp"),
    case("w-tac-rw", &["categoryParser"], "(categoryParser `tactic 0)", "rw [← h, foo] at h1 ⊢"),
    case("w-tac-paren", &["categoryParser"], "(categoryParser `tactic 0)", "(simp; rfl)"),
    case("w-tac-err", &["categoryParser"], "(categoryParser `tactic 0)", "exact"),
    case("w-cmd-def", &["categoryParser"], "(categoryParser `command 0)", "def x := 1"),
    case("w-cmd-theorem", &["categoryParser"], "(categoryParser `command 0)", "theorem t : True := trivial"),
    case("w-cmd-syntax", &["categoryParser"], "(categoryParser `command 0)", "syntax \"x\" : term"),
    case("w-cmd-notation", &["categoryParser"], "(categoryParser `command 0)", "notation:65 a \" ++ \" b:66 => f a b"),
    case("w-cmd-docdef", &["categoryParser"], "(categoryParser `command 0)", "/-- doc -/ def x := 1"),
    case("w-cmd-attr", &["categoryParser"], "(categoryParser `command 0)", "@[simp, inline] private def x := 1"),
    case("w-cmd-err", &["categoryParser"], "(categoryParser `command 0)", "def := 1"),
    case("w-level-max", &["categoryParser"], "(categoryParser `level 0)", "max u (v+1)"),
    case("w-level-imax", &["categoryParser"], "(categoryParser `level 0)", "imax u v"),
    case("w-level-hole", &["categoryParser"], "(categoryParser `level 0)", "_"),
    case("w-prio", &["categoryParser"], "(categoryParser `prio 0)", "default + 1"),
    case("w-prec", &["categoryParser"], "(categoryParser `prec 0)", "arg+1"),
    case("w-stx", &["categoryParser"], "(categoryParser `stx 0)", "term,* <|> ident"),
    case("w-doelem", &["categoryParser"], "(categoryParser `doElem 0)", "let mut x ← f"),
    case("w-attr", &["categoryParser"], "(categoryParser `attr 0)", "simp ←"),
    // --- added after the first run: the antiquotation choice of `fieldIdx <|> rawIdent` --------
    case("w-or-fieldidx-rawident", &["orelse", "fieldIdx", "withAntiquot"], "(orelse fieldIdx rawIdent)", "$f"),
    ctx(case("w-or-fieldidx-rawident-q", &["orelse", "fieldIdx", "withAntiquot"], "(orelse fieldIdx rawIdent)", "$f"), Ctx::Quot(1)),
    case("w-or-rawident-fieldidx", &["orelse", "fieldIdx", "withAntiquot"], "(orelse rawIdent fieldIdx)", "$f"),
    case("w-or-fieldidx-ident", &["orelse", "fieldIdx", "withAntiquot"], "(orelse fieldIdx ident)", "$f"),
    case("w-fieldidx-antiquot", &["fieldIdx", "withAntiquot"], "fieldIdx", "$f"),
    ctx(case("w-quot-proj-antiquot", &["categoryParser", "withAntiquot"], T, "x.$f"), Ctx::Quot(1)),
    ctx(case("w-quot-pipeproj-num", &["categoryParser", "withAntiquot"], T, "x |>.1"), Ctx::Quot(1)),
    // --- start positions inside the input ----------------------------------------------------
    at(case("w-start-mid", &["categoryParser"], T, "xx f y"), 3),
    at(case("w-start-ws", &["symbolNoAntiquot"], "(symbol \"(\")", "ab  ("), 2),
];

/// The program of the cases.
fn program() -> String {
    let mut out = PRELUDE.to_owned();
    out.push_str(PRELUDE_3D);
    for c in CASES {
        out.push_str(&case_line(c));
        out.push('\n');
    }
    out
}

#[test]
#[ignore = "writes the program to OXILEAN_SYNTAX_OUT/w9c_oracle.lean"]
fn w9c_program_writes() {
    let dir = common::required_var("OXILEAN_SYNTAX_OUT");
    let path = std::path::Path::new(&dir).join("w9c_oracle.lean");
    std::fs::write(&path, program()).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
}

#[test]
fn w9c_program_is_current() {
    assert!(
        PROGRAM == program(),
        "tests/fixtures/w9c/oracle.lean is stale"
    );
}

#[test]
fn w9c_oracles_agree() {
    let lean: BTreeMap<String, String> = OUT
        .lines()
        .filter(|l| l.starts_with("R\t"))
        .map(|l| {
            (
                l.split('\t').nth(1).unwrap_or_default().to_owned(),
                l.to_owned(),
            )
        })
        .collect();
    let mut identical = 0;
    let mut gaps = BTreeMap::new();
    let mut diffs = Vec::new();
    for c in CASES {
        let Some(line) = lean.get(c.id) else {
            diffs.push(format!("{}: no Lean line", c.id));
            continue;
        };
        match run_case(c) {
            Err(e) => diffs.push(format!("{}: {e}", c.id)),
            Ok(s) => match &s.gap {
                Some(g) => {
                    gaps.insert(c.id, g.name());
                }
                None => {
                    let ours = state_line(c.id, &s);
                    if &ours == line {
                        identical += 1;
                    } else {
                        diffs.push(format!(
                            "{}:\n  ours: {}\n  lean: {}",
                            c.id,
                            decode_line(&ours),
                            decode_line(line)
                        ));
                    }
                }
            },
        }
    }
    eprintln!(
        "w9c oracles: {} cases, {identical} identical, {} gaps, {} different",
        CASES.len(),
        gaps.len(),
        diffs.len()
    );
    for d in &diffs {
        eprintln!("DIFF {d}");
    }
    let want: BTreeMap<&str, String> = GAP_CASES
        .iter()
        .map(|(a, b)| (*a, (*b).to_owned()))
        .collect();
    eprintln!("gaps {gaps:?}");
    assert!(diffs.is_empty(), "{} cases differ", diffs.len());
    assert_eq!(gaps, want, "the gap cases");
}

#[test]
fn w9c_oracle_regenerates() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let output = std::process::Command::new(&lean)
        .arg("oracle.lean")
        .env("LEAN_BACKTRACE", "0")
        .current_dir(common::fixtures_dir().join("w9c"))
        .output()
        .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
    let mut text = String::from_utf8(output.stdout).expect("Lean prints UTF-8");
    text.push_str(&String::from_utf8(output.stderr).expect("Lean prints UTF-8"));
    assert_eq!(output.status.code(), Some(0), "{text}");
    let split = |t: &str| -> (Vec<String>, Vec<String>) {
        let (r, mut other): (Vec<String>, Vec<String>) = t
            .lines()
            .map(str::to_owned)
            .partition(|l| l.starts_with("R\t"));
        other.sort();
        (r, other)
    };
    assert!(
        split(&text) == split(OUT),
        "Lean's output differs from tests/fixtures/w9c/oracle.out"
    );
}

/// The cases the planted fault `FieldIdxWithoutAntiquot` must change (written before its first
/// run, 2026-12-06: the seven cases that differed before the gatekeeper's fix GK-1).
#[cfg(feature = "instrument-faults")]
const FIELD_IDX_FAULT_CASES: &[&str] = &[
    "w-fieldidx-antiquot",
    "w-or-fieldidx-ident",
    "w-or-fieldidx-rawident",
    "w-or-fieldidx-rawident-q",
    "w-or-rawident-fieldidx",
    "w-quot-proj-antiquot",
    "w-quot-trailing-pos",
];

/// GK-1's planted fault: `fieldIdx` without its antiquotation changes exactly the listed cases
/// (and no case reaches a new gap).
#[cfg(feature = "instrument-faults")]
#[test]
fn w9c_fault_field_idx_without_antiquot() {
    use oxilean_syntax::engine::faults::{with_fault, EngineFault};
    let lean: BTreeMap<String, String> = OUT
        .lines()
        .filter(|l| l.starts_with("R\t"))
        .map(|l| {
            (
                l.split('\t').nth(1).unwrap_or_default().to_owned(),
                l.to_owned(),
            )
        })
        .collect();
    let changed: Vec<&str> = with_fault(EngineFault::FieldIdxWithoutAntiquot, || {
        CASES
            .iter()
            .filter(|c| match run_case(c) {
                Err(_) => true,
                Ok(s) if s.gap.is_some() => !GAP_CASES.iter().any(|(id, _)| *id == c.id),
                Ok(s) => lean.get(c.id) != Some(&state_line(c.id, &s)),
            })
            .map(|c| c.id)
            .collect()
    });
    let mut changed = changed;
    changed.sort_unstable();
    assert_eq!(changed, FIELD_IDX_FAULT_CASES);
}
