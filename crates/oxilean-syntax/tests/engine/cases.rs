//! **The cases of the engine oracles** (phase 3a, gate G-a): our own inputs, one line of real
//! Lean output each (`tests/fixtures/engine/engine_prims.out`).
//!
//! A case is a parser written in the case language ([`super::expr`]; valid Lean with `open
//! Lean Parser`), an input, and optionally a start position, a context change and a pending
//! error. The Lean file of the fixture is generated from this list ([`super::lean::program`]);
//! a test checks that the stored file is what the list generates.
//!
//! Every case names the primitives it is a line for ([`Case::prims`]); the per-primitive line
//! counts of the gate are counted from these.

/// A context change applied around the parser (`adaptCacheableContext` in Lean).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ctx {
    /// No change.
    None,
    /// `prec := n`.
    Prec(u32),
    /// `savedPos? := some ⟨n⟩`.
    Saved(usize),
    /// `forbiddenTks := #[tk]`.
    Forbid(&'static str),
    /// `quotDepth := n`.
    Quot(usize),
    /// Phase 3c: `quotDepth := n`, and the option `internal.parseQuotWithCurrentStage` set to
    /// `true` in the module context (the options of `ParserFn.run`), so that `evalInsideQuot`
    /// evaluates its declaration inside a quotation.
    Stage(usize),
    /// Phase 3d: no change of the cacheable context; the module context opens the namespaces
    /// (`openDecls`, `OpenDecl.simple ns []` each, in the order given; Lean's runner
    /// `runCaseOpen`), for the parser names `parserOfStack` resolves.
    Open(&'static [&'static str]),
}

impl Ctx {
    /// Whether the case runs with the bootstrapping option `internal.parseQuotWithCurrentStage`.
    pub fn stage(self) -> bool {
        matches!(self, Ctx::Stage(_))
    }
}

/// The id of the first case of phase 3b: the cases from it on reach the category machinery
/// (phase 3a's two `gap-…` cases among them, which were the named gap in 3a).
pub const FIRST_3B: &str = "gap-term";

/// The cases of phase 3a (before [`FIRST_3B`]).
pub fn cases_3a() -> &'static [Case] {
    let at = CASES
        .iter()
        .position(|c| c.id == FIRST_3B)
        .unwrap_or(CASES.len());
    &CASES[..at]
}

/// The cases of phase 3b (from [`FIRST_3B`] on).
pub fn cases_3b() -> &'static [Case] {
    let at = CASES
        .iter()
        .position(|c| c.id == FIRST_3B)
        .unwrap_or(CASES.len());
    &CASES[at..]
}

/// One oracle case.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// The id of the output line.
    pub id: &'static str,
    /// The primitives (Lean names without `Lean.Parser.`) this case is a line for.
    pub prims: &'static [&'static str],
    /// The parser.
    pub expr: &'static str,
    /// The input.
    pub input: &'static str,
    /// The start position (bytes).
    pub start: usize,
    /// The context change.
    pub ctx: Ctx,
    /// Whether the state starts with a pending error (`mkUnexpectedError "pending error"`).
    pub pending: bool,
}

pub const fn case(
    id: &'static str,
    prims: &'static [&'static str],
    expr: &'static str,
    input: &'static str,
) -> Case {
    Case {
        id,
        prims,
        expr,
        input,
        start: 0,
        ctx: Ctx::None,
        pending: false,
    }
}

pub const fn at(c: Case, start: usize) -> Case {
    Case { start, ..c }
}

pub const fn ctx(c: Case, ctx: Ctx) -> Case {
    Case { ctx, ..c }
}

pub const fn pending(c: Case) -> Case {
    Case { pending: true, ..c }
}

pub const AND: &[&str] = &["andthen"];
const NODE: &[&str] = &["node", "andthen"];
const OR: &[&str] = &["orelse"];

/// All cases, grouped by the section of `Basic.lean` they test.
pub const CASES: &[Case] = &[
    // --- tokens (E0-E5) -------------------------------------------------------------------
    case("sym-ok", &["symbolNoAntiquot", "tokenWithAntiquot"], "(symbol \"(\")", "( x"),
    case("sym-bad", &["symbolNoAntiquot", "tokenWithAntiquot"], "(symbol \"(\")", "x"),
    case("sym-eoi", &["symbolNoAntiquot", "tokenWithAntiquot"], "(symbol \"(\")", ""),
    case("sym-trim", &["symbolNoAntiquot"], "(symbolNoAntiquot \" ( \")", "("),
    case("sym-pct-ws", &["tokenWithAntiquot"], "(symbol \"(\")", "( %$x"),
    case("sym-pct-noquot", &["tokenWithAntiquot"], "(symbol \"(\")", "(%x"),
    case("sym-pct-antiquot", &["tokenWithAntiquot"], "(symbol \"(\")", "(%$x"),
    case("nrs-ident", &["nonReservedSymbolNoAntiquot"], "(nonReservedSymbol \"foo\" false)", "foo bar"),
    case("nrs-other", &["nonReservedSymbolNoAntiquot"], "(nonReservedSymbol \"foo\" false)", "bar"),
    case("nrs-atom", &["nonReservedSymbolNoAntiquot"], "(nonReservedSymbol \"fun\" false)", "fun"),
    case("uni-ascii", &["unicodeSymbolNoAntiquot"], "(unicodeSymbol \"→\" \"->\" false)", "-> x"),
    case("uni-uni", &["unicodeSymbolNoAntiquot"], "(unicodeSymbol \"→\" \"->\" false)", "→x"),
    case("uni-bad", &["unicodeSymbolNoAntiquot"], "(unicodeSymbol \"→\" \"->\" false)", "x"),
    case("ident-ok", &["identNoAntiquot", "withAntiquot"], "ident", "foo.bar  baz"),
    case("ident-kw", &["identNoAntiquot", "withAntiquot"], "ident", "fun"),
    case("ident-antiquot", &["identNoAntiquot", "withAntiquot"], "ident", "$x y"),
    case("ident-antiquot-kind", &["withAntiquot"], "ident", "$x:ident y"),
    case("ident-dollar-only", &["withAntiquot"], "ident", "$ x"),
    case("rawident-kw", &["rawIdentNoAntiquot"], "rawIdent", "fun x"),
    case("rawident-num", &["rawIdentNoAntiquot"], "rawIdent", "1"),
    case("identeq-ok", &["identEq"], "(identEq `foo)", "foo"),
    case("identeq-other", &["identEq"], "(identEq `foo)", "bar"),
    case("identeq-num", &["identEq"], "(identEq `foo)", "1"),
    case("num-ok", &["numLitNoAntiquot"], "numLit", "42 x"),
    case("num-bad", &["numLitNoAntiquot"], "numLit", "x"),
    case("str-ok", &["strLitNoAntiquot"], "strLit", "\"a\\\"b\" x"),
    case("str-bad", &["strLitNoAntiquot"], "strLit", "1"),
    case("char-ok", &["charLitNoAntiquot"], "charLit", "'a'"),
    case("char-bad", &["charLitNoAntiquot"], "charLit", "a"),
    case("name-ok", &["nameLitNoAntiquot"], "nameLit", "`a.b c"),
    case("name-bad", &["nameLitNoAntiquot"], "nameLit", "a"),
    case("sci-ok", &["scientificLitNoAntiquot"], "scientificLit", "1.5e3"),
    case("sci-bad", &["scientificLitNoAntiquot"], "scientificLit", "15"),
    case("hexnum-ok", &["hexnumNoAntiquot"], "hexnum", "ff x"),
    case("hexnum-bad", &["hexnumNoAntiquot"], "hexnum", "g"),
    case("fieldidx-ok", &["fieldIdx"], "fieldIdx", "12 x"),
    case("fieldidx-zero", &["fieldIdx"], "fieldIdx", "0"),
    case("fieldidx-alpha", &["fieldIdx"], "fieldIdx", "x"),
    case("rawch-ok", &["rawCh"], "(rawCh 'a' false)", "a b"),
    case("rawch-ws", &["rawCh"], "(rawCh 'a' true)", "a b"),
    case("rawch-bad", &["rawCh"], "(rawCh 'a' true)", "b"),
    case("hyg-start", &["hygieneInfoNoAntiquot"], "hygieneInfo", "x"),
    case("hyg-after", &["hygieneInfoNoAntiquot", "andthen"], "(andthen ident hygieneInfo)", "x   y"),
    case("hyg-after-none", &["hygieneInfoNoAntiquot", "andthen"], "(andthen pushNone hygieneInfo)", "x"),
    // GK-8 (the W9 gatekeeper): `hygieneInfoFn` takes over the trailing of the token below it
    // on the stack; the alternative is then dropped by `orelse`, which truncates the stack to
    // its old size and so keeps the token with its trailing taken (real Lean: `x` 0..1 with an
    // empty trailing, `y` at 4). The data rule of the engine pass's position check rests on it.
    case("hyg-discarded", &["hygieneInfoNoAntiquot", "andthen", "orelse"], "(andthen ident (orelse (andthen hygieneInfo (symbol \"FAIL\")) ident))", "x   y"),
    case("nocolon-colon", &["checkNoImmediateColon"], "(andthen ident checkNoImmediateColon)", "x:"),
    case("nocolon-space", &["checkNoImmediateColon"], "(andthen ident checkNoImmediateColon)", "x :"),
    case("nocolon-eoi", &["checkNoImmediateColon"], "(andthen ident checkNoImmediateColon)", "x"),
    case("eoi-ok", &["eoi"], "Parser.eoi", ""),
    case("eoi-bad", &["eoi"], "Parser.eoi", "x"),
    // --- functions of the token reader (`ParserFn`s) -----------------------------------------
    case("rawfn-digits", &["rawFn", "takeWhile1Fn"], "(rawFn (takeWhile1Fn Char.isDigit \"digits\") true)", "123  x"),
    case("rawfn-nows", &["rawFn", "takeWhileFn"], "(rawFn (takeWhileFn Char.isAlpha) false)", "abc def"),
    case("rawfn-fail", &["rawFn", "takeWhile1Fn"], "(rawFn (takeWhile1Fn Char.isDigit \"digits\") true)", "x1"),
    at(case("rawfn-midchar", &["rawFn", "takeWhileFn"], "(rawFn (takeWhileFn Char.isAlpha) true)", "αβ x"), 1),
    at(case("rawfn-midchar2", &["rawFn", "satisfyFn"], "(rawFn (satisfyFn Char.isAlpha \"alpha\") true)", "αb x"), 1),
    case("chfn-ok", &["chFn"], "(chFn 'x' true)", "x  y"),
    case("chfn-bad", &["chFn"], "(chFn 'x' false)", "y"),
    case("chfn-eoi", &["chFn"], "(chFn 'x' false)", ""),
    case("straux-ok", &["strAux"], "(strAux \"abc\" \"abc expected\" ⟨0⟩)", "abcd"),
    case("straux-bad", &["strAux"], "(strAux \"abc\" \"abc expected\" ⟨0⟩)", "abx"),
    case("straux-eoi", &["strAux"], "(strAux \"abc\" \"abc expected\" ⟨0⟩)", "ab"),
    case("straux-skip", &["strAux"], "(strAux \"abc\" \"abc expected\" ⟨1⟩)", "bc"),
    case("satisfy-ok", &["satisfyFn"], "(satisfyFn Char.isDigit \"digit\")", "1"),
    case("satisfy-bad", &["satisfyFn"], "(satisfyFn Char.isDigit \"digit\")", "a"),
    case("satisfy-eoi", &["satisfyFn"], "(satisfyFn Char.isDigit \"digit\")", ""),
    case("tw1-bad", &["takeWhile1Fn"], "(takeWhile1Fn Char.isDigit \"digits\")", "a"),
    case("tw1-ok", &["takeWhile1Fn"], "(takeWhile1Fn Char.isDigit \"digits\")", "12a"),
    case("tu-ok", &["takeUntilFn"], "(takeUntilFn Char.isWhitespace)", "abc d"),
    // --- sequencing and nodes (E6-E8, E21, E36, E37, E43, E46) -------------------------------
    case("and-ok", AND, "(andthen (symbol \"(\") (symbol \")\"))", "()"),
    case("and-second", AND, "(andthen (symbol \"(\") (symbol \")\"))", "( ]"),
    case("and-first", AND, "(andthen (symbol \"(\") (symbol \")\"))", "]"),
    case("and-skip-lhsprec", &["andthen", "setLhsPrec"], "(andthen (symbol \")\") (setLhsPrec 55))", "("),
    case("node-ok", NODE, "(node `k (andthen (symbol \"(\") (symbol \")\")))", "()"),
    case("node-fail-late", NODE, "(node `k (andthen (symbol \"(\") (symbol \")\")))", "( ]"),
    case("node-fail-first", &["node"], "(node `k (symbol \"(\"))", ")"),
    case("node-empty", &["node", "skip"], "(node `k skip)", "x"),
    case("node-error-msg", &["node", "error"], "(node `k (error \"boom\"))", "x"),
    pending(case("node-pending", &["node", "skip"], "(node `k skip)", "x")),
    case("lnode-ok", &["checkPrec", "node", "setLhsPrec"], "(leadingNode `k 33 (symbol \"(\"))", "("),
    case("lnode-bad", &["checkPrec", "node", "setLhsPrec"], "(leadingNode `k 33 (symbol \"(\"))", ")"),
    ctx(case("lnode-prec", &["checkPrec", "node"], "(leadingNode `k 33 (symbol \"(\"))", "("), Ctx::Prec(50)),
    ctx(case("checkprec-eq", &["checkPrec"], "(checkPrec 50)", "x"), Ctx::Prec(50)),
    ctx(case("checkprec-over", &["checkPrec"], "(checkPrec 50)", "x"), Ctx::Prec(51)),
    case("checklhs-zero", &["checkLhsPrec"], "(checkLhsPrec 0)", "x"),
    case("checklhs-one", &["checkLhsPrec"], "(checkLhsPrec 1)", "x"),
    case("checklhs-set", &["checkLhsPrec", "setLhsPrec"], "(andthen (setLhsPrec 5) (checkLhsPrec 5))", "x"),
    pending(case("setlhs-pending", &["setLhsPrec"], "(setLhsPrec 77)", "(")),
    case("setlhs-ok", &["setLhsPrec"], "(setLhsPrec 77)", "("),
    case("tnode-aux", &["trailingNodeAux"], "(andthen ident (trailingNodeAux `t (symbol \"+\")))", "x + y"),
    case("tnode-aux-fail", &["trailingNodeAux"], "(andthen ident (trailingNodeAux `t (symbol \"+\")))", "x - y"),
    case("tnode-ok", &["trailingNodeAux", "checkPrec", "checkLhsPrec", "setLhsPrec"], "(andthen ident (trailingNode `t 65 0 (symbol \"+\")))", "x + y"),
    case("tnode-lhs", &["checkLhsPrec"], "(andthen ident (trailingNode `t 65 70 (symbol \"+\")))", "x + y"),
    case("unbox-one", &["withResultOf", "many1NoAntiquot"], "(many1Unbox ident)", "x"),
    case("unbox-two", &["withResultOf", "many1NoAntiquot"], "(many1Unbox ident)", "x y"),
    case("unbox-fail", &["withResultOf"], "(many1Unbox ident)", "1"),
    case("group", &["node"], "(group (andthen ident ident))", "x y"),
    case("pattern-ignore", &["node"], "(patternIgnore ident)", "x"),
    case("stack-top-ok", &["checkStackTop"], "(andthen ident (checkStackTop Term.isIdent \"ident expected\"))", "x"),
    case("stack-top-bad", &["checkStackTop"], "(andthen numLit (checkStackTop Term.isIdent \"ident expected\"))", "1"),
    case("stack-top-empty", &["checkStackTop"], "(checkStackTop Term.isIdent \"ident expected\")", "x"),
    case("error", &["error"], "(error \"boom\")", "x"),
    case("err-saved-none", &["errorAtSavedPos"], "(errorAtSavedPos \"bad\" true)", "x"),
    case("err-saved", &["errorAtSavedPos", "withPosition"], "(andthen ident (withPosition (andthen ident (errorAtSavedPos \"bad\" false))))", "a  bc d"),
    case("err-saved-delta", &["errorAtSavedPos", "withPosition"], "(andthen ident (withPosition (andthen ident (errorAtSavedPos \"bad\" true))))", "a  βc d"),
    // --- choice (E9-E12, E16) ---------------------------------------------------------------
    case("or-second", OR, "(orelse (symbol \"(\") (symbol \")\"))", ")"),
    case("or-first", OR, "(orelse (symbol \"(\") (symbol \")\"))", "("),
    case("or-merge", OR, "(orelse (symbol \"(\") (symbol \")\"))", "x"),
    case("or-merge3", OR, "(orelse (symbol \"(\") (orelse (symbol \")\") numLit))", "x"),
    case("or-merge-eq", OR, "(orelse (symbol \"(\") (symbol \"(\"))", "x"),
    case("or-consumed", OR, "(orelse (andthen (symbol \"(\") (symbol \")\")) ident)", "( x"),
    case("or-consumed-ok", OR, "(orelse (andthen (symbol \"(\") (symbol \")\")) ident)", "x"),
    case("or-second-late", OR, "(orelse (symbol \"(\") (andthen ident (symbol \")\")))", "x ]"),
    case("or-identeq", &["orelse", "identEq"], "(orelse (identEq `foo) (identEq `bar))", "bar"),
    case("or-identeq-none", &["orelse", "identEq"], "(orelse (identEq `foo) (identEq `bar))", "baz"),
    case("or-antiquot-merge", &["orelse", "withAntiquot"], "(orelse ident ident)", "$x"),
    case("or-antiquot-longest", &["orelse", "withAntiquot"], "(orelse ident (andthen ident (symbol \"+\")))", "$x +"),
    case("atomic-fail", &["atomic"], "(atomic (andthen (symbol \"(\") (symbol \")\")))", "( ]"),
    case("atomic-or", &["atomic", "orelse"], "(orelse (atomic (andthen (symbol \"(\") (symbol \")\"))) ident)", "( x"),
    case("atomic-ok", &["atomic"], "(atomic (andthen (symbol \"(\") (symbol \")\")))", "()"),
    case("look-ok", &["lookahead"], "(andthen (lookahead (symbol \"(\")) (symbol \"(\"))", "("),
    case("look-bad", &["lookahead"], "(lookahead (symbol \")\"))", "("),
    case("look-late", &["lookahead"], "(lookahead (andthen (symbol \"(\") (symbol \")\")))", "( ]"),
    case("nfb-fail", &["notFollowedBy"], "(notFollowedBy (symbol \"(\") \"paren\")", "("),
    case("nfb-ok", &["notFollowedBy"], "(notFollowedBy (symbol \"(\") \"paren\")", "x"),
    case("nfb-late", &["notFollowedBy"], "(notFollowedBy (andthen (symbol \"(\") (symbol \")\")) \"pair\")", "( x"),
    // --- repetition (E13-E15, E17) ----------------------------------------------------------
    case("opt-none", &["optionalNoAntiquot"], "(optional (andthen (symbol \"(\") (symbol \")\")))", "x"),
    case("opt-some", &["optionalNoAntiquot"], "(optional (andthen (symbol \"(\") (symbol \")\")))", "()"),
    case("opt-late", &["optionalNoAntiquot"], "(optional (andthen (symbol \"(\") (symbol \")\")))", "( x"),
    case("opt-eoi", &["optionalNoAntiquot"], "(optional ident)", ""),
    case("many-three", &["manyNoAntiquot"], "(many ident)", "x y z"),
    case("many-none", &["manyNoAntiquot"], "(many ident)", "1"),
    case("many-pairs", &["manyNoAntiquot"], "(many (andthen ident ident))", "a b c d"),
    case("many-pairs-late", &["manyNoAntiquot"], "(many (andthen ident ident))", "a b c"),
    case("many-skip", &["manyNoAntiquot", "skip"], "(many skip)", "x"),
    case("many-pushnone", &["manyNoAntiquot", "pushNone"], "(many pushNone)", "x"),
    case("many-opt", &["manyNoAntiquot", "optionalNoAntiquot"], "(many (optional ident))", "x 1"),
    case("many1-two", &["many1NoAntiquot"], "(many1 ident)", "x y"),
    case("many1-none", &["many1NoAntiquot"], "(many1 ident)", "1"),
    case("many1-skip", &["many1NoAntiquot", "skip"], "(many1 skip)", "x"),
    case("sepby-two", &["sepByNoAntiquot"], "(sepBy ident \",\" (symbol \",\") false)", "a, b"),
    case("sepby-trail-no", &["sepByNoAntiquot"], "(sepBy ident \",\" (symbol \",\") false)", "a, b,"),
    case("sepby-trail-yes", &["sepByNoAntiquot"], "(sepBy ident \",\" (symbol \",\") true)", "a, b,"),
    case("sepby-trail-yes-more", &["sepByNoAntiquot"], "(sepBy ident \",\" (symbol \",\") true)", "a, b, 1"),
    case("sepby-empty", &["sepByNoAntiquot"], "(sepBy ident \",\" (symbol \",\") false)", "1"),
    case("sepby-late", &["sepByNoAntiquot"], "(sepBy (andthen ident ident) \",\" (symbol \",\") false)", "a b, c"),
    case("sepby1-empty", &["sepBy1NoAntiquot"], "(sepBy1 ident \",\" (symbol \",\") false)", "1"),
    case("sepby1-one", &["sepBy1NoAntiquot"], "(sepBy1 ident \",\" (symbol \",\") false)", "a"),
    case("sepby1-trail-no", &["sepBy1NoAntiquot"], "(sepBy1 ident \",\" (symbol \",\") false)", "a,"),
    case("sepby1-trail-yes", &["sepBy1NoAntiquot"], "(sepBy1 ident \",\" (symbol \",\") true)", "a,"),
    case("sepby-antiquot-splice", &["sepByNoAntiquot", "withAntiquotSuffixSplice"], "(sepBy ident \",\" (symbol \",\") false)", "$xs,*"),
    case("pushnone", &["pushNone"], "pushNone", "x"),
    case("skip", &["skip"], "skip", "x"),
    // --- position checks and context (E17-E20, E30, E40, E42, E44) ----------------------------
    case("colgt-nosaved", &["checkColGt"], "(andthen (checkColGt \"checkColGt\") ident)", "x"),
    case("colgt-same", &["checkColGt", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkColGt \"checkColGt\") ident)))", "(\nfoo"),
    case("colgt-more", &["checkColGt", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkColGt \"checkColGt\") ident)))", "(\n foo"),
    case("colgt-unicode", &["checkColGt", "withPosition"], "(andthen ident (withPosition (andthen (symbol \"(\") (andthen (checkColGt \"checkColGt\") ident))))", "αβ (\n    x"),
    case("colgt-unicode-less", &["checkColGt", "withPosition"], "(andthen ident (withPosition (andthen (symbol \"(\") (andthen (checkColGt \"checkColGt\") ident))))", "αβ (\n  x"),
    ctx(case("colgt-ctx", &["checkColGt"], "(andthen (symbol \"(\") (andthen (checkColGt \"checkColGt\") ident))", "(\nfoo"), Ctx::Saved(0)),
    case("colge-same", &["checkColGe", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkColGe \"checkColGe\") ident)))", "(\nfoo"),
    case("colge-less", &["checkColGe", "withPosition"], "(andthen ident (withPosition (andthen (symbol \"(\") (andthen (checkColGe \"checkColGe\") ident))))", "a (\nfoo"),
    case("coleq-same", &["checkColEq", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkColEq \"checkColEq\") ident)))", "(\nfoo"),
    case("coleq-more", &["checkColEq", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkColEq \"checkColEq\") ident)))", "(\n foo"),
    case("lineeq-same", &["checkLineEq", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkLineEq \"checkLineEq\") ident)))", "( foo"),
    case("lineeq-next", &["checkLineEq", "withPosition"], "(withPosition (andthen (symbol \"(\") (andthen (checkLineEq \"checkLineEq\") ident)))", "(\nfoo"),
    case("withoutpos", &["withoutPosition", "withPosition", "checkColGt"], "(withPosition (andthen (symbol \"(\") (withoutPosition (andthen (checkColGt \"checkColGt\") ident))))", "(\nfoo"),
    case("afterlb-yes", &["withPositionAfterLinebreak", "checkColGt"], "(andthen ident (withPositionAfterLinebreak (andthen (checkColGt \"checkColGt\") ident)))", "a\nb"),
    case("afterlb-no", &["withPositionAfterLinebreak", "checkColGt"], "(andthen ident (withPositionAfterLinebreak (andthen (checkColGt \"checkColGt\") ident)))", "a b"),
    case("ws-ok", &["checkWsBefore"], "(andthen (symbol \"(\") (andthen (checkWsBefore \"space before\") ident))", "( x"),
    case("ws-bad", &["checkWsBefore"], "(andthen (symbol \"(\") (andthen (checkWsBefore \"space before\") ident))", "(x"),
    case("ws-none-ok", &["checkWsBefore", "pushNone"], "(andthen (symbol \"(\") (andthen pushNone (andthen (checkWsBefore \"space before\") ident)))", "( x"),
    case("ws-none-bad", &["checkWsBefore", "pushNone"], "(andthen (symbol \"(\") (andthen pushNone (andthen (checkWsBefore \"space before\") ident)))", "(x"),
    case("ws-start", &["checkWsBefore"], "(andthen (checkWsBefore \"space before\") ident)", "x"),
    case("nows-ok", &["checkNoWsBefore"], "(andthen (symbol \"(\") (andthen (checkNoWsBefore \"no space before\") ident))", "(x"),
    case("nows-bad", &["checkNoWsBefore"], "(andthen (symbol \"(\") (andthen (checkNoWsBefore \"no space before\") ident))", "( x"),
    case("nows-none", &["checkNoWsBefore", "pushNone"], "(andthen (symbol \"(\") (andthen pushNone (andthen (checkNoWsBefore \"no space before\") ident)))", "(x"),
    case("lb-ok", &["checkLinebreakBefore"], "(andthen (symbol \"(\") (andthen (checkLinebreakBefore \"line break\") ident))", "(\nx"),
    case("lb-bad", &["checkLinebreakBefore"], "(andthen (symbol \"(\") (andthen (checkLinebreakBefore \"line break\") ident))", "( x"),
    case("lb-none", &["checkLinebreakBefore", "pushNone"], "(andthen (symbol \"(\") (andthen pushNone (andthen (checkLinebreakBefore \"line break\") ident)))", "(\nx"),
    case("forbid-ident", &["withForbidden"], "(withForbidden \"foo\" ident)", "foo"),
    case("forbid-other", &["withForbidden"], "(withForbidden \"foo\" ident)", "bar"),
    case("forbid-atom", &["withForbidden"], "(withForbidden \"do\" (symbol \"do\"))", "do"),
    case("forbid-twice", &["withForbidden"], "(withForbidden \"do\" (withForbidden \"do\" (symbol \"do\")))", "do"),
    case("forbids", &["withForbiddens"], "(withForbiddens #[\"foo\", \"bar\"] ident)", "bar"),
    case("forbids-nested", &["withForbiddens", "withForbidden"], "(withForbidden \"foo\" (withForbiddens #[\"foo\", \"bar\"] ident))", "bar"),
    case("without-forbid", &["withoutForbidden", "withForbidden"], "(withForbidden \"foo\" (withoutForbidden ident))", "foo"),
    ctx(case("forbid-ctx", &["withForbidden"], "ident", "foo"), Ctx::Forbid("foo")),
    case("bypass-atom", &["withForbidden", "lookahead"], "(andthen (lookahead (symbol \"do\")) (withForbidden \"do\" (symbol \"do\")))", "do"),
    case("bypass-ident", &["withForbidden", "lookahead"], "(andthen (lookahead ident) (withForbidden \"foo\" ident))", "foo"),
    case("bypass-other-pos", &["withForbidden", "lookahead"], "(andthen (lookahead (symbol \"(\")) (withForbidden \"do\" (andthen (symbol \"(\") (symbol \"do\"))))", "( do"),
    case("setexp-fail", &["setExpected"], "(setExpected [\"thing\"] (symbol \"(\"))", "x"),
    case("setexp-empty", &["setExpected"], "(setExpected [] (symbol \"(\"))", "x"),
    case("setexp-ok", &["setExpected"], "(setExpected [\"thing\"] (symbol \"(\"))", "("),
    case("dbgtrace-skip", &["dbgTraceState"], "(dbgTraceState \"lbl\" skip)", "x"),
    case("dbgtrace-error", &["dbgTraceState"], "(dbgTraceState \"lbl\" (symbol \"(\"))", "x"),
    case("inhabited", &["instInhabitedParser.default"], "instInhabitedParser.default", "x"),
    case("accept-lhs-antiquot", &["withAntiquotAcceptLhs"], "(withAntiquotAcceptLhs (mkAntiquot \"x\" `x true false) ident)", "$x"),
    case("accept-lhs-plain", &["withAntiquotAcceptLhs"], "(withAntiquotAcceptLhs (mkAntiquot \"x\" `x true false) ident)", "y"),
    case("withoutinfo", &["withoutInfo"], "(withoutInfo (symbol \"(\"))", "("),
    case("suppress", &["suppressInsideQuot"], "(suppressInsideQuot ident)", "x"),
    case("incquot", &["_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth"], "(incQuotDepth ident)", "x"),
    ctx(case("decquot", &["_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth"], "(decQuotDepth ident)", "x"), Ctx::Quot(1)),
    case("withcache", &["withCache"], "(withCache `c (symbol \"(\"))", "( x"),
    case("withcache-fail", &["withCache"], "(withCache `c (symbol \"(\"))", "x"),
    case("withcache-twice", &["withCache"], "(andthen (lookahead (withCache `c ident)) (withCache `c ident))", "x"),
    case("withcache-growth", &["withCache"], "(withCache `c (andthen ident ident))", "x y"),
    case("resetcache", &["withResetCache"], "(withResetCache ident)", "x"),
    // --- recovery (E17, E30) -----------------------------------------------------------------
    case("recover-ok", &["recover'"], "(recover (andthen (symbol \"(\") ident) numLit)", "( 1"),
    case("recover-fail", &["recover'"], "(recover (andthen (symbol \"(\") ident) numLit)", "( ]"),
    case("recover-none", &["recover'"], "(recover (andthen (symbol \"(\") ident) numLit)", "( x"),
    case("declid-ok", &["_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil", "recover'"], "Command.declId", "foo.{u, v}"),
    case("declid-skip", &["_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil", "recover'"], "Command.declId", "foo.{u, 1v, w} x"),
    case("declid-skip-end", &["_private.Lean.Parser.Command.0.Lean.Parser.Command.skipUntil", "recover'"], "Command.declId", "foo.{1v"),
    // --- categories (phase 3b, E22-E29): implemented since 3b; ids kept from 3a ---------------
    case("gap-term", &["categoryParser"], "(termParser 0)", "x"),
    case("gap-antiquot-nested", &["categoryParser", "withAntiquot"], "ident", "$(x)"),
    case("cat-app", &["categoryParser"], "(termParser 0)", "f x y"),
    case("cat-prec", &["categoryParser"], "(termParser 0)", "a + b * c - d"),
    case("cat-lhsprec", &["categoryParser"], "(termParser 0)", "a = b = c"),
    case("cat-maxprec", &["categoryParser"], "(termParser 1024)", "f x"),
    case("cat-trailing-stop", &["categoryParser"], "(termParser 0)", "f x )"),
    case("cat-no-leading", &["categoryParser"], "(termParser 0)", ")"),
    case("cat-eoi", &["categoryParser"], "(termParser 0)", ""),
    case("cat-unknown", &["categoryParser"], "(categoryParser `nosuchcat 0)", "x"),
    case("cat-command", &["categoryParser"], "(categoryParser `command 0)", "#check f 1"),
    case("cat-tactic-both", &["categoryParser"], "(categoryParser `tactic 0)", "exact foo"),
    case("cat-tactic-ident", &["categoryParser"], "(categoryParser `tactic 0)", "foo"),
    case("cat-tactic-seq", &["categoryParser"], "(categoryParser `tactic 0)", "simp [foo] at h"),
    case("cat-attr-symbol", &["categoryParser"], "(categoryParser `attr 0)", "simp"),
    case("cat-level", &["categoryParser"], "(categoryParser `level 0)", "u+1"),
    case("cat-prio", &["categoryParser"], "(categoryParser `prio 0)", "default+1"),
    case("cat-fun", &["categoryParser"], "(termParser 0)", "fun x => x + 1"),
    case("cat-paren-error", &["categoryParser"], "(termParser 0)", "(1 +)"),
    case("cat-proj", &["categoryParser"], "(termParser 0)", "h.1.2 x"),
    case("cat-antiquot", &["categoryParser"], "(termParser 0)", "$x + 1"),
    // Two global macros of the toolchain with the same syntax (`declare_eval_bin` of
    // `Lean.Meta.Sym.Simp` and of `Lean.Meta.Sym.DSimp`): a tie of the longest match.
    case("choice-tie", &["categoryParser"], "(categoryParser `command 0)", "declare_eval_bin f g"),
    case("choice-fail", &["categoryParser"], "(categoryParser `command 0)", "declare_eval_bin f"),
    // --- open … in and set_option … in (phase 3b, E41, E47) -------------------------------------
    case("open-simple", &["withOpen"], "(andthen Command.«open» (withOpen (termParser 0)))", "open List\na <+ b"),
    case("open-none", &["withOpen"], "(andthen Command.«open» (withOpen (termParser 0)))", "open Nat\na <+ b"),
    case("open-scoped", &["withOpen"], "(andthen Command.«open» (withOpen (termParser 0)))", "open scoped List\na <+ b"),
    case("open-only", &["withOpen"], "(andthen Command.«open» (withOpen (termParser 0)))", "open List (map)\na <+ b"),
    case("open-no-open", &["withOpen"], "(andthen ident (withOpen (termParser 0)))", "List a <+ b"),
    case("open-decl", &["withOpenDecl"], "(andthen Command.openDecl (withOpenDecl (termParser 0)))", "List\na <+ b"),
    case("setopt", &["withSetOption"], "(andthen Command.«set_option» (withSetOption (termParser 0)))", "set_option pp.all true\n1"),
    case("setopt-none", &["withSetOption"], "(andthen ident (withSetOption (termParser 0)))", "x 1"),
    case("setoptval", &["withSetOptionValue"], "(andthen ident (andthen (symbol \"=\") (andthen numLit (withSetOptionValue ident))))", "x = 1 y"),
    case("setoptval-short", &["withSetOptionValue"], "(andthen numLit (withSetOptionValue ident))", "1 y"),
    // --- plain documentation comments (phase 3b, E45) --------------------------------------------
    case("doc-plain", &["Command.docCommentOpen", "Command.commentBody"], "Command.docComment", "/-- doc -/ x"),
    case("doc-trailing", &["Command.commentBody"], "Command.docComment", "/-- doc  \n -/\n x"),
    case("doc-dashes", &["Command.docCommentOpen", "Command.commentBody"], "Command.docComment", "/---- odd -/"),
    case("doc-comment-first", &["Command.docCommentOpen", "Command.commentBody"], "Command.docComment", "/--/- c -/ x -/"),
    case("doc-line-comment-first", &["Command.docCommentOpen", "Command.commentBody"], "Command.docComment", "/--  -- c\n x -/"),
    case("doc-nested", &["Command.commentBody"], "Command.docComment", "/-- a /- b -/ c -/"),
    case("doc-empty", &["Command.commentBody"], "Command.docComment", "/---/"),
    case("doc-unterminated", &["Command.commentBody"], "Command.docComment", "/-- never"),
    case("doc-unicode", &["Command.commentBody"], "Command.docComment", "/-- α β  -/"),
    case("moddoc", &["Command.docCommentOpen", "Command.commentBody"], "Command.moduleDoc", "/-! module -/"),
    case("doc-verso", &["Command.docCommentOpen"], "(andthen Command.«set_option» (withSetOption Command.docComment))", "set_option doc.verso true\n/-- a *b* -/"),
    // --- phase 3d: the parser named on the stack (`parserOfStack`, Extension.lean) -------------
    case("pos-cat", POS, "(andthen ident (parserOfStack 0 0))", "term 1 + 2"),
    case("pos-cat-prec", POS, "(andthen ident (parserOfStack 0 70))", "term 1 + 2"),
    case("pos-cat-tactic", POS, "(andthen ident (parserOfStack 0 0))", "tactic simp [h] at x"),
    case("pos-cat-error", POS, "(andthen ident (parserOfStack 0 0))", "term )"),
    case("pos-const", POS, "(andthen ident (parserOfStack 0 0))", "Lean.Parser.Term.num 5"),
    case("pos-const-descr", POS, "(andthen ident (parserOfStack 0 0))", "Lean.Parser.Term.paren (x)"),
    case("pos-alias", POS, "(andthen ident (parserOfStack 0 0))", "num 5"),
    case("pos-alias-params", POS, "(andthen ident (parserOfStack 0 0))", "many x"),
    // `sepBy` is no alias of the toolchain (the syntax DSL's `sepBy(…)` is its own syntax).
    case("pos-not-alias", POS, "(andthen ident (parserOfStack 0 0))", "sepBy x"),
    case("pos-unknown", POS, "(andthen ident (parserOfStack 0 0))", "zzq x"),
    case("pos-unknown-escaped", POS, "(andthen ident (parserOfStack 0 0))", "«a b» x"),
    ctx(case("pos-ambiguous", POS, "(andthen ident (parserOfStack 0 0))", "quot x"), Ctx::Open(&["Lean.Parser.Term", "Lean.Parser.Command"])),
    ctx(case("pos-open-const", POS, "(andthen ident (parserOfStack 0 0))", "num 5"), Ctx::Open(&["Lean.Parser.Term"])),
    case("pos-not-one", POS, "(andthen ident (parserOfStack 0 0))", "Lean.Parser.ppSpace x"),
    case("pos-too-small", POS, "(parserOfStack 3 0)", "x"),
    case("pos-not-ident", POS, "(andthen numLit (parserOfStack 0 0))", "5 x"),
    case("pos-offset", POS, "(andthen ident (andthen (symbol \"|\") (parserOfStack 1 0)))", "term | f x"),
    case("pos-dynquot-term", POS_Q, "(termParser 0)", "`(term| f $x 1)"),
    case("pos-dynquot-doelem", POS_Q, "(termParser 0)", "`(doElem| return 1)"),
    case("pos-dynquot-prio", POS_Q, "(termParser 0)", "`(prio| default + 1)"),
    case("pos-dynquot-unknown", POS_Q, "(termParser 0)", "`(zzq| x)"),
    case("pos-dynquot-alias", POS_Q, "(termParser 0)", "`(ident| x)"),
    // --- phase 3d: `withFn` and `adaptCacheableContext` (Types.lean) ------------------------------
    case("withfn-atomic", WITH_FN, "(withFn atomicFn (andthen (symbol \"(\") ident))", "( 1"),
    case("withfn-lookahead", WITH_FN, "(withFn lookaheadFn ident)", "x y"),
    case("withfn-many", WITH_FN, "(withFn manyFn ident)", "x y 1"),
    case("withfn-many1", WITH_FN, "(withFn many1Fn ident)", "x y 1"),
    case("withfn-many1-none", WITH_FN, "(withFn many1Fn ident)", "1"),
    case("withfn-manyaux", WITH_FN, "(withFn manyAux ident)", "x y 1"),
    case("withfn-optional", WITH_FN, "(withFn optionalFn ident)", "1"),
    case("withfn-reset", WITH_FN, "(withFn withResetCacheFn ident)", "x"),
    case("withfn-open", WITH_FN, "(andthen Command.«open» (withFn withOpenFn (termParser 0)))", "open List\na <+ b"),
    case("withfn-opendecl", WITH_FN, "(andthen Command.openDecl (withFn withOpenDeclFn (termParser 0)))", "List\na <+ b"),
    case("withfn-setopt", WITH_FN, "(andthen Command.«set_option» (withFn withSetOptionFn (termParser 0)))", "set_option pp.all true\n1"),
    case("withfn-setoptval", WITH_FN, "(andthen numLit (withFn withSetOptionValueFn ident))", "1 y"),
    case("acc-prec", ACC, "(adaptCacheableContext (ctxPrec 70) (andthen (checkPrec 50) ident))", "x"),
    case("acc-prec-ok", ACC, "(adaptCacheableContext (ctxPrec 30) (andthen (checkPrec 50) ident))", "x"),
    case("acc-forbid", ACC, "(adaptCacheableContext (ctxForbid \"foo\") ident)", "foo"),
    at(case("acc-saved", ACC, "(adaptCacheableContext (ctxSaved 1) (andthen (checkColGe \"col\") ident))", "ab\nx"), 3),
    // --- phase 3d: what `dbgTraceState` prints, Lean's syntax formatter -------------------------
    case("dbg-node", DBG, "(dbgTraceState \"node\" (termParser 0))", "f x (g y)"),
    case("dbg-binder", DBG, "(dbgTraceState \"binder\" (termParser 0))", "fun (x : Nat) => x + 1"),
    case("dbg-two-long", DBG, "(dbgTraceState \"two\" (andthen ident ident))", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
    case("dbg-wrap", DBG, "(dbgTraceState \"wrap\" (termParser 0))", "f aaaaaaaaaaaaaaaaaaaaaaaa bbbbbbbbbbbbbbbbbbbbbbbbbbbb (g cccccccccccccccccccccccccc dddddddddddddddddddddddd) eeeeeeeeeeeeeeeeeeeeeeee [ffffffffffffffffff, gggggggggggggggggggg]"),
    case("dbg-quote", DBG, "(dbgTraceState \"quote\" (andthen strLit charLit))", "\"a\\\"b\\\\c\\n\td\" 'x'"),
    case("dbg-quote-raw", DBG, "(dbgTraceState \"raw\" strLit)", "\"a\nb\""),
    case("dbg-escaped-ident", DBG, "(dbgTraceState \"esc\" ident)", "«a b».c"),
    case("dbg-error-partial", DBG, "(dbgTraceState \"partial\" (termParser 0))", "(f x"),
];

const POS: &[&str] = &["parserOfStack"];
/// A dynamic quotation through the category `term` (`Term.dynamicQuot`).
const POS_Q: &[&str] = &["parserOfStack", "categoryParser"];
const WITH_FN: &[&str] = &["withFn"];
const ACC: &[&str] = &["adaptCacheableContext", "withFn"];
const DBG: &[&str] = &["dbgTraceState"];
