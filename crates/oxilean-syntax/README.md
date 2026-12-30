# oxilean-syntax

A Rust port of Lean 4's parser engine. The grammar is not written in this crate: it is data,
dumped from real Lean (the toolchain and Mathlib), and the engine runs it the way Lean runs its
own parsers. The pinned versions are Lean v4.37.0-rc1 and Mathlib `a855d08be9`. The gold dump
that the gates below compare with is Lean's answer with `Elab.async false`, while
`lean`'s own default is on.
What a later command parses can differ between the two, for instance where its text names an
auxiliary constant with its index (the port holds such names in doubt).

## State

Phases 1 and 2 of the engine-port plan are done (tasks 1.1-1.5, 2.1 and 2.2, with the fixes of
the W8 gatekeeper). Phase 3a, the primitives of the engine, is written: Lean's parser functions
of `Basic.lean` (tokens, sequencing and nodes, choice and repetition, position checks, forbidden
tokens, recovery) with the state operations behind them, checked against real Lean on 213 oracle
cases of our own (`tests/engine_oracle.rs`), the engine algebra (the grammar gates give the same
1,217 / 1,821 / 1,431 records through it), planted faults the oracles catch, and a measured
recursion limit. Phase 3b, the category parser and the command parser, is written: the index,
the Pratt loop and the longest match with choice nodes and merged errors (`Extension.lean`),
`withOpen` / `withSetOption`, the module header and `parseCommand` with Lean's recovery, and the
plain documentation comments. It is checked against real Lean on 255 oracle cases, on headers
and commands with recovery, on every header, command and category probe of the study fixtures
(0 differences; the not-implemented items were listed before the run), and on the gold dump:
since the last merge of wave W10 (the hand-written parsers, `src/native/`), all 443,238 commands
parse to Lean's tree with Lean's messages: 443,238 identical, 0 at a named gap, 0 different, 443,238
end positions equal, all 9,308 headers identical (the final measurement,
`w10-pass/final-w10/logs/engine.log`, pinned in `tests/gold/engine.rs`, `tests/gold_context.rs`
and `tests/study_engine.rs`; at the end of phase 3d it had been 417,599 identical, 0 different and
25,639 at a named gap of step 3e, of them the Verso doc comments 23,494 and the interpolated
strings 1,132). Each of the three cache-switch runs of the same pass (parser cache off, token
cache off, both off) is 443,238 identical as well. The deepest command nests 40 category parsers
(`Mathlib/Tactic/FastInstance.lean` #7); by depth decade (0-9, 10-19, 20-29, 30-39, 40-49) the
commands are 410,320, 32,598, 304, 15 and 1. Phase 3c, antiquotations and quotations, is written: the category antiquotation
`mkCategoryAntiquotParser` (evaluated from the toolchain's own definition), the splices and
suffix splices, `evalInsideQuot` around every builtin registration, and the parser cache and
token cache with Lean's keys. It is checked against real Lean on 107 further oracle cases (110 since the W9 gatekeeper's fixes) in
`term`, `command`, `tactic` and a category of the program's own (antiquotations leading,
trailing, inside `sepBy`, `many` and `optional`, nested quotations, the bootstrapping option),
with planted faults, and on the gold dump with each cache switched off (every command the same
as with the caches on; a parser-cache key planted without the precedence changes 33 commands,
while keys without the quotation depth or the forbidden tokens and a token cache that checks
the forbidden token change none of the dump: the quotation oracles catch those three). Phase 3d,
the remaining primitives, is written: `parserOfStack` (the dynamic quotation `` `(p| …) ``, whose
parser is named on the syntax stack), `withFn` and `adaptCacheableContext` with the ports of the
toolchain's `ParserFn → ParserFn` constants, and Lean's formatter (`Std.Format`, `formatStx`,
`String.quote`) for what `dbgTraceState` and `parserOfStack` print. It is checked against real
Lean on 46 further oracle cases and on the remaining study lines of primitives, with planted
faults, and on the gold dump: the 210 commands with a dynamic quotation now parse their body
(144 of them identical to Lean, 66 reaching a hand-written parser of 3e; no other command
changes), no command stops at a gap outside step 3e, and the timing gate holds with the caches
on (469 µs per
command in the gate's run, 395 µs in an earlier one, about three quarters of it the amortized
header state and 76 to 94 µs the parse; the slowest command 33 and 94 ms in the two runs, single
outliers of a shared machine, while the commands slow in both runs take 5 to 11 ms; in the rerun
after the W9 gatekeeper's fixes, on a busy shared machine, 564 µs per command, of them 410 µs the
header state, 119 µs the parse and 30 µs the effects, the slowest command 115 ms; the plan's
limits are 1,500 µs and 2 s). A hand-written parser the port does not have reports "not
implemented: name", never a parse result; since wave W10 the only such parsers left are the
natives of the `toml` family (Lake's TOML parsers), which no Mathlib command reaches.

The fixes of the W9 gatekeeper (GK-1 to GK-14) port what verifier 1's own inputs showed missing
(the antiquotations of `fieldIdx` and of tokens taken from the toolchain's definitions, the
prefixes of `… in`, Lean's `expandFunBinders`, the parser cache emptied by `withResetCacheFn`,
Lean's error for a scoped `syntax` outside a namespace, deep trees without recursion) and keep
those inputs as tests: 244 oracle cases of real Lean (`tests/engine_edge_oracle.rs`), 46 files
through the engine (1,350 commands and 46 headers identical, 7 commands at gaps listed before the
run; `tests/engine_edge_study.rs`), and the command side's corpus pass on a mini corpus of 42
files (1,357 commands, 1,264 equal to Lean, every other one listed with its cause;
`tests/command_mini_gate.rs`). The engine pass over the gold dump now also reads every leaf's
position back against the source and gold's range (one class of exceptions read from the data:
4 commands where `hygieneInfo` in a dropped alternative took a token's trailing whitespace, as
real Lean does).

Phase 4, the command side, is written for tasks 4.1 to 4.5 (module `command`). Task 4.1 elaborates
`syntax`, syntax abbreviations and `declare_syntax_cat` from their trees, with Lean's
`toParserDescr`, kind names, precedences and priorities. Task 4.2 elaborates `macro`, `elab`,
`notation`, the mixfix commands (`infix`, `infixl`, `infixr`, `prefix`, `postfix`) and
`binder_predicate` by building the `syntax` command Lean's elaborator quotes and registering it with
the handlers of task 4.1; `macro_rules` and `elab_rules` have no parser effect. Task 4.3 ports
Mathlib's `notation3` elaborator and the wrappers `scoped[NS]` (its eight `macro_rules`),
`with_weak_namespace` and `… in`, which elaborate the carried command in the scope Lean gives it.
Task 4.4 elaborates the commands that generate syntax (`register_simp_attr`, `register_grind_attr`,
`register_label_attr`, `name_poly_vars`, `name_power_vars`, `unsuppress_compilation … in`). Task 4.5
evaluates the parser-typed definitions of a file from their source term to the grammar dump's `def`
record, with the parser attributes (`ParserAttribute.add`) and `initialize register_parser_alias`
as a module effect for importers.
The checks: the commands of the study fixtures (`tests/command_study.rs`), 54 cases recorded from
real Lean (`tests/command_macro_lean.rs`), what survives `… in` and the scope its prefixes give,
recorded from real Lean v4.37.0-rc1 (`tests/command_in_scope_lean.rs`), the generated syntax and
the parser attributes recorded from real Lean (`tests/command_generated_lean.rs`,
`tests/command_parser_lean.rs`), and corpus gates over the gold dump, one per task
(`tests/command_gate.rs` 460, `command_notation_gate.rs` 1,839, `command_wrapped_gate.rs` 552,
`command_generated_gate.rs` 36, `command_parser_gate.rs` 46) and one over all of them
(`tests/command_all_gate.rs`): the 2,933 commands all equal Lean's parser records and table deltas
in every field, and the 33 `def` records of Mathlib's parser-typed definitions computed from
source equal the dump's field by field (the printed type of one, `scriptParser`, is not computed:
Lean's formatter). Not implemented, with a named outcome and no occurrence in the gold dump: a
parser attribute on a definition written as a term of `ParserDescr` constructors or on a parser
without a node at its top, and parser-typed definitions by equations, with `where`, `partial`, or
with instance or untyped binders.

- Phase 2, the environment model, implemented and checked against the gold parse dump of the
  pinned Mathlib (443,238 commands of 9,308 files): the ordered parser-extension state with
  incremental category tables and token table (`env::OrderedState`), scoped registrations and
  their activation (`ScopedIndex`, `StateEnv`, `activate_scoped`), the module order of an import
  header (`module`), the declarations and namespaces of the environment and the file
  (`env::decls`, `resolveId`, `resolveGlobalName`, `resolveNamespace`, export aliases), and the
  context tracker (`env::ContextTracker`: namespaces, sections, open declarations, options, the
  declarations each command adds). The corpus gates (run with `--ignored`, see the variables in
  the crate documentation): token tables and kind sets of every command, table order against
  Lean's, choice order, the leaves of every tree read back from the source, the namespace and
  open declarations of every command, the parse-time `open … in`, the parser names of every
  `` `(p| …) `` quotation, and planted faults that each gate must catch, each by the expectations
  it names.

- Implemented and tested: `name` (Lean's `Name`, `Name.toString` with its escaping, the readers),
  `syntax` (the syntax tree, source information, the syntax stack), `filemap` (positions, lines and
  columns with Lean's `FileMap` conventions), `token` (the token trie, trivia and the token reader,
  checked against real Lean), `canon` (the canonical tree text of the gold dump, read and printed),
  `parser` (first-token lattice, parser information, parser state, error value, the context and
  cache adaptors), `grammar` (the dump format, the loader, the compiler from descriptions and
  walked definitions, the parser information of every native constant) and the module loop of
  `api`.
- The grammar gate: for every parser record of the pinned toolchain, Mathlib and per-file dumps,
  the first tokens, filing and tokens computed from the record equal what real Lean stored. The
  dump has a definition for every parser-typed constant of the toolchain, and the information
  compiled for each of the 631 `Parser`/`TrailingParser` constants equals real Lean's
  (`tests/parser_info_lean.rs`).
- The fixtures of the engine study (task 1.5) in `tests/fixtures/study/`: 49 real-Lean test files,
  our own text, with Lean's answers to them (expected trees and parser states of 1,436 commands,
  526 category-parse probes, 27 token probes, 27 documentation probes, the output of direct calls
  of parser functions). Their trees read through `canon`, their states resolve against the
  shipped grammar, and the leaves of every tree read back through the token reader; they are the
  inputs of the engine's gate. `MANIFEST.tsv` there says where each file comes from and how it is
  regenerated (`OXILEAN_LEAN_BIN` reruns real Lean on them). The 14 files that need Mathlib or
  Qq (class C) are kept outside the repository and checked the same way with Mathlib's grammar
  (`tests/study_mathlib.rs`, `OXILEAN_STUDY_MATHLIB_ROOT`).
- The toolchain grammar (`import Lean, Lake`, format 2) is shipped in `data/` and compiled into the
  library (`grammar::embedded`), with the builtin token table the module header is parsed with
  (`core.builtin-tokens.txt`, dumped from the toolchain and equal to what real Lean prints) and
  the signatures of its parser-typed constants (`core.signatures.jsonl`: parameters with their
  defaults, scalar values), which the evaluator of parser-typed definitions reads,
  and with the coercions between the types of quoted syntax (`core.syntax-coercions.tsv`), which the
  rule for the antiquotations of a template reads; Mathlib's grammar is not shipped.
- The registry of the natives (`native::registry`, W10 step 0): every hand-written parser and
  every primitive whose function is in `native` is declared once in the module of its family
  (`comment`, `interp`, `crossref`, `script`, `html`, `verso`, `verso_quot`, `toml`) with its
  specification, Lean source, information and function, and is either ported, ported in part (a
  sub-function not ported yet is the named gap of the native with the part in its own column)
  or not ported (its named gap). All eight families are in the registry (steps S0a1, S0a2):
  `comment` ported, and since the merges of their tracks `interp` (the primitive
  `interpolatedStrNoAntiquot` and the function map `interpolatedStrFn`), `html` (its six
  natives), `crossref` (its seven natives), `script` (`scriptParser`), `verso_quot` (its
  34 natives) and `verso` (the native `versoCommentBody` and its 18 function maps); the 26
  natives and 3 function maps (`ParserFn → ParserFn` constants of real Lean's list) of `toml`
  declared and not ported yet. `grammar::NATIVES` holds
  only the 74 primitives the engine implements itself.
- The helpers every native track uses (W10 step S0b): nested runs as Lean's `ParserFn.run` and
  `mkParserState` make them (`native::nested::run_nested` on a new input, `run_fresh_state` on the
  same context; the engine's own fields of the state, the nesting depth, the first gap and the
  recorded standard error, go in and come back through one function, the caches stay apart);
  the depth guard of hand-written recursion (`native::guard::native_depth_guard`, sharing the
  counter and the named `DepthLimit` of the category guard); the iterative walks that rebuild a
  tree's source information (`Syntax::map_infos`, `map_last_info`, `map_head_info`) and an
  iterative `Debug` of `Syntax` (the text `#[derive(Debug)]` gave); an antiquotation a native
  builds with `mkAntiquot` applied from one `AntiquotUse` declaration on both sides (the
  function from the toolchain's own `mkAntiquot` record, the information only where Lean's
  contains it; gate G-AQ, `tests/native_antiquot.rs`); and the planted faults of the natives
  (`EngineFault::Native { family, fault }`, asked through `native::faults::active`).
- The native oracle harness (W10 steps S0c1, S0c1b; `tests/native/harness/`, its own tests in
  `tests/native_harness.rs`): the case files of an oracle author (`cases.tsv`, the porter's
  `cases-port.tsv`), one directory per author step (`tests/fixtures/native/<family>/<step>/`),
  the generated Lean program and its replay; the one entry point of a family's replay test
  (`harness::steps::family_report`) with the label check of `branches.tsv` (an unreachable label
  is exempt only with both marks, `-unreachable` and `UNREACHABLE <reason>`) and the comparison
  of the author's `antiquots.tsv` with the registry's `AntiquotUse` constants. The case language
  writes structure values as Lean does (`{}`, `{ f := v }`, `none`, `some v`, list literals,
  `⟨a, b⟩`, `.ctor a`, `(v : T)`): the grammar's value forms `Value::Struct`, `Opt`, `List`,
  `Ctor` (generic; a field the instance does not give is absent, the port's own type applies
  Lean's default), read by a native's builder through `FnArgs::structure`, `field`, `option`,
  `list`, `ctor`; no tree of the grammar dump denotes them. A case naming a constant that has no
  port yet is counted by that constant (`Unported`); `forbid=` takes a JSON string literal for a
  token with `;`.
- The comment family's replay and the Mathlib route (W10 step S0c2). `tests/native_comment.rs`
  is the worked example of a family's replay test (its module documentation says what a family
  test must pin): the oracle author's 555 cases of `tests/fixtures/native/comment/A0/` against
  real Lean's stored answers (`cases.out`): all 555 identical since the merge of the family
  `verso` (before it 543, and 12 at the named gap of the Verso body), 91 branch labels with one exempt as unreachable, no
  antiquotation on either side. Its planted fault is `tests/native_comment_faults.rs` (one
  message swapped changes exactly the 40 cases whose answer has a `commentBody` node over
  `missing`). The variables of the native oracles: `OXILEAN_NATIVE_ORACLES` (the corpus-side
  root of the answers of the Mathlib families `crossref` and `script`,
  `<root>/<family>/<author step>/cases.out`; without it their cases are counted under one named
  skip), `OXILEAN_MATHLIB_LEAN` (a real `lean` that finds Mathlib's built modules, to
  regenerate a Mathlib family's answers; a toolchain family uses `OXILEAN_LEAN_BIN`),
  `OXILEAN_NATIVE_CASES` (the step directory the generator `native_program_writes` of
  `tests/native_harness.rs` writes `cases.lean` into), a new use of `OXILEAN_MODORDER_ROOT`
  (the module graph: a `grammar=mathlib` case of a Mathlib family runs in the environment of its
  family's program; without it such a case is counted under a named skip) and a new use of
  `OXILEAN_GRAMMAR_ROOT`
  (a case flagged `grammar=mathlib` is evaluated with Mathlib's grammar layer, and counted
  under its own named skip without it). The fixture layout is one directory per author step,
  `tests/fixtures/native/<family>/<author step>/`: the author's `cases.tsv`, `branches.tsv`,
  `antiquots.tsv` verbatim, the generated `cases.lean`, real Lean's `cases.out` and the
  porter's `cases-port.tsv`. In the case language a start position is any number (Lean's
  `setPos`), and a Lean function that is neither a native nor a constant of the grammar data is
  a **helper**: declared once in its family's `helpers` list of the registry
  (`native::registry::HelperDef`: Lean name, also a mangled private one, Lean `file:line`, a
  builder from `FnArgs`), found by the harness's evaluator like any constant and reached by
  nothing else in the crate (gate G-REG, `registry_helpers_are_closed`).
  `InputContext::mk_input_context` is Lean's `mkInputContext` (the text after `crlfToLf`, the
  end position carried over by line and column); `InputContext::new` stays `InputContext.mk`.
  The planted fault of gate G-NOCHANGE, a native that is not ported declared as if it were
  (`crossref`/`stacks-tag-ported`), was `fault_native_stacks_tag_ported` of
  `tests/gold_context.rs`, with its unit-size check in `tests/native_crossref_faults.rs`; the
  merge of the family `crossref` ported its host and removed both (the per-merge gate G-BASE
  replaces the no-change pass).
- The case language completed a second time (W10 step S0e). **Character predicates**: a case
  passes a `Char → Bool` to a function of the token reader (`takeWhileFn`, `takeWhile1Fn`,
  `takeUntilFn`, `satisfyFn`) or to a helper; there is one reading of such a value,
  `native::registry::char_predicate` (`FnArgs::char_pred` in a builder), over three sources:
  the predicates of Lean's `Char` (`registry::CHAR_PREDICATES`: `Char.isWhitespace`,
  `Char.isAlpha`, `Char.isDigit`, compared with real Lean over all 1,112,064 Unicode scalar
  values, `tests/native/harness/fixtures/char_predicates/`), the `Char → Bool` function values
  of the grammar data by their id (the private predicates of `Lean.Html.Syntax`), and a
  predicate a family ports and **declares**: a `HelperDef` whose builder returns
  `registry::predicate(a, f)` (the value form `Value::CharPred`, which neither the compiler
  nor the engine takes; closed like every helper, and no helper may be named like a predicate
  of Lean's `Char`). A predicate without a declaration makes its case `Unported` by the
  predicate's name. **Names**: a quote after an identifier character belongs to the name, as in
  Lean's tokenizer (`…Lean.Doc.Parser.atomicFn'`; a quote anywhere else starts a character
  literal), and a component in guillemets is one piece whatever it contains
  (`Lean.Html.Syntax.«html%»`, `«term_::_»`); the generated Lean program keeps the text the
  case wrote. **`end=`** is a byte position of the given text, at most its length; Lean's
  `mkInputContext` carries it over by line and column, so an end after a `\r\n` moves left with
  the text, an end between `\r` and `\n` becomes the position after the line break, and an end
  inside a character becomes the end of the whole text
  (`InputContext::mk_input_context` does the same: 15 cases of the self-check against real
  Lean). An end past the text is refused by the case reader with the reason: Lean's function
  takes a proof of `endPos ≤ input.rawEndPos`, so real Lean has no answer for such a case.
- The native family `interp` (W10 track T-interp, step I1; merged 2026-12-08): interpolated
  strings, `interpolatedStrFn` (Lean's local recursive `parse` as a loop) and
  `interpolatedStrNoAntiquot` (`Lean/Parser/StrInterpolation.lean:14-61`) in `native::interp`.
  `tests/native_interp.rs` replays the oracle author's 948 cases of
  `tests/fixtures/native/interp/AI1/` against real Lean's stored answers: 940 identical, 8 at
  the engine's named depth gap (`depth limit`: 160 nested term levels; Lean has no limit), 110
  branch labels with one exempt as unreachable, no antiquotation of its own (the one of
  `interpolatedStr` is grammar data). Its four planted faults, in
  `tests/native_interp_faults.rs`, each break exactly the cases written before the run: the
  node built when the term fails (`node-on-term-error`, the design's required one), the closing
  brace not checked (`brace-not-required`), `\{` not quotable (`brace-not-quotable`), the chunk
  after `}` starting one character late (`chunk-after-brace`). With the port the study fixtures
  lose their 68 listed gaps of `interpolatedStrNoAntiquot` (commands 1,184 identical / 252 at a
  gap, probes 566 / 14), the W9 edge oracles and edge study theirs (2 and 7: 244 cases and 1,357
  commands identical), and the engine's oracle coverage counts the family's cases for its
  `Native` primitive. The pass over the gold dump after the last merge
  of wave W10 is done; its figures are at the head of this section.
- The native family `html` (W10 track T-html, step H1; merged 2026-12-08): the six natives of
  `Lean/Data/Html/Syntax.lean` in `native::html`, all ported: `rawSymbol`, `text`, `comment`,
  the private `parseFirstMany`, `contentWith` (its antiquotation `mkAntiquot "content"
  contentKind` applied at quotation depth > 0, and in its information) and `content`; the
  private `contentItemFn` is a helper of the family (its element arm evaluates the toolchain's
  `element`, its interpolation arm `interpMany <|> interp`, under the native depth guard).
  `tests/native_html.rs` replays the oracle author's 1,163 cases of
  `tests/fixtures/native/html/AH1/` against real Lean's stored answers: 1,146 identical, 17 at
  the engine's named depth gap (`depth limit`: elements nested deeper than 160 levels; Lean has
  no limit), 133 branch labels with none exempt, the antiquotation of `contentWith` equal to the
  author's row. Its six planted faults (`raw-symbol-end-unchecked`, `text-message-swapped`,
  `comment-bang-gt-allowed`, `pfm-eoi-expected-dropped`, `quot-depth-dropped`,
  `item-message-swapped`) and the removed depth guard are in `tests/native_html_faults.rs`, each
  breaking the cases written before its run. With the merge the case language fills Lean's
  default arguments of a toolchain constant from the signature dump (`rawSymbol "<"` is
  `rawSymbol "<" false ["'<'"]`), reads the escape `\r` as Lean does, and a native's parameter
  of type `ParserFn` takes a parser function (`ParamKind::ParserFn`).
- The native family `crossref` (W10 track T-xref, steps X1 and X2; merged 2026-12-08): the
  functions of Mathlib's six cross-reference identifiers in `native::crossref`
  (`Mathlib/Tactic/CrossRefAttribute.lean`: `stacksTagFn`, `wikidataIdFn`, `lmfdbIdFn`,
  `pibaseIdFn`, `dlmfIdFn`, `oeisIdFn` with the private `isOeisId`; the natives
  `Mathlib.CrossRef.<x>NoAntiquot` ported, their wrappers `<x>Parser` grammar data) and
  ProofWidgets' `jsxText` (ported, its antiquotation `mkAntiquot "jsxText" …` applied by
  `withAntiquot` and in its information); nothing of the family is ported in part or not
  ported. `tests/native_crossref.rs` replays the oracle authors' cases against real Lean's
  answers, which for this Mathlib family are corpus side (`OXILEAN_NATIVE_ORACLES`; the
  `grammar=mathlib` cases also need `OXILEAN_GRAMMAR_ROOT`; `answers_regenerate` reruns Lean
  with Mathlib through `OXILEAN_MATHLIB_LEAN`): `crossref/AX1` 4,377 cases identical, 106
  branch labels; `crossref/AX2` 900 cases, 893 identical and 7 at the engine's named depth gap
  (antiquotations nested 160 levels and deeper; identical with the limit raised), 54 labels with
  5 exempt as unreachable, the antiquotation of `jsxText` equal to the author's row. Its seven
  planted faults (`<x>-one-more` for each identifier and `jsx-text-allow-dollar`) are in
  `tests/native_crossref_faults.rs`, each breaking exactly the cases written before its run.
- The native family `script` (W10 track T-script, step P1; merged 2026-12-08): Mathlib's
  `scriptParser` in `native::script` (`Mathlib/Util/Superscript.lean`: `satisfyTokensFn`,
  `partitionPoint`, `scriptFnNoAntiquot` with the alignment of the inner tree, the nested run on
  the un-superscripted text), ported, its antiquotation applied in its function only (as in
  Lean), and the helper `mkMapping` (with Lean's panic of a failed `assert!` on the case's
  standard error). `tests/native_script.rs` replays the oracle author's and the porter's cases
  against real Lean with Mathlib (`OXILEAN_NATIVE_ORACLES`; the `grammar=mathlib` cases also need
  `OXILEAN_GRAMMAR_ROOT` and `OXILEAN_MODORDER_ROOT`): `script/AP1` 538 cases, 534 identical and
  4 at the engine's named depth gap (160 nested parentheses in a superscript), 86 labels with 4
  exempt, the 14 lines Lean prints on standard error recorded. Its two planted faults
  (`align-off-by-one`, and step 0's `shares-cache` on its collision cases) are in
  `tests/native_script_faults.rs`. Shared edits of the merge: the case language resolves
  Mathlib's `mapping` records; a `grammar=mathlib` case of a Mathlib family runs in the
  environment of its family's program (`import Lean` and its modules, Lean's module order from
  `OXILEAN_MODORDER_ROOT`); the position rules of the corpus pass have the exception class
  `SCRIPT_MAPPED` (an atom of a superscript keeps its normal value at the special characters'
  positions, `Superscript.lean:168-171`).
- The native family `verso_quot` (W10 track T-vquot, steps Q1 and Q2; merged 2026-12-08): the
  34 hand-written parsers of the Verso quotation grammar, `Lean/DocString/Syntax.lean`, in
  `native::verso_quot`, all ported: the private `onFirstUse`, `atomOf`, `charRun`,
  `bulletAtom`, `numberAtom`, `descItemMarker`, `inlineCode`, `metadataContentsLit` (with the
  helper `matchingDelimiterLengths`), and the two `mutual` blocks of Quot functions: `inline`,
  `block` and the 24 natives `Inline.*`, `Block.*`, `ListItem.item`, `DescItem.item`, their
  recursion under the native depth guard, the toolchain's `many`, `many1`, `optional` applied
  through the environment's parser alias table. Their 28 antiquotations are applied in the
  functions only, as in Lean (the information stays empty). `tests/native_verso_quot.rs`
  replays the oracle author's cases against real Lean's stored answers: `verso_quot/AQ1` 3,223
  cases, 3,219 identical and 4 at the engine's named depth gap, 234 labels; `verso_quot/AQ2`
  5,868 cases, 5,816 identical and 52 at the depth gap (quotations and lists nested 160 levels
  and deeper; Lean has no limit), 345 labels; none exempt. The depth rule of a native level
  (decision N3.5, amended at this merge): 160 levels of the deepest native recursion stay inside
  a 2 MiB stack in a debug build (the `role` level, at most 8,566 bytes, uses 65 %). Its 36
  planted faults (one per native, the antiquotation of each dropped, `%%%` left out of the token
  table, `atomic` dropped, …) are in `tests/native_verso_quot_faults.rs`.
- The native family `verso` (W10 track T-verso, steps V1a, V1b, V1c, V2, V3a, V3b, V4, V5;
  merged 2026-12-08): the Verso documentation parser of `Lean/DocString/Parser.lean` in
  `native::verso`, all ported: the native `versoCommentBody` (`Term.lean:115-120`) and its 18
  function maps, the document, block and inline functions with their helpers declared in the
  registry (the harness applies a function map to its argument, takes `p.fn` of a parser and
  knows the builders of `Lean.Parser` the cases name), the mutual recursion of blocks and
  inlines under the native depth guard. `tests/native_verso.rs` replays the oracle author's
  cases of the steps `AV1a`-`AV5` (`tests/fixtures/native/verso/`) against real Lean's stored
  answers: every case identical except 160 at the named depth limit of the native guard (11 in
  `AV2`, 3 in `AV3a`, 57 in `AV3b`, 89 in `AV4`; Lean has no limit). The case language reads
  a natural of any size (`v1b-ci-huge-nat`, `checkIndent 123456789012345678901234567890`:
  `Value::BigNat`, and the ports whose Lean parameter is a `Nat` take `registry::NatArg`,
  saturated at the word for comparisons and printed exactly where Lean prints it) and knows
  the node kinds of Lean's prelude (`nullKind`, `av2-vcb-top-emptynull`); the harness's own
  tests hide a family of the registry for a thread (`hiding_families`, the counterpart of
  `with_families`) to set up "no family declares it". The depth rule (decision N3.5): 160 levels of the
  deepest Verso recursion (an unordered list item, at most 10,136 bytes per level in a debug
  build) use 77 % of a 2 MiB stack. Its 86 planted faults are in
  `tests/native_verso_faults.rs`. With the merge `orelseFnCore` reads the stack's top only behind
  its short-circuit test, as the compiled Lean does, and the engine's pinned gaps at
  `versoCommentBody` are gone (gold pass, study fixtures, engine oracles).
- Declared and documented, not ported: the `toml` family of `native`
  (Lake's TOML parsers, which no Mathlib command reaches; the other seven families are ported) and the rest of the module layer
  (the environment model is implemented, see above; the mode-G driver gives every entry the
  parser information and the engine's function the compiler computes from its record).
  The rustdoc of every module says what belongs there.
- The record types in `grammar` are the specification of the grammar dump, format version 2.
- Mode N, reading a `.lean` file from its text alone (W11, step S1: the state after the header):
  `frontend::header::HeaderState::build` gives Lean's parser state after a header that imports
  toolchain modules, `module`, `public`, `meta` and `import all` included: the builtin part in
  every file, the modules whose data the file loads in Lean's module order, nothing of a module a
  `module` file reaches only through a private import. The toolchain's import edges
  (`data/core.imports.jsonl`, 2,657 modules, dumped by `grammardump imports`) and its
  declarations (`data/core.decls.txt`, 233,739 constants front-coded in 4.1 MB) are shipped.
  Equal to real Lean on 31 header probes written for it (messages, module order with every
  module's flags, categories, tokens, kinds; `tests/frontend_header_lean.rs`), and on the 152
  gold files whose imports are all toolchain modules.
- Mode N, the driver (W11, step S2): `frontend::Frontend::parse_file` reads a whole file whose
  imports are toolchain modules, command by command, each in the state the commands before it
  left (scopes, options, namespaces, `open`, and the file's own `syntax`, `notation`, `macro`,
  `declare_syntax_cat` and parser attributes, global, scoped and local, on a port of Lean's
  `ScopedEnvExtension.StateStack`, `env::stack::ParserStateStack`). Every snapshot is kept, so a
  command can be parsed again from the one before it. A command whose effect the driver does not
  know (a command the file defines itself with `macro`, `notation` or `elab`) is named in the
  snapshot, and that reason is carried to the end of the file. Equal to real Lean on 46 files
  written for it (`tests/frontend_files_lean.rs`, gate G-N0): 46 headers identical, and of the
  1,357 commands 1,314 parsed in a known state and identical in tree, parse messages, end
  position and range, none different (until step S2b's entry 6, `w9c_c06_pdef` #25 differed: an
  in-file `ParserDescr` term was not evaluated) and 43 after a command the file defines
  itself that the driver cannot follow (carried under a named cause; at the end of S2 it was 1,275
  identical, none different and 82 carried); and on the 152 gold files whose imports are toolchain
  modules (`tests/frontend_files_gold.rs`, ignored: all 2,178 commands identical, with their
  ranges and the state each was parsed in, 8 of them under 2 named gaps).
- Mode N, file-defined commands and the module system (W11, step S2b): the commands a file
  defines with `macro` and a quotation are expanded as Lean expands them
  (`command::cmd_macro`), the file's own `macro_rules`, `elab_rules` and elaborator attributes
  for imported command kinds are followed or named as gaps, and a command without any
  elaborator gets Lean's error with a known state. In a `module` file, a command Lean elaborates
  with exporting on (a non-local `syntax`, and `macro`, `notation` and the other commands that
  expand into one) resolves parser constants and categories in the public part of the
  environment: those of a module imported without `public` are hidden, as in Lean ("unknown
  category `c`, must be imported publicly"; checked against real Lean on the four `module`
  fixtures `s2b_m01` to `s2b_m04`). Equal to real Lean on 10 fixtures written for it: 10 headers
  and 157 commands, 153 of them in a known state, all identical, and 4 carried.

- Mode N, module summaries (W11, step S3): `frontend::summary::ModuleSummary` is what a module
  gives its importers by Lean's export rules (global and scoped parser entries with their trees,
  categories, parser-typed constants and their definitions, aliases, namespaces, declarations,
  `export` aliases, its own header), read and written as JSON. `frontend::layered::Layered` puts
  summaries a caller supplies over the shipped toolchain (whose modules are summaries made from
  the shipped records), and `Frontend::new(source)` reads a file that imports such modules with
  their exports in force. The state after a header is cached by what determines it
  (`frontend::cache::HeaderStateCache`, re-stamped with the file's times; proven equal to a fresh
  build). With summaries made from the grammar dump's records, the state after the header of all
  9,308 gold files equals gold's (tokens, kinds, categories), and their import lines read from
  the source equal gold's header (`tests/mode_n_headers.rs`, gate G-B1, ignored).

- Robustness (W10 review, `tests/robust_mutation.rs`): fixed-seed mutations of the study and
  frontend fixtures and of hand-written Verso, interpolation and quotation text (truncation,
  deleted, duplicated and swapped spans, inserted special characters, runs of one opener) go through
  `Frontend::parse_file` on a 2 MiB thread, the `html` and `crossref` parsers are run directly the
  same way, and the scope commands are read in odd forms; the assertions are no panic, no stack
  overflow, no input over the time bound, and the driver's invariants (the commands cover the file,
  each advances, every position lies inside the text or, as in Lean, one byte past it: see
  "Positions" below). The default tests run fixed sets that are the same on every machine, not
  as many inputs as fit into a time: the first 718 inputs of the driver's fixed-seed sequence (716
  run; positions 426 and 614 are instances of R1, skipped and kept as an ignored case), the first
  664 of the scope battery's 16,092 shuffled combinations, all 5,732 direct inputs, and 180 of the
  185 deep nesting cases (five skipped and kept as ignored cases D1 and D2); alone in a debug
  build the driver test takes about 43 s, the scope test 35 s and the deep test 18 s, and a
  wall-clock deadline of 10 minutes is only a hard failure, never what ends a set. The
  ten-minute runs (`*_long`) stay time-bounded and are `#[ignore]`d. A run of `$(` is exponential in the parse, in real Lean as well (named case
  `h1_dollar_paren_run_is_exponential`, ignored); a run of unclosed `namespace A` lines is slower
  than linear (R1, `r1_nested_namespace_run_is_slower_than_linear` and
  `r1_default_driver_inputs_426_614`, ignored); 2,000 nested list lines take 8 s and a run of
  `{r}[` openers about 2 s each at depths 159, 161, 330 and 2,000 (D1 and D2, ignored).

## Parsing a `.lean` file

```rust
use oxilean_syntax::canon::print;
use oxilean_syntax::frontend::{FileConfig, Frontend};

// The toolchain's grammar, declarations and module graph, shipped with the crate.
let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
let text = "\
import Lean
namespace Demo
scoped notation:65 a \" <+> \" b => a + b
def x := 1 <+> 2
end Demo
";
let out = frontend.parse_file(text, &FileConfig::plain("Demo.lean"));
// The header, then one step per command (the last is the end of the input).
assert_eq!(out.commands.len(), 5);
for step in &out.commands {
    assert!(step.output.messages.is_empty());
    // `None`: the state after the command is the one Lean computes.
    assert!(step.after.unknown.is_none());
}
// `def x` is read with the scoped notation in force.
assert!(print(&out.commands[2].output.syntax).contains("\"<+>\""));
// Every snapshot is kept: parse `def x` again from the one before it.
let input = oxilean_syntax::parser::InputContext::new(text, "Demo.lean");
let again = frontend.command(&input, &out.commands[1].after, &FileConfig::plain("Demo.lean"));
assert_eq!(print(&again.output.syntax), print(&out.commands[2].output.syntax));
```

### Positions

The positions of the output are Lean's own byte offsets into the text **after `crlf_to_lf`**
(`mkInputContext`: a `\r\n` becomes `\n`; `FileOutput::text_len` is that text's length). When the
text ends inside an unterminated block comment or string literal, a command end, a message
position and the range of the end-of-input command can be the text length **plus one**: Lean's
`String.next` at the end of the text adds the size of the default character (one byte), and real
Lean prints the same line and column (`def ok1 := 1\n/-` gives `2:1: error: unterminated
comment` in both). The positions are not changed, so a consumer that slices the text by one
must clamp it first, with `FileOutput::clamped_byte_offset` (or `clamped_command_end` for the end
of a command): the result is at most `text_len` and on a character boundary.

```rust
use oxilean_syntax::frontend::{FileConfig, Frontend};

let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
let text = "def ok := 1\n/-";
let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
let end = out.commands[0].output.state.pos;
assert_eq!(end.byte_idx(), text.len() + 1); // Lean's position, one past the end
assert_eq!(&text[..out.clamped_byte_offset(end)], text); // safe to slice by
```

(`tests/frontend_positions.rs`: the eight truncated inputs of the W10 review, finding P1, sliced
by the accessor.)

## Mode N: what is not done, and known limits

What works: `Frontend::toolchain()?.parse_file(text, &FileConfig::plain(name))` for a file whose
imports are toolchain modules; the import graph of 2,657 modules and the declaration names ship as data;
header states equal to real Lean on 152 gold files; 2,178 of 2,178 commands of those
toolchain-only gold files identical; the `macro` and `notation` commands a file defines itself;
the visibility rules of `module` files for imported parsers and categories and for the file's
own declarations (`public section`, `public` / `private`, private by default; fixture
`s2b_m05_own_visibility`, 59 commands answered by real Lean); the scopes of a namespaced
declaration (`expandNamespacedDeclaration`, `end_local_scope`); the `meta` check of the file's
own parser declarations; the observer path equal to the wrapper path on 2,933 of 2,933 census
commands (G-OBS, `tests/frontend_observer_gate.rs`); the 13 parser-name check messages of the
S2b fixtures equal to real Lean's, text for text (G-MSG).

Not done (from the reports of steps S2, S2b, S3, S4 and S4b of wave W11):

- Toolchain command kinds (step S4f, entry 1): every kind of `data/core.cmdkinds.jsonl` (188,
  keyed by the node kind as parsed) has one decision in the crate-private table
  `frontend::decisions`, checked against the data both ways. A toolchain kind without a handler
  is no longer taken as a command without effect: the carriers (`#guard_msgs in`,
  `#guard_panic in`, `#info_trees in`, `#time`, `#with_exporting` outside `module` files,
  `without_check_deprecated`) have their carried command elaborated in place, with
  `elabCommandTopLevel`'s own quotation context where Lean uses it (real Lean on
  `tests/fixtures/frontend/toolchain_kinds/`); the code runners (`#eval`, `run_cmd`,
  `run_elab`, `run_meta`, …) are `ElabCommandEffectUnknown` unless the caller's measured list
  names the kind (`deriving instance` was one of them until step S4s; since then it is decided
  by a rule of the text, see the S4s item below); Lake's DSL outside the `lake` binary gives Lean's
  "elaboration function … has not been implemented". The toolchain's `register_option` is
  expanded by a hand port of its definition (step S4g, entry 2: its checks, Lean's two error
  texts, `declWithDeprecation`, the identifiers of its quotations with Lean's preresolved
  constants; real Lean on `ImpR.Opt`, `ImpR.OptDep` and three importers): the option's name is
  declared, and its initializer `Lean.Option.register` with pure arguments is of the closed set
  of the initializer check. Its two errors (a `deprecation?` field) are the named gap
  `MacroNotExpanded` (Lean declares nothing and logs the error; the port does not report the
  message). The toolchain's elaborator `register_linter_set` (`Lean/Linter/Sets.lean`, lines
  32-38) is ported the same way (decision `ElabExpanded`): it elaborates
  `$[$doc?]? meta initialize $name : Lean.Option Bool ← Lean.Linter.registerSet …` with the
  command's own macro scope, the set's name is declared, and `Lean.Linter.registerSet` is of the
  closed set (real Lean on `ImpR.LinterSet` and `u_linter_set`). Not done: the other toolchain macros that declare or register
  (`declare_config_elab`, `simproc`, `unif_hint`, `register_try_tactic`, `register_simp_attr`
  and the other `register_*_attr` commands, `register_builtin_option`, …) are not ported and
  stay `MacroNotExpanded`, and through `ImportedSummaryPartial` every importer of such a file is
  carried; `#with_exporting` in a `module` file is a named gap.
- Macro scope numbers (step S4d, entry 1): Lean's `nextMacroScope` is counted for every step
  the tracker follows (nested expansions, `… in`, null nodes, macro entries tried); after an
  elaborator whose own scope use the port does not count (a declaration, any leaf) a later
  hygienic registration in the same command is the named gap `MacroScopeUnknown` (real Lean's
  `_hyg.9` in `s_leaf`; the declaration elaborators' own `withInitQuotContext` would make a
  plain `def` count 0 there, not yet ported). The corpus has no such row (full run of S4d:
  353,779 known identical, 0 different, 89,459 carried, 0 `MacroScopeUnknown`).
- The file's own macro and elaborator entries (step S4d, entry 2 (a)) follow Lean's scope
  levels (since step S4w, part B, also behind `end_local_scope` and with the activation of
  namespaces): a local entry and an erasure (`attribute [-command_elab] f`) end with
  their section or namespace (`tests/frontend_rule_entries_lean.rs`, six files answered by real Lean). A scoped
  entry is in force where its namespace is active. Not done: an erasure of a constant of the toolchain or of an import, or of an own entry whose
  constant the port does not know (the generated definition of a `macro`, `elab` or
  `notation`), is the named gap `ElabCommandEffectUnknown`, because summaries do not record the
  entries' constants. Mathlib's `suppress_compilation` (a `macro` whose `do` block returns two
  `attribute [local …]` commands, then a quotation-pattern elaborator for declarations) is still
  `MacroNotExpanded`: 89,444 of the 89,459 carried rows of the full run.
- `match` on syntax quotations (step S4e, entry 1 (a)): `command::match_syntax::SyntaxMatch`
  ports Lean's pattern compiler (`getHeadInfo`, `compileStxMatch`, `deduplicate`,
  `Lean/Elab/Quotation.lean:262-590`) as a decision tree over the patterns' own trees: which
  alternative runs and its bindings, and what Lean decides when it elaborates the definition
  (redundant alternatives, and the definitions Lean refuses because a floated quotation or
  "unsupported syntax" throw is never called: "typeclass instance problem is stuck"). Checked
  against real Lean on 10 files (`tests/command_match_syntax_lean.rs`: 79 uses, 15
  `macro_rules` and 2 `fun` definitions, Mathlib's five declaration shapes and its notation shape under own names).
- Command macros written as Lean code (`@[macro k] def f : Macro := …`, `attribute [macro k] f`):
  steps S4c and S4e ran the bodies of a closed set of Lean functions, here and in importers;
  since step S4w, part B, none is run. Lean runs such a function wherever it meets a
  node of the kind (a term, a tactic, a `do` element, a stored tactic, a template), and what it
  makes there no question of the port was asked about (real Lean on
  `tests/frontend_macro_code_lean.rs`: an earlier form called such files known). Every
  entry of the `macro` attribute outside the toolchain is user code in force (`UserCodeInForce`)
  at its attribute and at the header of every importer. An attribute can also be MADE by a rule
  (`macro_rules | `(attr| zzat $k) => `(attr| macro $k)`: Lean expands an attribute before it
  names it), where no `macro` is written and at a place that was asked before the rule was in
  force; so a rule that makes an attribute is itself user code in force, at its own command,
  unless it makes exactly one written attribute that evaluates nothing of the user (`(attr|
  inline)`; `usercode::rule_attrs`, real Lean on `tests/frontend_rule_attributes_lean.rs`).
  An attribute written in no instance (inside another attribute, in the argument of a term), or a
  term of a kind from outside the toolchain whose name ends in that of an attribute that runs user
  code, is asked at the command
  that writes it: a rule can put it into an instance, and Lean does not check what a splice takes.
  `command::match_syntax` stays, with its test. Not done: `CommandElab` functions and the call of `elabDeclaration`, `$[…]` splices in
  templates, a file's own `macro_rules` with patterns (entries 1 (b) to (f) and 2 of step S4e),
  so the carried rows above are unchanged.
- Names a command writes (step S4w, part B; `tests/frontend_declared_names_lean.rs`, 23 files, and
  `tests/frontend_template_names_lean.rs`, 46 files, some in parts, and
  `tests/frontend_refused_headers_lean.rs`, 4 files; each with real Lean's answer).
  A `macro` writes its rule under the full kind `k`, and Lean resolves `k` in the current namespace
  once more: where `N.k` is a kind too, one inside an inactive parser included, the rule is refused
  as in Lean. A parser an import registered with the attribute `local` is not in its summary:
  whether the kinds inside it (inside the parser of an alias it names, too) are kinds is a named
  gap at the macro. A rule for the kind of a literal, of an identifier or of a null node is a named
  gap at the use; one for a kind Lean has without a parser (`num`, `fieldIdx`, ..), and the rule of
  a `macro`, `elab` or `notation` whose `(name := X)` is taken, or that is `scoped` outside a
  namespace (`macro`, `elab`), which Lean writes for the kind `X` though it leaves the parser out,
  is the named gap `ElabCommandEffectUnknown` at the command (where `X` is no node kind, Lean
  refuses the rule too, and the port reports that; for an `elab` whose name is taken this is read
  from Lean's source). The
  parser of `scoped syntax (name := X.c)` in `N` is scoped in `N.X`, of every command that makes a
  syntax. The name of an attribute or of a structure's field in a template loses its macro scopes.
  A declared name below `_root_` that has macro scopes or a second `_root_` is refused, with Lean's
  message. What an identifier of a template denotes where the macro is defined, the constant of the
  macro's own parser included, is recorded for the parser a `syntax`, `macro` or `elab` item names,
  for the type and the value of a definition and for the target of Batteries' `alias`: a definition
  with a parser attribute for which that differs from what the name denotes at the use is a named
  gap. The other readers of a command's text that ask what such an identifier denotes take what
  was recorded with it, and do not know it where nothing was (entry S4w-81).
  An item that is a description (of a `syntax`) is read twice, in a template and by hand: the
  definition the command writes has it as an identifier, and Lean reads that as a term
  (`Lean/Elab/Syntax.lean`, lines 220 and 481); where the definition itself (by
  the item's whole name only), a section variable or another constant may have the name there,
  the command is the named gap `CommandNotImplemented`
  (its cost: Lean takes the one of two constants whose type fits). An item whose name denotes a
  constant the port cannot read, one with macro scopes or one beside a parser or an alias of the
  name included, is the gap `UndecidedParserName`, also where the port refuses the command for
  another reason, as for an alias without its arguments. An `unsafe` description (`unsafe def d :
  ParserDescr`) is a named gap at its definition, since the kernel refuses a definition that a
  command writes with it as an item; an `unsafe` `Parser` named as such an
  item is taken, as in Lean. Also named gaps (entries S4w-97, 100, 101 and 102): an identifier of a
  parser, a description, a number, a string or a name before which Lean may have generated a nearer
  constant; an `unsafe` constant in a safe parser of the same file; and a definition `f` that Lean
  refuses because `f.eq_1`, `f.eq_def` or `f.eq_unfold` is already declared (`f.induct` or
  `f.mutual_induct` for a recursion), the definition around such a `let rec` or `where` function
  included. So is a declaration that Lean refuses, or may refuse, by what its text shows (entries
  S4w-104 to 106 and
  108): `protected` with a name of one part outside every namespace, a universe name
  written twice, already declared by `universe` or by the binders of a `variable`
  command in force, or without a use, and an `initialize` with
  `protected`, `noncomputable`, `partial` or `nonrec`.
  Where Lean may find a constant it generated first
  (an instance of `deriving`, `T.casesOn`, a function of `where`), the template is not instantiated
  (`MacroNotExpanded` at the use); for the function of an antiquotation `$(f ..)` the `macro` is
  user code in force, or, where the port finds no constant of the name and only a namespace around
  it may hold a generated one, the gap is `GeneratedNameInDoubt`.
  Not done: a parser name or the target of an `alias` that one template hands to
  another (the gap `MacroNotExpanded` at the use); a namespace or constant that a template hands to
  a second macro (`(zzopen N)`, and `zzopen n` is `open $n`) is resolved in Lean where the first
  quotation stands; the port names the gap `MacroNotExpanded` at the use.
- What a template hides and what types its antiquotations have (step S4w, part B, entries S4w-43,
  65, 70, 81 and 90; `tests/frontend_hidden_code_lean.rs`, 19 files, and
  `tests/frontend_template_places_lean.rs`, 45 files, some in parts, each with real Lean's answer).
  The search for user code goes through the terms of the antiquotations of a quotation (an escaped
  one is data, except on the right side of a macro). An `instance`, `default_instance` or `csimp`
  attribute below a definition counts for a constant that is not known. The word `autoParam` counts
  wherever it stands, except as the name of a section, a namespace or an `end`. The type of each
  antiquotation's term is compared with its place when the macro is defined: without a coercion the
  use is the gap `MacroNotExpanded`, and a coercion that puts a node around the term puts it into
  the template. The coercions are data that real Lean printed (`data/core.syntax-coercions.tsv`, 103
  lines; `tests/syntax_coercions_lean.rs` makes it again). In a `module` file a coercion counts only
  where each module whose constants it runs is exported and there for compile time. In a scope that
  is both `expose` and `meta`, the module of the instance has to be exported too; where an attribute
  of the file keeps the instance or a constant before it folded, that module has to be exported and
  there for compile time. With `allowUnsafeReducibility`, a reducibility attribute that can fold is
  a named gap at its command (a global `implicit_reducible` only on a constant that a coercion
  unfolds).
- A file's own macro and elaborator entries for a kind it did not register (a kind of the
  toolchain, even one the tracker takes apart such as `namespace`, or of an import; step S4e,
  entry 1 (b)): Lean tries them before the imports' and the toolchain's (`expandMacroImpl?`,
  `env::CommandExpander::expand_first`). The port runs none of them (Lean code, or a
  `macro_rules` with a pattern): where one is in force the command is the named gap
  `ElabCommandEffectUnknown`, also for a node nested in a command (inside an expansion or a
  rewrite of the tracker: `… in`, `mutual`, …; since step S4w, part B, the entries read there
  are those in force where the tracker reaches it), and where a leaf of the command erased the
  entry before the node, and where a nested leaf adds an entry for a kind the tracker takes apart
  (`env::context::takes_apart`; real Lean on `u_fun_foreign`, `u_fun_foreign_in`, `u_fun_foreign_in2`).
- Initializers in importers and the functions they store (step S4f, entry 1 (d); step S4h,
  entry 1): Lean runs the `[init]` declarations of every imported module (`initialize`,
  `@[init]`; not `builtin_initialize`) where `runInitAttrForMod` says so. The port follows
  `initialize` blocks (and values) made of `register_parser_alias` items, pure `let` items and
  calls of a closed set of toolchain registrations (trace classes, attributes, environment
  extensions, `IO.mkRef`, `Lean.Option.register`, `Lean.Linter.registerSet`;
  `frontend::initializers`) whose data arguments run no code but the toolchain's; any other
  initializer is recorded in the module's summary as user code (`ModuleSummary::user_code`,
  `UserCodeEntry::Initializer`, summary format 8), and an importer in which it runs is the
  named gap `UserCodeInForce` (real Lean: an `initialize` that calls `Parser.registerAlias`
  itself puts the alias in force in `u_init_alias`; `u_init_trace`, whose import registers a
  trace class, a tag extension and a reference with data arguments only, stays known). Every
  function a closed-set registration stores (a `fun`, a `·` section, a `let`-bound function, an
  identifier for a function-typed parameter or field, anything not classified) is user code
  Lean runs later: `addImportedFn` at every import, a scoped `addEntry` at `open`, an
  attribute's `add`, `getParam` or `validate` where it is applied, its `erase` at
  `attribute [-a]` (each parameter's run time with its Lean source in
  `frontend::initializers`); it is recorded as `UserCodeEntry::StoredFunction` and its
  importers are the gap `UserCodeInForce` (real Lean on the user-code decision's fixtures:
  `use_simple`, an `addImportedFn` writing the alias table; `r8_erase`, an `erase` adding a
  token; `c_use`, a scoped `addEntry` run at `open`; and `u_init_let`, `Batteries.Linter.Basic`'s
  form). In the declaring file none of it runs (Lean does not run an `initialize` there, so
  the attribute or extension does not exist in that file). What that code does is not read (it
  is the gap; the opt-in status Assumed of step S4j assumes that user code left the parser's tables alone AND declared no name or namespace that a later conclusion of the port tests, see below). No caller's answer lifts any of it (step S4m; until then
  `Frontend::with_measured_initializers`, step S4g, took the modules whose initializers a probe
  of real Lean showed adding nothing and lifted their `UserCodeEntry::Initializer` entries:
  the corpus figures "with answers" of S4h (6,507) and S4k (4,120) counted rows as known through
  those answers and are retracted; S4l's 3,809 was measured again without them in S4m and
  stands: no row of it rested on an initializer answer, its 480 rows above 3,329 rest on the
  kind answer for the toolchain `deriving` command). The probe
  (`tests/fixtures/frontend/init_probe/InitProbe.lean`, one module per process, version
  `initprobe-2`) compares every reference of the toolchain and every keyed table by pointer
  at the moment the module's initializers return; it cannot see a task an initializer started
  (real Lean on `ImpR.TaskInit` with its importer `u_task_init`: the initializer starts a task
  that registers a linter after it returned, the record shows nothing written, and Lean runs
  the linter after every command of the importer), a runtime global that is not a reference
  (the streams of `IO.setStdout`) or any later effect. Real Lean cannot enumerate what an
  initializer left running, so no record can show that nothing is in force: the function is
  removed, every `Initializer` entry of an import stays in force, and the records are evidence
  for the opt-in Assumed only (the reader `tests/mode_n/init_answers.rs` stays as documented
  tooling; `OXILEAN_MODE_N_INIT_ANSWERS` is no longer read).
- What the port computes from text against what Lean runs compiled (step S4h, entry 2, S-U0 of
  the W11 user-code decision): where the port evaluates a user's definition from its text (a
  `ParserDescr`, `Parser`, scalar or mapping constant), Lean
  evaluates the compiled constant (`mkParserOfConstantUnsafe`, at the `syntax` command and again
  in every importer). The two agree under a premise the crate names: the compiled code of a
  definition computes the value its text denotes. Lean lets them differ through
  `@[implemented_by]` and `@[extern]` (also given later by `attribute [...]` in the same module)
  and a `@[csimp]` lemma (any module, any constant, code compiled after it). Every constant a
  command handler asks about while it runs is recorded (`frontend::text_eval`), with what each
  text-evaluated constant read in turn (summary field `text_eval_deps`); a command that
  evaluates or uses such a value under a hatch in force (the closure's `text_eval_hatches` and
  the file's so far) is the named gap `TextEvaluationDiffers`, and a module whose own
  text-evaluated constant is under one at its end (`text_eval_differs`) makes every importer
  that gap at the header (format 8). Real Lean on 3 modules and 14 files
  (`tests/frontend_text_eval_lean.rs`: `implemented_by` with a safe and with an `unsafe`
  implementation, in an
  import, `extern`, `csimp` on a `String` constant a description reads, and a `csimp` lemma no
  description reads, which stays known). Not done: a description that names another
  description, an `if` or a `match` in a `Parser` definition stay "not implemented" (their
  values are not evaluated at all).
- The door table of the user-code rule (step S4i, entry 1; S-U2 of the W11 user-code decision;
  replaced in step S4k by door round six's table, sha256 `5b4f18f8…`, `mode=bounded` in
  `data/MANIFEST`): `data/doors.tsv` (embedded as `grammar::embedded::DOORS`; 376 rows: 33
  `kind … C` rows, the toolchain syntax kinds whose elaborator or macro evaluates code taken
  from the command, among them `#eval`, `run_cmd`, `#guard`, `native_decide`, `decide` with a
  test on its configuration (`optconfig-native`), `dynamicQuot` with the condition
  `quot-parser-decl` (below) and the Verso docstring body; 189 `attr` rows, one per toolchain
  attribute: 128 `R` (applying it to a constant makes Lean evaluate that constant: `term_elab`,
  `macro`, `delab`, `simprocAttr`, `widget_module`, `init`, `doc_block_md`, `doc_inline_md`,
  `code_action_provider`, …; 45 of them `R undecided`, the safe default where no hand row
  decides), 10 `R-if-simproc` (`simp`, `seval` and the simp sets: R only for a simproc
  declaration), 51 `N`, each `attrnot:<source>` (decided by reading the registration; the only
  `N` form since round six: `inherit_doc`, `tactic_alt`, `pp_nodot`, `defeq`, `backward_defeq`,
  `univ_out_params`, `cbv_eval`, `cbv_opaque`, … are among them); 123 `reg` rows, the function
  fields of the toolchain's registration functions with the times Lean runs them; 31 `site`
  rows, the evaluation sites a declaration form feeds: `decl:autoParam`, `decl:parserDescr`,
  `decl:deprecatedSyntax`, `decl:simproc`, the renderers of `doc_block_md` / `doc_inline_md`,
  …, with the time `parse` for `addBuiltinParser`). Computed from the compiled IR of the
  toolchain by `tools/lean-grammar-dump` (`grammardump doors --reg-search bounded`, the
  default; `GD/Doors.lean` and the other `GD/Doors*.lean` modules, hand files in
  `tools/lean-grammar-dump/doors/`, each hand row with its Lean source line;
  `doors/run-doors.sh`, which passes `--reg-search ${REG_SEARCH:-bounded}`), regenerated byte
  for byte by the ignored test `doors_table_regenerates` (`tests/doors_table.rs`: exit 0, the
  table equal to the crate file, the report's `PREMISE` lines REG-BOUND, BOUNDS and RSITE, and
  the fifteen planted gates of the door rounds failing the run; `OXILEAN_DOORS_GATES`, a
  comma-separated list of gate names with `regen` among them, runs only those). The always-on tests check one
  row per attribute, `N` rows only as `attrnot:<source>`, the fifth column of a kind row, the
  times of a site row and the sha256 against `data/MANIFEST`. In this table `simp`, `decide` without
  configuration, `omega`, `grind`, `by`, `#check`, `#reduce` and `#synth` are not doors.
  **The table is PROVISIONAL.** It rests on: P1 (the compiled code of a constant outside the
  toolchain runs only through an evaluation primitive: `evalConst`, `evalConstCheck`, the init
  runners, `lean --run`); the cut graph (the keyed tables of elaborators and macros are not
  followed from their readers) and its 62 registry decisions (40 followed, 22 cut); registries and
  their writers found through two helper levels only; "no row" established for kind names that
  are closed literals in the toolchain's compiled code, not for kind names that toolchain code
  builds from data (the value level of the tool is unfinished and off); syntax built by the
  printer is never elaborated; atomic and pseudo kind literals are kind tests; the `N` hand rows
  rest on reading each registration (until round six `cbv_eval` and `cbv_opaque` were
  `no-site-reachable` rows; they are `attrnot` rows now, finding K4 of the door rounds); the
  registry search is bounded (premise REG-BOUND; the fixpoint search, `--reg-search fixpoint`,
  is shelved). A later round of the door table replaces the data file. The premises as door
  round six names them (`w11-doors-work/workflow-result-r6b.json`, step S4l): P1, REG-BOUND,
  ATTRNOT, ATTREDGE, K1, K3, QPD, STRCAT, SUMMARY, PP, KL; the driver adds INIT-REFS (step S4l:
  the process-wide state toolchain code of an initializer can write is the toolchain's
  references and keyed tables) and the completeness of the declarations a summary records
  (the parser-constant classes of S4l, entry 2).
- The condition `quot-parser-decl` of `Lean.Parser.Term.dynamicQuot` (step S4k;
  `Lean/Parser/Extension.lean:794-864`, audit `audit-cost/REPORT.md` (d), checker C6-4): a
  quotation `` `(p| …) `` evaluates user code only when Lean's `resolveParserNameCore` (a syntax
  category first, then global names whose declared type is one of the four parser types, then
  a parser alias; ambiguous or unknown names are parse errors) gives exactly one constant that
  is not a toolchain constant. A description (`ParserDescr`) the port evaluates from the text
  falls under `TextEvaluationDiffers`, except that Lean's `compileParserDescr` evaluates the
  compiled constant a `ParserDescr.parser n` names: a description whose value read (its
  text-evaluation record of step S4h, file or summary) a `Parser` constant outside the
  toolchain is the door, named by that constant, and a description without such a record is
  the door too (where the port cannot decide, the answer is C; real Lean: `dq6_descr_parser`).
  A private compiled parser of an imported module counts as well: the importer's constant
  table keeps the imported modules' private names (only the public view of a `module` file
  drops them), so a description of the module that names it is a door in the importer (unit
  test `quot_parser_decl_through_an_imported_private_parser`).
  The engine reports each constant its `parserOfStackFn`
  evaluates (`ParserEnv::note_parser_of_stack_eval`), and the driver marks such a command with
  `EngineGap::UserCodeAtParse` (its own tree is not claimed: the user parser built it) and the
  state after it `UserCodeRunAt { kind: dynamicQuot }` (Assumed under the opt-in). A quotation
  that an expansion produced is never parsed again and is no door by this row. Real Lean on 25
  files and 1 module, every one listed (`tests/frontend_usercode_lean.rs`, `dq_*`, `dq6_*`, `ih_*`,
  `ih7_two_module`, `attr_tactic_alt`, `attr_defeq`).
- What step S4k changed, and what is still wider than Lean (named, with counts of the full
  runs of S4j): the door table of round six frees `inherit_doc` (the first cause of 13,096 rows
  with the measured answers), `tactic_alt` (11,307), `tactic_name`, `tactic_tag`, `pp_nodot`,
  `defeq`, `backward_defeq`, `univ_out_params`, `elab_without_expected_type`, `incremental`,
  and a dynamic quotation that names no compiled user parser (94 rows, 193 through partial
  summaries). The full runs of S4k (`mode_n_corpus_run`, with `OXILEAN_MODE_N_INIT_ANSWERS`
  or `OXILEAN_MODE_N_NO_MEASURED=1`, and `OXILEAN_MODE_N_ASSUME=1` for the opt-in) give with the
  measured answers 4,120 commands identical to Lean in a known state (S4j: 3,095), 0
  different, 9,106 partial summaries; without them 3,329 (S4j: 2,984), 0 different, 9,138
  partial summaries; no command that was known before left that state, and every command that
  entered it had one of the freed causes first. Most freed commands stay carried by the next
  cause in their file (Batteries' `Congr` `elab_rules` and `LibraryNote`'s stored function
  above all). Still too wide, by name: `attr code_action_provider R` (and, by S4i's reading,
  `server_rpc_method`): its only run site is a
  request of the language server, outside mode N (D3.3), but an `attr` row names a registry
  without the times its readers run, so the driver cannot tell (of the rows S4k freed, 709
  with the measured answers, plus 208 through partial summaries, are held by it now); a `deriving C`
  clause whose class has no toolchain handler counted as a registration until step S4s (246
  rows, one file: `Cli/Basic.lean`; done since S4s: Lean's `elabDefDeriving` derives a
  definition by unfolding it and `applyDerivingHandlers` runs only handlers registered at
  initialization, `Lean/Elab/Deriving/Basic.lean:282-309`, the class without any handler gives
  Lean's error "No deriving handlers" and runs nothing; see the S4s item); the 45 `R undecided` attributes, the
  table's safe default where no hand row decides; and the Verso docstring body row where the
  port cannot tell whether `doc.verso` is set (step S4l, finding B-F7). Added by step S4l
  (finding F4 of its final check): an attribute node whose kind has any macro rule of the file
  or of an import in force is a registration, even where Lean's expansion is a toolchain
  attribute of an `N` row (the template expansion is not ported); `at_inline_macro`, where
  Lean says "Unknown attribute" and runs nothing, is counted a registration; a parser-name
  candidate or a description dependency the port cannot class (no written type, `@Parser`, an
  ascription, an imported constant the table lacks) is undecided, a door, even where Lean
  would reject it or evaluate a toolchain-equivalent constant. Added by step S4m: a
  declaration in a scope with section variables is in doubt (no constant entered: a door at a
  quotation naming it, a gap at a `syntax` naming it) when its text names a variable, even
  where one of its own binders rebinds that name; when an instance-implicit variable is in
  scope, even where instance synthesis would not use it (real Lean: `pInst : Parser` with
  `[Inhabited Nat]`); and when it holds `by`, `‹t›` or an anonymous constructor.
- What step S4l repaired (the review of S4i to S4k, rule: no row enters the known set; the
  S4k figure 4,120 known with the measured answers was WRONG: a measured answer lifted
  functions stored by registrations outside the closed set, `Mathlib.Tactic.Linter.Header`'s
  `registerStatefulLinter`, `registerGetEqnsFn`, `registerDerivingHandler`, finding A4): such
  calls are `StoredFunction` entries of the text; the initializer probe is version
  `initprobe-2` (every toolchain reference written by the module's initializers, `data` or
  `plant`; an older record answers nothing; 13 of the 80 measured modules answer, against 55);
  an attribute node whose kind has a macro rule of the file or of an import in force is a
  registration named by the kind (`elabAttr` expands the node before naming it,
  `Lean/Elab/Attributes.lean:56`; the template expansion is not ported, the wide side; since
  step S4w, part B, a rule that makes an attribute which runs user code is a gap itself);
  `simproc_pattern%` / `cbv_simproc_pattern%` declare a simproc; an identifier that may name
  `autoParam` (`@autoParam`, `_root_`, renamed, exported) is the form `autoParam`, and a rule
  whose right side holds an in-force marker is a `Rule` entry; a parser-name candidate that is
  not in the constant table and not certainly no parser (an own declaration with binders or a
  non-parser type) is a door (finding A2); a poisoned stack-evaluation log, a missing condition
  row, an import without summary in the simproc question and in the `UserCodeNotRecorded`
  scan give a gap; a dependency of a description that the constant table lacks is undecided
  (a door) when the file or a module outside the toolchain declares it. From the second
  review: the right side of `binder_predicate` is searched as the `macro_rules` right side
  `elabBinderPred` makes of it (finding R2A-F1: code there is a rule Lean runs at each use, a
  template holding a door kind is the door's rule); a summary outside the toolchain without
  `text_eval_hatches` is `UserCodeNotRecorded` (R2A-N1; `status` and `text_eval_differs` are
  trusted to come from the port's own writer); `CLOSED` is tied to the table's `reg` rows by
  a unit test (B2-F2); the registrations of environment extensions in an initializer
  (finding B2-F1, `registerPersistentEnvExtension`: their functions run inside the
  importer's import, where no answer sees them) are stored functions of the text (real Lean:
  `ImpR.InitPExt` with its importer `u_init_pext`, whose `addImportedFn` prints there; the
  stored function stays when an answer lifts the initializer; planted
  `FrontendFault::RegRowCallsIgnored`); every class of the table's `site` rows has a named
  route of the driver (an always-on unit test that names the route of each class, without
  running it, and since step S4m also fails on any new, changed or removed (site, class) pair
  of the table's 31 site rows; `attr:` classes must be `R` rows). The
  parser-constant classes read Lean's `isParser` (`Lean/Parser/Extension.lean:798-803`), which
  matches the elaborated type syntactically: a type written as an `abbrev` or a `def` equal to
  `Parser` is not a parser type (real Lean: `dq7_abbrev`, "unknown parser", nothing
  evaluated: known), and an imported constant the table lacks (`Uc.UndecP`: an `opaque` with
  `implemented_by`, a definition without a type) is undecided: a door at the quotation that
  names it (`dq7_imported`). Real Lean
  on `at_*`, `sp_b`, `sp_c_noreg`, `ap_explicit`, `ap_macro`, `Uc.ApRule` with its importer
  `ap_imported`, `bp_code`, `bp_door`, `dq7_*`, `Uc.UndecP`
  (`tests/frontend_usercode_lean.rs`), `ImpR.InitPExt` / `u_init_pext`
  (`tests/frontend_imported_rules_lean.rs`) and the seven init-probe fixtures. `SUMMARY_FORMAT` was 11 there (12 since S4n):
  the types of format 10, but `user_code` holds the entries above, so a summary of format 10
  is refused. The full runs of S4l (`mode_n_corpus_run`, as for S4k; the measured answers of
  the new probe, `OXILEAN_MODE_N_INIT_ANSWERS` set to a directory of `initprobe-2` records, or
  `OXILEAN_MODE_N_NO_MEASURED=1`; `OXILEAN_MODE_N_ASSUME=1` for the opt-in): with the measured
  answers 3,809 commands identical to Lean in a known state (S4k counted 4,120: the 311 it
  must not have counted are the rows behind `Mathlib.Tactic.Linter.Header`'s initializer),
  0 different; under the opt-in 3,809 known, 952 + 9,745 assumed (gold modes full and
  scoped; S4k 945 + 9,441), 0 different, gap 428,732; without the answers 3,329 known, 0
  different, opt-in 228 + 2,279 assumed, gap 437,402, the same rows as S4k. No row entered
  the known set; the 311 left it, each with that initializer as its first cause.
- What step S4m repaired (the final check of S4l; rule: no row enters the known set): (1) no
  measured answer about initializers gives the status Known (finding F1; the orchestrator's
  correction of 2026-12-11 to D5 of the W11 user-code decision): `Frontend::with_measured_initializers`
  is removed, every `Initializer` entry of an import stays in force, the probe records are
  evidence for the opt-in only (real Lean: `ImpR.TaskInit` with `u_task_init`, an initializer
  whose task registers a linter after it returned); the remaining caller answer,
  `Frontend::with_measured_no_effect`, gave Known only for the toolchain `deriving` command
  (until step S4s; since then that command is decided by a rule of the text and the answer
  gives Known for no command), everywhere else it sits behind user code in force and keeps a
  row Assumed under the opt-in. (2) Parser definitions under section variables (finding F2):
  the scope's variables are tracked by name (`command::pdef::vars`), and a declaration that
  names one, or sits in a scope with an instance-implicit variable, or holds `by`, `‹t›` or an
  anonymous constructor, enters no constant (Lean: the used variables become binders of the
  constant, `Lean/Elab/MutualDef.lean:595-611`, so it is no parser): a quotation naming it is
  a door, a `syntax` naming it a gap, and an error of the port's own evaluation of it is not
  reported (Lean elaborated it with the variables). Real Lean on `sv_shadow` (the probe
  `ParserShadow.lean`), `sv_type`, `sv_in`, `sv_inst` and the controls `sv_ctl`, `sv_unused`
  (`tests/frontend_usercode_lean.rs`); planted `FrontendFault::SectionVarsIgnored`. (3) The
  R3 limit of parser-name candidates is documented (`env::view`, finding F3), and the
  site-route test freezes the table's 31 (site, class) pairs (F5). The full runs of S4m:
  the same figures as S4l's (table above), with 0 rows entering or leaving the known set in each of the four runs. The
  initializer answers had carried no row of S4l's 3,809 any more (S4l had moved the 311 rows of
  `Header`'s initializer out); the 480 rows between 3,329 and 3,809 all rest on the kind answer for
  the toolchain `deriving` command (130 directly, 350 through `ImportGraph.*` summaries whose own
  gap is that command; 435 rows of importGraph, 24 of Mathlib, 21 of batteries). The
  section-variable doubts moved no row of the pinned corpus.
- **The plain elaboration context** (step S4n; `frontend::plain`, the predicate
  `plain_elaboration`, its consumers in `frontend/driver/plain_checks.rs`). Four read-only checks
  in a row found states counted known that Lean does not have, all with one root: the port
  decided what Lean's ELABORATION does by reading the text as if the elaboration context were
  plain. Since S4n a decision that depends on the elaboration (E1 a definition the port enters
  as a parser constant or evaluates; E2 what a syntax-defining command registers, whose
  definitions a toolchain elaborator generates; E3 a template's right side; E4 a toolchain
  elaborator that runs generated commands, `deriving`) is certain only when the predicate shows
  the context plain; otherwise the gap `StateGapCause::ContextNotPlain` names the first
  condition not shown (`PlainCondition`) and the decision it made undecided. The conditions,
  each with the side it errs on:
  - entry 3, `ForeignRule`: no macro or elaborator rule from outside the toolchain (of the file
    or, through the summaries' rules, of an import; also one whose kind the port cannot name,
    and a summary that does not record its rules) may be in force for a toolchain kind. Lean
    expands the macros in force on everything it elaborates, also on what a toolchain
    elaborator generated (real Lean: `pl_rule_term`, a rule on `>>` changes a later parser
    definition; `pl_rule_decl`, a rule on `declaration` reaches the definition `syntax`
    generates; `pl_deriv_cmd` / `pl_deriv_clause`, finding C7, a rule on `mutual` rewrites what
    the `deriving` handler generates, for the command and for the clause of `inductive`). For
    E1 to E3 the categories `tactic` and `conv` do not count (no tactic block in what they
    elaborate: `pl_rule_tactic`, Lean registers); for E4 every category counts, and E4 consults
    ONLY this condition (and rule E, user code in force; instance 4 of S4n): every toolchain
    deriving handler (`Lean/Elab/Deriving/*.lean`, `Lean/Server/Rpc/Deriving.lean`, the delta
    deriving of `Lean/Elab/Deriving/Basic.lean`) elaborates declarations only (`def`, `partial
    def`, `instance`, `opaque`, `inductive`, `mutual` blocks of them, `attribute [method_specs]`,
    `variable … in instance`), so instances, options and section variables change what they
    elaborate to, never the parser state after them (real Lean on `pl_deriv_inst`: an `OfNat Nat
    1024` and an `AndThen Parser` instance of the file and `set_option maxSynthPendingDepth`
    before `deriving instance` and two `deriving` clauses; every later tree is Lean's; planted
    fault `E4AllConditions`). WIDE: a rule
    counts from its command on whatever its scope, and a kind counts unless the file or a
    module outside the toolchain registers it. The opt-in Assumed passes it over
    (`AssumedUserCode::ForeignRule`: user code in force) at the decisions E2 to E4, whose
    undecided outcome is a gap; not at E1, where an undecided definition without a
    registration is a constant in doubt in both modes (since instance 2 of S4n: passing over
    there made the opt-in compute another state than the plain run, 2,032 rows known without
    it and assumed with it). A definition in doubt that registers a parser is the gap E1;
    under the opt-in a foreign rule or instance makes that gap an assumed row with the
    registration applied (instance 3, `pl_inst_attrp`); known rows are the same in both
    modes.
  - entry 4, `ForeignInstance` (instance 2 of step S4n; crate-private `frontend::instances`):
    no instance from outside the toolchain (of the file, from the command after it; of an
    import, through the summary's `foreign_instances`, `SUMMARY_FORMAT` 13 since step S4o, 14 since S4p) may be in force
    whose CONCLUSION could unify with a goal of what E1 to E4 elaborate. Instance synthesis
    finds the file's or an import's instance before the toolchain's own (real Lean, each with
    a control: `pl_inst_andthen`, an `AndThen Parser` instance changes a later parser
    definition, `fooA abc zz xyz`; `pl_inst_coe` and `pl_inst_attr`, a `Coe String Parser`
    instance, also made by `attribute [instance]`, changes `"kw" >> ident`; `pl_inst_ofnat`, an
    `OfNat Nat 1024` instance gives a later plain `syntax` precedence 5; `PlI` + `pl_inst_imp`,
    the same through an import; `pl_inst_safe`, instances whose CLASS is a class of the file:
    known). "Harmless" is decided from the conclusion alone (premises do not count). Since step
    S4o (finding N1 of the narrow check of S4n) only the CLASS counts: an instance is harmless
    only when the head of its class resolves only to `structure`, `inductive`, `class`, `class
    inductive` or `class abbrev` constants declared outside the toolchain (the file's own, the
    closure's `user_types`) and is no binder or section variable; every instance of a
    toolchain class is foreign, whatever its arguments. S4n's rule (also harmless when the head
    of ONE ARGUMENT is such a type) was false: the sentence "a goal of the toolchain's terms
    names only toolchain constants" does not hold at an out-parameter, where the goal holds a
    fresh metavariable during the lookup (real Lean on `pl_inst_outparam`, the check's
    `OutParam.lean`: `instance : HAndThen Parser Parser T` is picked for `>>` in a later
    `def pB1 : Parser := ident >> ident`, a type mismatch, and with `Coe T Parser` beside it the
    parser a later `syntax` registers is the user's; planted fault `ArgumentHeadsHarmless`).
    Instance priorities change the order in which matching instances are tried
    (`Lean/Meta/SynthInstance.lean:237`), not which match: the rule holds at every priority.
    Since step S4p a toolchain class the class table narrows (`data/core.classes.jsonl`, from
    Lean's environment by `grammardump classes`; crate-private `frontend::classes`: one
    parameter, that position not top-open, and since step S4q a WITNESS in the file's import
    closure: an unscoped toolchain instance of the class above every variable-headed one,
    declared by a module the file reaches through exported imports only, so that every
    importer loads it too; `Repr`, `ToString`, `AndThen`, `SizeOf`, `Lean.ToJson`,
    `Lean.Widget.ToModule`, …) is harmless with a user type as the head of its one argument:
    `instance : Repr S`, `deriving Repr` on a type declaration, `deriving instance Repr for U`
    (`pl_inst_repr`, `pl_inst_drepr`: known). The argument, by induction over a resolution (no
    user type ever enters a goal or an assignment), with the points where the step's sketch
    broke, is the module doc of `frontend::instances`. Not narrowed (WIDE, Lean registers):
    classes with several parameters (`Coe String S`, `pl_inst_coe2`; `OfNat S 5`,
    `pl_inst_ofnat2`: the discrimination tree filters on every argument, so a user type can
    turn "no instance" into "not yet"), a user type below a toolchain type constructor
    (`Repr (List S)`, `pl_inst_nested`), classes with variable-headed toolchain instances at
    their top priority (`Inhabited`, `Nonempty`) and classes with an open position (`BEq`,
    `Hashable`, `Ord`); an `abbrev` of a toolchain type is no user type (`pl_inst_abbrevtc`:
    `AndThen P` for `abbrev P := Parser`, Lean picks it for `>>`). The `SizeOf` instance Lean
    makes for every inductive type, structure and class (`Lean/Meta/SizeOf.lean:528`) is a case
    of the rule (2,767 rigid toolchain instances at priority 1000, the variable-headed
    `instSizeOfDefault` at `low`); were the table to stop narrowing `SizeOf`, every type
    declaration would count. Every way of making an instance counts: `instance` (also `scoped` / `local`), the
    `instance` attribute on a declaration, `attribute [instance]` (always: the port does not read
    the constant's type there), the parents of a `class` (`pl_inst_parent`), the parents of a
    `class abbrev` (the port does not expand that toolchain macro, so the command itself is the
    gap `MacroNotExpanded`, `pl_inst_abbrev`), `deriving instance C for T` (harmless only when
    `C` has such a head), the `deriving` clause of `def`, `structure`, `inductive` and `class`
    (an instance of each class for the declared type: since S4o harmless only when the class
    has such a head; `pl_inst_wide`), and the `default_instance` attribute, always (Lean
    applies a default instance to a problem stuck on a metavariable,
    `Lean/Elab/SyntheticMVars.lean:136-202`; real Lean on `pl_inst_default`: `@[default_instance
    high]` on an `OfNat T n` instance gives a later `def nD := 65` the type `T`). WIDE: every
    instance of a toolchain class at a user type (`pl_inst_tcuser`: `instance : Inhabited S`,
    Lean registers the later `syntax`) of a class the table does not narrow, also the instances a
    `deriving` clause makes for the declared type of such a class; a scoped or local
    instance counts from its command on whatever its scope; a private type of the file counts
    as no such head (the declaration set holds its private form); an abbreviation of a type
    counts as none; a summary outside the toolchain that does not record instances counts as
    one. The opt-in Assumed passes over it like a foreign rule, at E2 to E4
    (`AssumedUserCode::ForeignInstance`). Real Lean's `Mathlib.Util.Superscript` declares
    `instance : Hashable Char`: its `mkMapping` definitions are now undecided, which is the
    wide side (`tests/frontend_mapping_lean.rs` tests the mapping rules on the module with that
    line blanked; the mapping evaluator therefore never runs on the real module, and the
    planted fault `NoMappingValues` is caught only through the importers of the blanked
    summary, finding N6 of the narrow check of S4n).
    Since instance 3 of S4n `attribute [-instance] c` counts too, always (real Lean,
    `handover/w11-s4n-work/probes6/Erase.lean` with its control: after erasing
    `Lean.Parser.instAndThenParser` the later `ident >> ident` fails to synthesize; fixture
    `pl_inst_erase`).
  - entry 5 (a), `WhatRuns` (instance 3 of S4n; `frontend::plain::what_runs_not_text`): a
    declaration whose effect evaluates a parser, description, scalar or mapping constant or
    registers a parser is certain only when every modifier and attribute is on an allow-list of what cannot change
    the code Lean runs for the constant: the doc comment, `private` / `public`, `protected`,
    `meta`, `unsafe` (real Lean registers, `probes5/Partial.lean`); the parser attributes
    `<cat>_parser`, `run_builtin_parser_attribute_hooks` / `run_parser_attribute_hooks`,
    `combinator_formatter` / `combinator_parenthesizer`, `inherit_doc` / `builtin_doc`,
    `inline` (each with its Lean source in the function's documentation). Off the list:
    `noncomputable` and `@[implemented_by …]` (real Lean: the later `syntax` fails
    "(interpreter) unknown declaration"; `pl_noncomp`, `pl_implby`; a `noncomputable` scalar
    read as a later parser's precedence makes that parser fail to compile, `pl_nc_scalar`,
    `probes6/NcScalar.lean` with its control), `extern`, `partial` (the
    handler refuses a `partial` parser definition already, `pl_partial`), `nonrec`,
    `macro_inline`, every attribute of another syntax kind. WIDE: an attribute off the list
    that changes nothing. A `@[csimp]` lemma, which replaces a constant's compiled code in
    later definitions, is step S4h's text-evaluation hatch (`TextEvaluationDiffers`,
    `t_csimp_scalar`); the door table's verdict for `csimp` (`N`, not code run at elaboration)
    is right for its purpose and unchanged.
  - entry 5 (b), `OptionSet` (`frontend::plain::option_off_list`): no option off an allow-list
    is set in the command's scope: `hygiene` (the driver reads it itself: a template defined
    without hygiene is not expanded, `pl_hyg`, Lean registers `termFooH`), `autoImplicit`,
    `relaxedAutoImplicit`, `quotPrecheck`, the limits `maxHeartbeats`, `maxRecDepth`,
    `synthInstance.maxHeartbeats`, `synthInstance.maxSize`, `maxUniverseOffset` ONLY at a
    natural-number value not below Lean's default (512, 200000, 20000, 128, 32:
    `frontend::plain::LIMIT_OPTION_DEFAULTS`, each with its Lean file and line, compared with
    real Lean's `getOptionDecls` by `limit_defaults_are_leans` under `OXILEAN_LEAN_BIN`), or `0`
    for the two heartbeat limits (no limit). Since step S4o (finding N2 of the narrow check of
    S4n): lowered, real Lean fails parser definitions, `syntax` and `declare_syntax_cat`
    (`pl_lim_def`, `pl_lim_hb`, `pl_lim_syntax`, `pl_lim_cat`, and the global form
    `pl_lim_global`); `maxUniverseOffset 0` is a gap although Lean registers (`pl_lim_univ`, the
    wide side); raised values and `0` stay known (`pl_lim_zero`, `pl_option`); the initial
    options a caller gives (`FileConfig::options`) follow the same rule
    (`initial_limit_options_follow_the_value_rule`); planted fault `LimitsByName`. Where the
    port stops at its own bound (`MAX_EXPANSION_DEPTH` 512 in the tracker: the command stays an
    unexpanded leaf, `MacroNotExpanded`; the bounds of `command::prec`, `command::descr` and
    `command::macro_expand`: "not implemented", `CommandNotImplemented`) it never claims Lean
    failed; with a raised `maxRecDepth` Lean goes on (`pl_depth_raised`: 600 command macros under
    `maxRecDepth 4000`, Lean registers `fooZ`, the port's gap `MacroNotExpanded` at the first
    use). Also on the list: every option
    under `linter.`, `pp.`, `trace.`, `doc.`, and `profiler`, `diagnostics`,
    `warningAsError`, and since instance 4 `Elab.async` (it moves kernel checks, compilation and
    theorem bodies to tasks, `Lean/CoreM.lean:977`, `Lean/AddDecl.lean:186`,
    `Lean/Elab/MutualDef.lean:1240`; the command line sets it `true` by default,
    `Lean/Elab/Frontend.lean:292`; real Lean registers a parser definition named by a `syntax`,
    a `@[term_parser]` definition, a category and a `macro` at the same commands with `true`,
    `false` and without it, `probes7/Async_*.lean`, fixture `pl_async`). One known exception, a
    named gap under every value: whether a reserved name BELOW a realized one is refused depends
    on the option (`pl_gen_reservedreal`: `Nat.pred.eq_1.congr_simp` after a proof used
    `Nat.pred.eq_1` registers with `true` and is refused with `false`; finding R1b-F7 of the
    check of S4v's eighth run). Since step S4s
    `maxSynthPendingDepth` is a limit of the list, allowed at a value not below Lean's default
    1 (Mathlib sets 3; the argument in `frontend::plain::option_off_list`, real Lean on every
    plain fixture at 0, 1 and 3 and on `pl_msd_*`; until S4s it stayed off the list). WIDE: any other option (`pl_option`: `backward.synthInstance.canonInstances`
    before a `syntax`, Lean registers, the port gaps). Every decision E1 to E4 reads it.
  - entry 5 (c), several global readings (`command::pdef::elab`, `single_candidate`): a name of
    an evaluated parser or data term that stands alone and resolves to more than one
    global is undecided (the
    gap `CommandNotImplemented` at the definition): Lean elaborates every reading and answers
    "Ambiguous term" when more than one types, a `String` reading at `Parser` through `Coe
    String Parser` included (`pl_ambig`, `probes5/Ambig2.lean`). WIDE: a reading that cannot
    type. This condition is decided inside the evaluator (where the candidates are known) and
    surfaces as `CommandNotImplemented("… resolves to several globals …")`, not as
    `ContextNotPlain`; the evaluator of macro terms (`command::macro_eval`) already requires
    exactly one candidate.
  - `VariablesUnreadable`: a `variable` binder the port cannot read by name or type.
  - channel N, `VariableNamed`: a definition (E1) or a rule's right side (E3) whose text names a
    section variable (a local wins over a global; finding C2, `pl_macro`: with `variable
    (mkIdent : Name → Ident)` Lean's `[macro]` attribute fails). The items of `syntax` are
    resolved among globals only (`resolveParserNameCore`, `Lean/Parser/Extension.lean:794-830`)
    and generated quotations carry preresolved names: exempt. WIDE: a binder of the command
    that rebinds the name, or a pattern variable of the same name, still counts.
  - channel I, `LocalInstance`: every local whose type is a class is a local instance, whatever
    its binder (`withNewFVar`, `Lean/Meta/Basic.lean:2037-2041`; findings C1 `pl_class`, C8
    `pl_syntax_inst`: under `variable [OfNat Nat 1024]` every `syntax` fails in Lean). The port
    shows a variable is none only where `isClassQuick?` answers from the written type alone: a
    universe, a type headed by an earlier variable, a function type ending in one (`pl_sorts`:
    known). Since entry 2 of step S4p the class table decides a constant head too, at the
    consuming command (Lean elaborates the scope's variables again at every command,
    `runTermElabM`, `Lean/Elab/Command.lean:1065-1092`): a variable whose written type's head
    identifier (after function types, parentheses, the function of an application) resolves,
    every candidate, to a toolchain constant that `isClass?` answers no class for whatever its
    arguments is no local instance: no class of the table and no definition that
    `isClassExpensive?` may unfold or reduce to a class, a variable or a head that may still
    reduce (`Nat`, `String`, `List Nat`, `TSyntax k`, `Parser`, a definition that is not
    reducible such as `Lean.PrefixTree`, `Nat → String`: `pl_var_tc`, and `sv_unused` known
    again; real Lean on `handover/w11-s4p-work/probes/entry2/SvLocal.lean`, which reads Lean's
    local instances). The gap stays for a class, `outParam` around one, a user `abbrev` of
    one (`pl_var_cls`, `pl_var_outp`, `pl_var_user`: Lean's `>>` uses the local instance).
    WIDE: a head of the file or of a module outside the toolchain (user heads: their class
    declarations are not read yet; `pl_var_user`), an identifier that resolves to nothing
    (Lean's auto-bound implicit), every form without an identifier head (notation such as
    `n = 1`, `@c`, `c.{u}`), a class whose local instance the definition does not use
    (`pl_var_inh`: `Inhabited Nat`, `Nat → AndThen Parser`; Lean registers), every head after
    an `attribute [class]` of the file (`addClass`, `Lean/Class.lean:167-178`, makes any
    inductive type or axiom a class, a toolchain one too: Mathlib's `attribute [class]
    WellFounded`; `pl_var_attr`) and every head in a file that imports a module outside the
    toolchain (the summaries do not record `attribute [class]`). Planted
    `FrontendFault::VarHeadsNoClass` (`pl_var_cls`, `pl_var_outp`, `pl_var_user`, `pl_var_inh`,
    `pl_var_attr`).
  - `HiddenUse`: `by`, `‹t›` or an anonymous constructor in a definition under variables.
    WIDE. Today the port's evaluator refuses such parser bodies itself (`pl_by`), so no input
    reaches this branch and it has no planted fault.
  - entry 1, the consumer rule, `UndecidedParserName`: before the port answers "unknown parser"
    in a known state, the name is resolved among the file's and the imported declarations; a
    declared constant the constant table lacks that is not certainly no parser makes the
    command the gap (findings C3 `pl_undec`, C4 `PlM` + `pl_use`; `pl_inst_syntax`). "Certainly
    no parser" rests on the file's own reading of a written type (`not_parsers`, step S4l) and
    on the grammar data for the toolchain's names; a module outside the toolchain never
    answers it (its summary does not hold types), so every name it declares is undecided. The
    imported declaration set already holds the doubted and undecided names: no new summary
    format for this rule (format 12 is entry 4's). WIDE: an imported constant that is no parser gives the
    gap where Lean says "unknown parser". The rule is only as wide as the declaration set:
    constants the port does not record (group R3) are not covered.

  Planted faults (feature `instrument-faults`), each caught by the fixtures of
  `tests/frontend_plain_lean.rs`: `FrontendFault::LocalInstancesIgnored`,
  `GeneratingUnchecked`, `ConsumerRuleIgnored`, `ForeignRulesIgnored`,
  `ForeignInstancesIgnored` (caught by the five `pl_inst_*` fixtures with a gap), and since
  instance 3 `WhatRunsIgnored` (`pl_noncomp`, `pl_implby`), `OptionsIgnored` (`pl_option`),
  `AmbiguousNamesResolved` (`pl_ambig`), `InstanceErasureIgnored` (`pl_inst_erase`),
  `E1RegistrationSkipped` (`pl_inst_attrp` under the opt-in, `pl_var_attrp`), and since
  instance 4 `E4AllConditions` (`pl_deriv_inst` with the measured kind answer), and since step
  S4o `ArgumentHeadsHarmless` (`pl_inst_outparam`, `pl_inst_tcuser`, `pl_inst_wide`) and
  `LimitsByName` (`pl_lim_def`, `pl_lim_hb`, `pl_lim_syntax`, `pl_lim_cat`, `pl_lim_global`),
  and since step S4p `ClassTableIgnored` (the narrowing without the table: `pl_inst_outparam`,
  `pl_inst_tcuser`, `pl_inst_coe2`, `pl_inst_ofnat2`, `pl_inst_wide`, `pl_inst_dbeq`),
  `SizeOfNarrowingDropped` (`pl_inst_repr`, `pl_inst_safe`) and `VarHeadsNoClass`
  (`pl_var_cls`, `pl_var_outp`, `pl_var_user`, `pl_var_inh`, `pl_var_attr`), and since step
  S4q `NarrowingClosureIgnored` (the narrowing over the whole table, not the file's closure:
  `pl_inst_closure`), and since step S4r `ValueTypesUnchecked` (the value positions of the
  evaluator without the type test: `pl_val_pu`, `pl_val_bool`, `pl_val_strnat`,
  `pl_val_natstr`, `pl_val_fnstr`, `pl_val_fnnat`) and `ElabErrorDeclKnown` (a definition the
  evaluation rejects leaves the state known: `pl_val_err`), and since step S4s
  `DerivingCountedUnknown` (the `deriving` command and clauses counted as unknown again:
  `pl_deriv_inst`, `pl_inst_drepr`, and the user-code fixtures `drv_def_tostring`,
  `drv_no_handler`, `drv_clause_inst`) and `SynthPendingDepthOffList` (`maxSynthPendingDepth`
  off the option list again: `pl_msd_plain`, `pl_msd_notation3`; `LimitsByName` also catches
  `pl_msd_zero`).
  The older fault
  `NoDescrEvaluation` is now defused by the consumer rule (a gap where the fixture has none,
  instead of known rows that differ). After a decision that is not plain the state is the gap
  and the effect is still applied (the port's best reading of the later text, as after every
  other gap). Step S4m's fixtures `sv_shadow`, `sv_type` and `sv_in` now end at
  `ContextNotPlain`, and `sv_unused` changed from known to a gap. Step S4m removed three tests,
  not two (finding C6): `measured_answer_keeps_stored_functions_in_force`,
  `measured_initializer_answers_follow_lean` and `wrong_initializer_answer_is_a_difference`;
  it added `command::pdef::vars::tests::variable_names_are_read` and
  `probe_records_answer_but_lift_nothing` (594 - 3 + 2 = 593).

  Full runs of the pinned corpus (443,238 rows; plain and opt-in, with and without the
  command-kind list, against step S4m's tables): 0 rows entered the known set, 0 known rows
  differ; known 3,809 with the list / 3,329 without (no known row left: every known row of the
  corpus is in a plain context); under the opt-in, assumed 10,184 / 2,469 (step S4m: 10,697 /
  2,507): 513 / 38 assumed rows became gaps through channel I (402) and channel N (111 / 38),
  in the file or through an import's partial summary; no row became assumed (instance 1 of
  S4n, entries 1 to 3).

  Full runs of instance 2 (entries 1 to 4, opt-in not passing over at E1; work directory
  `handover/w11-s4n-work/`, tables `full-*.cmp.*.tsv`): 0 rows entered the known set in any
  run, 0 known rows differ. Plain: known 2,898 with the list (911 left) / 2,860 without (469
  left), every row through `ForeignInstance`; the cost by decision and instance form, with the
  list: E4 in the file 275 (`instance` 216, `deriving instance` 42, a class parent 14, `def …
  deriving` 3), E4 through an import's partial summary 441 (`instance` 312, `deriving
  instance` 129), E3 in the file 135 and through an import 59, E2 1; without the list: E3 135
  + 59, E4 128 + 129, class parent 14, `def … deriving` 3, E2 1. Opt-in: known 2,898 / 2,860
  (row for row the plain run's), assumed 794 + 9,776 / 248 + 2,419, gap 429,767 / 437,710
  (known + assumed + gap = 443,238); 3 / 1 assumed rows differed from Lean
  (`proofwidgets/ProofWidgets/Data/Html/Elab.lean` c10 in both, `Mathlib/Util/Delaborators.lean`
  c9 and c11 with the list). Found and repaired in instance 3: a definition in doubt that
  registers a parser (`@[term_parser] public meta def «jsx%»`, `@[term_parser] def
  piNotation`, each after an instance from outside the toolchain) set the gap E1 and then
  dropped its registration; under the opt-in that gap is an assumed row, so the assumed state
  went on without the parser Lean registered. Since instance 3 the registration is applied
  after the gap (as after E2's), and a definition in doubt that the port's evaluation rejects
  and that carries a parser attribute is the gap E1 too (`pl_var_attrp`); fixture
  `pl_inst_attrp`, whose assumed trees are all compared with Lean's
  (`assumed_inert_differences`). In a plain run the mechanism always ended at a gap, so it was
  no route to a wrong known state.

  Full runs of instance 3 (entries 1 to 5, the E1 repair and the erasure; same tables, the
  rows of instance 2 kept as `full-*-i2`): measured only on a stricter predecessor of the
  final library (binary of 09:07, before 5 (c) was narrowed to identifiers standing alone and
  before `implemented_by` and `extern` were left to step S4h's hatch): known 2,193 with and
  without measured answers, 0 known different, 0 rows entered against step S4m; the rows that
  left known (1,616 with answers, 1,136 without) are `OptionSet` and `ForeignInstance`; against
  instance 2 every row that left is `OptionSet` (`Elab.async`, `maxSynthPendingDepth`, directly
  and through partial summaries).

  Full runs of the FINAL library (instance 4: E4 consults only `ForeignRule`, `Elab.async` on
  the option list; binary built after every code change; tables `handover/w11-s4n-work/i4-cmp/`,
  expectations written before the runs): 0 rows entered the known set against step S4m in any
  of the four runs, 0 known rows and 0 assumed rows differ from Lean, known + assumed + gap =
  443,238 in both opt-in runs, and the known rows under the opt-in are the plain run's, row for
  row. Plain: known 3,419 with the kind list / 3,134 without (S4m 3,809 / 3,329): 390 / 195
  rows left, every one through `ForeignInstance` at a template's right side (E3) or E2: with
  the list E3 in the file 174 (`Batteries/Data/Float/Lemmas.lean` and the `ImportGraph.Shake`
  files), E3 through partial summaries 215 (`ImportGraph.Shake.Algebra` 115,
  `Batteries.Data.List.Basic` 59, `ImportGraph.Shake.Environment` 20,
  `ImportGraph.Shake.DeclNeeds` 11, `ImportGraph.WorkspaceModel.Build` 10), E2 1
  (`Batteries/Tactic/OpenPrivate.lean` c11); without the list E3 135 + 59, E2 1. Every other
  condition (channels I and N, the consumer rule, foreign rules, options, what runs, several
  readings, erasure, E4) costs 0 known rows; against instance 2, 521 / 274 rows came back
  (E4). Opt-in: assumed 274 + 5,064 / 204 + 2,088, gap 434,481 / 437,812; against S4m 390 /
  195 rows moved from known to assumed and 5,749 / 410 from assumed to a gap (`OptionSet`
  5,116 / 102, `UndecidedParserName` 339 / 270, `LocalInstance` 256 / 0, `VariableNamed` 38 /
  38). The options behind `OptionSet` are `maxSynthPendingDepth` (set for every Mathlib file
  by its lake options; off the list until step S4s, on it by value since) and
  `experimental.module` (102 rows, E2).


  Summaries made from source against the grammar dump (finding N4 of the narrow check of S4n):
  on S4n's final runs 9,145 of the 9,159 summaries made from source equal the dump's; the 14
  others (`ProofWidgets.Data.Html.Jsx`, `Mathlib.Tactic.CrossRefAttribute`, `Mathlib.Tactic.Have`,
  `Mathlib.Tactic.WithoutCDot`, `Mathlib.Util.Superscript`, `Mathlib.Tactic.Replace`,
  `Mathlib.Tactic.TFAE`, `Mathlib.AlgebraicTopology.SimplexCategory.Defs`,
  `Mathlib.Data.Finsupp.Notation`, `Mathlib.AlgebraicTopology.SimplicialObject.Basic`,
  `Mathlib.Analysis.InnerProductSpace.PiL2`, `Mathlib.Geometry.Diffeology.Basic`,
  `Mathlib.Geometry.Manifold.PoincareConjecture`, `Mathlib.MeasureTheory.Integral.TorusIntegral`)
  leave out parsers and constants Lean registers, because a definition in doubt (E1) is not
  entered; each is a partial summary, so its importers are the gap `ImportedSummaryPartial`
  from their header on (`frontend/driver/mod.rs`, also under the opt-in). On step S4o's final
  runs (and on S4p's): 9,144 equal, 15 different (the 14 and `LeanSearchClient.LoogleSyntax`, whose definitions
  after a `deriving` clause of a toolchain class are now in doubt), all partial.

  Step S4o (the plain side made sound; findings N1 to N6 of the narrow check of S4n): the
  class-head rule of entry 4, the value rule of the limits, the lists' arguments (module doc of
  `frontend::plain`), fixtures `pl_inst_outparam`, `pl_inst_tcuser`, `pl_inst_parent`,
  `pl_inst_abbrev`, `pl_inst_default`, `pl_lim_*`, `pl_depth_raised`, `pl_autoimp`, and
  `ImpR.ScopedTok` + `u_open_in2` for the planted fault `ImportedRulesAtTopOnly` on a nested
  command (finding N3). Full runs of the final library (expectations written before the runs;
  tables `handover/w11-s4o-work/cmp/`): 0 rows entered the known set (and, under the opt-in,
  the known or assumed set) against S4n's run of the same kind, 0 known rows differ from Lean.
  Plain: known 3,414 with the kind list / 3,129 without (S4n 3,419 / 3,134): 5 rows left in
  both, all `ForeignInstance` at E2 by the form "a `deriving` clause of a type declaration"
  (`Batteries/CodeAction/Attr.lean` c14 `Inhabited`, `LeanSearchClient/Syntax.lean` c37 `Repr`,
  `Batteries/Tactic/DoCommand.lean` c20 to c22 `Inhabited`). Opt-in: known 3,414 / 3,129 (the
  plain run's, row for row), assumed 262 + 5,066 / 192 + 2,090, 0 assumed rows different, gap
  434,496 / 437,827 (known + assumed + gap = 443,238); against S4n the 5 rows moved from known
  to assumed and 15 from assumed to a gap (`UndecidedParserName`). No row left through an instance
  of a toolchain class at a user type written as `instance`, `deriving instance` or
  `default_instance`, nor through a limit below its default. The cost is small because almost
  every row behind such instances (Batteries' `Batteries.Tactic.Alias` derives `Inhabited` for
  `AliasInfo`) was a gap already. The tests whose expectations moved: `tests/frontend_plain_lean.rs`
  (`pl_inst_safe` narrowed to instances of the file's own classes, its toolchain-class half is
  `pl_inst_tcuser`; `pl_inst_wide` now first gaps at its `deriving` clause),
  `tests/frontend_batteries_alias_lean.rs` and `tests/frontend_mapping_lean.rs` (the summaries
  their importers read blank the stand-ins' `deriving Inhabited` clauses, as S4n blanked
  `instance : Hashable Char`; the wide side is pinned by
  `the_alias_module_records_its_derived_instance`).

  Step S4p (the class table; entries 1 and 2 of three): `data/core.classes.jsonl` (447 classes,
  11,468 instances of which 78 scoped, 47 default instances, the 45,667 definitions
  `isClassExpensive?` may unfold or reduce to a class, a variable or a head that may still
  reduce; 7.76 MB, 0.46 MB compressed; regenerated byte for byte by `tests/classes_table.rs`,
  ignored), the narrowing of entry 4 above, `SUMMARY_FORMAT` 14, and channel I with the table
  (entry 2, above; instance 3: the table's last record kind was widened first, a reducible
  definition whose type ends in a variable or whose unfolding is stuck on a matcher,
  recursor or projection was missing; the class, instance and default-instance records are
  byte-identical to entry 1's). The `SizeOf` guard has its planted fault
  `SizeOfNarrowingDropped` (`pl_inst_repr`, `pl_inst_safe`). The test expectations that moved:
  `tests/frontend_usercode_lean.rs` (`r3_widget` back at `@[widget_module]`, as before S4o, and
  again a catcher of `UserCodeInForceIgnored`); the stand-ins of
  `tests/frontend_mapping_lean.rs` and `tests/frontend_batteries_alias_lean.rs` keep their
  blanked lines (`Hashable Char` has no user type; `Inhabited` is not narrowed), as do
  `u_simp_instance`, `pl_inst_tcuser` and `pl_inst_wide` (`Inhabited`; `BEq`). The catcher of
  the `deriving instance C for T` narrowing is `pl_inst_dbeq` (`deriving instance BEq for U`:
  `BEq` is not narrowed; with the measured kind answer the gap is the later `syntax`, which Lean
  registers). Full runs of the library with entry 1 (expectations written before the runs;
  tables `handover/w11-s4p-work/cmp/`): no row came back. The one row expected back,
  `LeanSearchClient/Syntax.lean` c37, is the `@[command_elab]` definition at line 297, after
  `instance : Inhabited SearchServer` (line 207): with the `deriving Repr` clause narrowed, its
  14 rows (c37 to c50) now name that instance. Against S4o: 0 rows up, 0 down, 14 gap causes
  changed; against S4m: 0 rows entered the known set; 0 known and 0 assumed rows differ from
  Lean. Plain: known 3,414 with the kind list / 3,129 without; opt-in: known the same, assumed
  262 + 5,066 / 192 + 2,090, gap 434,496 / 437,827 (S4o's figures, row for row). The wide sides that remain, by the class of the first foreign instance (rows with the
  kind list / without): `Inhabited` 220 / 25 (the `deriving Inhabited` clause of
  `ImportGraph.Shake.Core` through the partial summaries of its importers, the clauses of
  `Batteries.CodeAction.Attr` and `Batteries.Tactic.DoCommand`, the instance of
  `LeanSearchClient.Syntax`: not narrowed, its toolchain instances at the top priority include
  variable-headed ones: `Lake.inhabitedOfMonadCycle`, `ShareCommon.instInhabitedState`, …), `Decidable` 122 / 122 (`instance : Decidable (∀ s : Sign, p s)` of
  `Batteries.Data.Float.Lemmas.Basic`: a binder heads its argument, and `Decidable` is not narrowed,
  249 of its 612 toolchain instances have a variable head), `Union` 72 / 72 (`instance : Union (List α)` of
  `Batteries.Data.List.Basic`, a toolchain head, and its importers), `DecidableEq` 3 / 3
  (`Batteries.Tactic.OpenPrivate`). Entry 2 (the section-variable rule with the table) is in
  the library. Its plain full runs: known 3,414 with the command-kind list / 3,129 without,
  0 different, row for row the runs of entry 1 (no row of them has `LocalInstance` as its
  first cause, as expected), 0 rows entered against S4m; its opt-in runs: assumed 262 + 5,066
  / 192 + 2,090, gap 434,496 / 437,827, 0 assumed rows different, row for row entry 1's.

  Step S4q (what the read-only check of S4o and S4p found; `handover/w11-s4p-check/`):
  - C1, the narrowing in the file's import closure: S4p decided it over every instance of
    `import Lean, Lake`, but the argument needs a toolchain instance in force in the file. In
    `closure(Init)` no module declares an instance of `AndThen`, `Union`, `TypeName` and 56
    more narrowed classes; Lean answers a goal of such a class with no candidate `.none` at
    once and, with a user instance, stuck (`Lean/Meta/SynthInstance.lean:1413-1416`). The
    narrowing now needs a witness (above) in `frontend::classes::exported_closure` of the file:
    the modules reached from the header through exported imports only, which the file and
    every importer that loads the file's instances load too (the port of `importModulesCore`),
    so the summaries' `foreign_instances`, written with the writer's set, stay true at every
    reader (the witness test is monotone in the set; `SUMMARY_FORMAT` stays 14). The open
    positions stay computed over the whole table (least fixpoints that only grow with the
    instances). A scoped instance is no witness any more (in force only where its namespace is
    open). Which data maps an instance to its module: `data/core.decls.txt` through the file's
    declaration view. The number of narrowed classes now depends on the file. 105 is the count
    over the whole table, every module of `import Lean, Lake` in the set (pinned by the unit
    test `witnesses_decide_in_the_files_set`; the set of S4p); it is not what a file that writes
    `import Lean, Lake` gets. The per-file figures are the independent model's
    (`handover/w11-s4q-work/model/closure_rule.py`, exported edges only; no Rust test pins
    them): 46 for a file that imports only `Init`, 58 with `Lean.Parser`, 80 with `Lean`, 94
    with `Lean` and `Lake` (the 11 classes between 94 and 105 are `Std.Http.*`,
    `Lean.Internal.ErrorUtils.*` and one private class, whose witnesses are reached from `Lean`
    and `Lake` only through private imports of the toolchain). Lean makes the `SizeOf` instance
    of a type only when its environment contains `SizeOf` (`Lean/Meta/SizeOf.lean:496`), so a
    `prelude` file without `Init.SizeOf` makes none (the fault suite showed the need:
    `w9c_h03_prelude`). Real Lean: `pl_inst_closure` (a file that imports only `Init`,
    `instance : AndThen U`, a `syntax`: the gap, Lean registers, the wide side) and
    `pl_inst_clp` (the same after `import Lean.Parser`: known). Planted fault
    `NarrowingClosureIgnored`, caught by `pl_inst_closure`.
  - C2, premise P0 of the argument now names the parameters of the definition of any type,
    and says why the parser state cannot change through them: the evaluator reads no value
    of a user type (a literal is passed on unread; an anonymous constructor or a projection
    of a parameter is refused, the gap), and Lean's success and failure at a literal register
    the same parser. Fixtures `pl_lit_user` (the check's probe `LitUserParam`, its positive
    control moved last) and `pl_lit_proj` (`checkPrec w.n`), both answered by real Lean. One
    exception, measured: a user-typed parameter passed on to a toolchain data position
    (`checkPrec w`, `w : W`) makes Lean fail the definition, and the `syntax` naming its user
    registers nothing, while the port registers it in a state it calls known (the first open
    route below); the step's own argument ("no user value reaches a toolchain data parameter
    without a user coercion; success and failure register the same parser") does not hold
    there.
  - C3: the module doc of `frontend::plain` describes channel I as the code has it since S4p.
  - C5: the independent prototype of S4p (`handover/w11-s4p-work/proto2.py`) gives 108
    narrowed classes, not 105 as S4p's result said: it also admits `HasSSubset`,
    `Lean.Grind.ToInt` and `Std.Internal.ComputableSmall`, which have no toolchain instance at
    all; the Rust rule excludes them (no candidate gives `.none`, a user instance makes the
    query stuck). This README did not repeat the count.
  - C4, long `>>` chains: real Lean registers a parser definition with 40, 80, 150, 300 and
    800 operands and the `syntax` naming it, at the default limits (`handover/w11-s4q-work/c4/`:
    300 operands in 2.2 s for the whole file; 800: elaboration 0.17 s, compilation 2.1 s, the
    `syntax` 2.2 s). Lean only gets slower; nothing changed in the evaluator. The check's
    16 minutes were not spent at the chain: its output ends in the middle of a line (Lean's
    standard output to a file is block-buffered, and the rest is lost when the process is
    killed), so the last message it shows says nothing about where Lean was. Its probe ends
    with a `syntax` whose item nests 20 single-item parentheses and one that nests 300; that
    part alone, in one file, gave no answer in 240 s (`handover/w11-s4q-work/c4/c4nest.*`). By
    Lean's source (`Lean/Elab/Syntax.lean:368-377`) `isAtomLikeSyntax`, a pure function without
    a heartbeat check, visits the first and the last item of a sequence, the same item when
    there is one, so nested single-item parentheses cost `2^depth` calls: `2^300` at the second.
    The port does the same, not a route: `command::names::is_atom_like_syntax` is the port of
    that function (measured in a debug build through `robust_mutation`'s `repro_timing`,
    `handover/w11-s4q-work/c4port/`: depth 22 2.7 s, 24 6.0 s, 150 no answer within 20 s), as
    for the `$(` runs of finding H1. From depth 160 on, by the code, the engine's category
    guard stops the parse with its named gap `depth limit` (`src/engine/gaps.rs:44-48`), the
    command's output carries it (`src/engine/frontend.rs:314-321`) and its state is the gap
    `Engine(depth limit)` (`src/frontend/driver/mod.rs:1174`), before the command is elaborated
    and whatever precedence the `syntax` names; depth 170 and the probe's 300 returned in under
    2 s.
  Full runs of the library of step S4q (binary built before the `SizeOf` environment guard,
  which changes only files without `SizeOf` in their environment; the corpus has no `prelude`
  file: 0 of the 10,116 `.lean` files of Mathlib and its packages): known 3,414 with the kind list / 3,129 without, 0 different; opt-in assumed 262 +
  5,066 / 192 + 2,090, 0 different; gap 434,496 / 437,827; row for row the rows of S4p (no row
  entered or left a state, no gap changed its cause): every Mathlib file imports a closure
  that holds the witnesses its known and assumed rows need.

- Step S4r (every value position of the parser evaluator shown accepted by Lean's
  elaborator, else a named gap; `command::pdef::accept`). Closes the route step S4q measured:
  `def h (w : W) : Parser := checkPrec w >> ident`, `def q : Parser := h 5`, a `syntax`
  naming `q`: Lean fails `h` (type mismatch), adds it with `sorry`, and the `syntax` registers
  nothing ("cannot evaluate code because 'h._redArg' uses 'sorry'"); the port registered it in
  a known state. From Lean's source: an elaboration error leaves a synthetic `sorry` in the
  value (`exceptionToSorry`, `Lean/Elab/Term/TermElabM.lean:1392`), the compiler marks every
  IR declaration that reaches `sorryAx` (`Lean/Compiler/IR/Sorry.lean:22-81`) and the
  interpreter refuses to run it, and a `syntax` evaluates the parser constants it names
  (`mkParserOfConstantUnsafe`, `Lean/Parser/Extension.lean:268-290`). Whether a later use
  registers therefore depends on whether the `sorry` survives the compiler's passes: an
  argument the callee does not use is dropped with it (`f._redArg`,
  `Lean/Compiler/LCNF/ReduceArity.lean:172`; `pl_lit_user` registers, `pl_val_pu` does
  not). The port runs no compiler, so after an error neither side is certain: the evaluator
  now takes an argument only where it shows Lean accepts it (its type the position's, up to the
  reducible abbreviations `Lean.SyntaxNodeKind`, `Lean.Parser.Token`,
  `Lean.Parser.TrailingParser`; no coercion modelled at a data position; an empty type never
  equal), else "not implemented": the gap `CommandNotImplemented` at the definition, carried to
  every later command and, through the summary status `Partial`, to every importer. The
  positions: every data parameter of a toolchain, Mathlib or file parser function, the
  precedences of `leading_parser` / `trailing_parser`, the written default of a parameter; the
  arguments: literals (a numeral only at `Nat`), parameters and typed `fun` variables (their
  written types; an untyped `fun` variable at a data position is a gap), `let`, scalar
  constants and `.c` (the type of the value); a parameter or variable at a parser position only
  with a parser type of exactly as many binders as arguments, its arguments only at parser
  domains of its written type. Two claimed rejections became gaps: a non-parser parameter at a
  parser position (a `String` would type through `Coe String Parser`) and `x.f` with `x` a local
  (a projection, not an unknown identifier). Real Lean: `pl_val_pu` (the route), `pl_val_bool`
  (`checkPrec b`, `b : Bool`), `pl_val_strnat` (`checkPrec "a"`), `pl_val_natstr`
  (`symbol 5`), `pl_val_fnstr` (`g 5` at a `String` parameter of a user function),
  `pl_val_fnnat` (`g "a"` at a `Nat` parameter), each with a positive control that stays
  known; planted `FrontendFault::ValueTypesUnchecked`. Changed expectations (the wide side,
  Lean registers there through a dropped `sorry`): `pl_lit_user` (gap `def qW2` -> `def qW`),
  `pl_lit_proj` (`def qP1` -> `def fP`), `pl_autoimp` (known -> gap at `def qA`). Not covered:
  the mapping type of a mapping value at a mapping position is not compared (the compiler's
  lookup by name rejects a constant that is no mapping value; one mapping type in the corpus). On
  the one input measured in step S4w, Lean keeps the definition with the argument
  replaced by `sorry` and the port, under the opt-in, reads the same state.
  Full runs of the library of instance 1 of step S4r: known 3,414 with the kind list / 3,129
  without, 0 different; opt-in assumed 262 + 5,066 / 192 + 2,090, 0 different; gap 434,496 /
  437,827; row for row the rows of S4q (no row entered or left a state, no gap changed its
  cause): no known or assumed row of the corpus rests on an argument the evaluator cannot show
  accepted.
  Instance 2 of the step closed the same class on the other side: a definition whose
  evaluation the port REJECTS with an error it can show (an unknown identifier, an unknown or
  ambiguous constant) is still added by Lean, with `sorry`, so whatever evaluates it may
  register (real Lean, `pl_val_err`: with `fW (w : W) : Parser := ident`, a parser attribute
  on `leading_parser "zzqa " >> fW foo`, a `syntax` naming `qU := fW foo`, a later attributed
  definition using `qU` and an `attribute [term_parser]` command all register; `>> foo` at a
  used position registers nothing). The port had kept the state known and registered nothing
  (a wrong known state at the next use of `zzqa`). Since then a `declaration` command whose
  outcome is `ElabError` (no section variable in doubt) is the gap `CommandNotImplemented`
  ("a definition the port's evaluation rejects ... step S4r") from that command on; the
  handler's outcome stays (mode G and the handler tests pin it), and since instance 3 the
  frontend reports the evaluator's error for the command, where Lean logs one too
  (`exceptionToSorry` calls `logException`, `Lean/Elab/Term/TermElabM.lean:1392-1394`); the
  text is the evaluator's own wording, not Lean's (open point: `pl_val_err`, `def qA`, the
  port "unknown identifier 'foo'", Lean "Unknown identifier \`foo\`"; no test compares the
  messages of a gap command). Planted
  `FrontendFault::ElabErrorDeclKnown`. Full runs of the final library (this rule and the
  value positions, instance 3): known 3,414 with the kind list / 3,129 without, 0 different;
  opt-in assumed 262 + 5,066 / 192 + 2,090, 0 different; gap 434,496 / 437,827 (439,824 /
  440,109 without the opt-in); row for row the rows of S4q and of instance 1 (no row entered or
  left a state, no gap changed its cause), and no row of the corpus carries a cause of step S4r:
  every definition of the corpus the new rules could stop sits behind an earlier gap.
- Step S4s (the sound entries of the macro-port survey; `frontend::usercode` module doc,
  `frontend::decisions`, `frontend::plain::option_off_list`). Entry 0, the `deriving`
  narrowing: Lean's `registerDerivingHandler` throws outside initialization
  (`Lean/Elab/Deriving/Basic.lean:282-288`), so every handler that can run in a state the port
  calls known is the toolchain's (a user handler comes from an import's initializer, which rule
  E counts at the header: `use_attr` stays that gap); `applyDerivingHandlers` runs the handlers
  of the class or throws "No deriving handlers" and runs nothing (`:290-309`); `def … deriving
  C` is the delta deriving (`Lean/Elab/MutualDef.lean:1456-1472`, `processDefDeriving`), no
  handler. So the toolchain command `deriving instance … for …` is decided by this rule of the
  text (the decision `Deriving`, no parser effect, whatever the caller's kind list says) and a
  `deriving` clause is no entry of rule E whatever its class (`UserCodeEntry::Deriving` is gone,
  `SUMMARY_FORMAT` 15); the instances the toolchain's handlers add are read by
  `frontend::instances` (one per class and type, and the `RpcEncodable` handler's packet type
  with its `FromJson` / `ToJson` / `SizeOf` instances, `Lean/Server/Rpc/Deriving.lean:47-60,
  100-115`). Real Lean: `drv_def_tostring` (Cli's `def ModuleName := Lean.Name deriving …,
  ToString`), `drv_no_handler` (`ToString` and a user class on structures: Lean's two errors,
  which the port does not report: a message difference), `drv_clause_inst` (`deriving Repr`
  harmless by the class table, `deriving BEq` foreign at the later `syntax`, the wide side);
  `pl_inst_dbeq` is now Assumed under the opt-in without the kind list; G-N0's `w9c_e12_decls`
  first gap moves from the `deriving instance` (#41) to the `#eval` (#43). Entry D1,
  `maxSynthPendingDepth`: on the option list by value (at or above Lean's default 1; the
  argument and the measurements in `frontend::plain::option_off_list`: Lean reads the limit
  only in `synthPendingImp`, `Lean/Meta/SynthInstance.lean:1442-1443`; the 71 plain fixtures
  give the same trees, token and kind sets, declarations and errors at 0, 1 and 3, and none
  calls `synthPending`; `pl_msd_plain`, `pl_msd_notation3` known; `pl_msd_zero` the gap;
  `pl_msd_pdef1`, `pl_msd_pdef3`, `pl_msd_macro1`, `pl_msd_macro3`, where Lean's registrations
  differ between 1 and 3, are gaps in the port at both values). Entry E6 (the data of Lake's
  loader modules) is left, see "Not done". Full runs of the final library, row for row
  against S4r's: with the kind list known 3,558 (S4r 3,414: +144, the rows `Cli/Cli/Basic.lean`
  c29 to c172, freed by the `deriving … ToString` clause, up to `set_option
  experimental.module`), without it 3,558 (S4r 3,129: +429, those 144 and the 285 rows of the
  `deriving instance` command in `ImportGraph`), 0 different; opt-in with the list: assumed 738
  + 9,066 (S4r 262 + 5,066: +4,620 rows freed by `maxSynthPendingDepth`, the 144 `Cli` rows
  now known), without it 297 + 2,776 (S4r 192 + 2,090: +935 freed by the `deriving` answer,
  first or with `maxSynthPendingDepth` behind it), 0 assumed rows different; gap 439,680 /
  439,680 plain, 429,876 / 436,607 opt-in; no row left the known or assumed state, and every
  row that entered had one of the step's causes first.

### Known routes to a wrong known state (open)

At the end of step S4o, each with its smallest input. The routes of the narrow check of S4n,
N1 (a user type at an out-parameter of an instance of a toolchain class, `pl_inst_outparam`)
and N2 (a limit option lowered below its default, `pl_lim_*`), are closed by step S4o. The
list audit of S4o measured one more input: `pl_autoimp` (`set_option autoImplicit false` and a
parser definition with an unbound `α`: Lean declares it with `sorry`, and a later `syntax`
naming its user registers; the port: every state known, every tree Lean's until step S4r,
since then the gap at the user `qA := pA 5`, the wide side). The route step S4q found (a
parameter of a user type passed on to a toolchain data position) is closed by step S4r
(above).

Entry 5 (a), (b), (c) and the erasure of a toolchain instance were repaired in instance 3 of
step S4n (above). Still open:

- `attribute [local irreducible]`, `[local semireducible]` or `[local instance_reducible]` on a
  toolchain constant (step S4p, from Lean's source, not probed): Lean accepts them
  (`Lean/ReducibilityAttrs.lean:175-184`; a global change of an imported constant and `local
  reducible` are refused, `:146-147`, `:172`), they can change what unifies at instances
  transparency or what `whnf` unfolds for every elaboration-dependent decision, and
  `data/doors.tsv` marks them `N`: neither a door nor a condition of the plain predicate (for
  the section-variable rule of step S4p, entry 2, they open no route: a user cannot make an
  imported definition reducible, so the definitions `isClassExpensive?` unfolds only shrink,
  and a head the table shows no class stays no class. Since step S4w, part B, the port reads
  `local irreducible` and `local implicit_reducible` for the coercions of a macro's template; with
  `allowUnsafeReducibility` an `irreducible`, `implicit_reducible` or `semireducible` attribute is a
  named gap at its command, a global `implicit_reducible` only on a constant a coercion unfolds);
- the instances that a toolchain elaborator or a macro EXPANSION makes (an expansion that
  produces an `instance` or `attribute [instance]` is read by `frontend::instances` only when
  the driver sees the expanded command as a leaf; not verified for every expansion path):
  hypothesis, no input found;
- the same for an option set by an expansion (`set_option … in` produced by a template): the
  scope the driver passes to the leaf holds it, not verified with real Lean;
- a name with several global readings at the HEAD of an application in an evaluated parser or
  data term (entry 5 (c) covers an identifier standing alone; at a head the evaluator keeps the
  candidate of the expected kind, because `optional numLit` names both `_root_.optional` and
  `Lean.Parser.optional` in a test fixture and Lean picks the one that types). Smallest input
  (`handover/w11-s4n-work/probes8/HeadAmb.lean`, with its control `HeadAmbCtl.lean`):
  `namespace A def opt (p : Parser) : Parser := p end A`, `def opt (p : Parser) : Parser := p
  >> ident`, `open A`, `def q : Parser := opt ident`, `syntax "fooQ " q : term`: real Lean
  answers "Ambiguous term" at `opt` (both readings type), `q` gets no code and the `syntax`
  fails; the port names a gap at `q`
  (`CommandNotImplemented`, "ambiguous parser identifier"; measured in step S4w), so this form is no
  route. Where only one of the readings gives a parser the port takes that one, which is a route
  (see the list of the routes that exist today);
- the template expansion of attribute macros (an earlier step's wide side; the port gaps
  there, so it is no route to a wrong known state, listed for completeness of the next steps;
  the narrowing of `deriving` is done by step S4s);
### Group R3: the declaration set as a lower bound (step S4t)

Group R3 (every conclusion the port draws from a constant or a namespace NOT existing while its
declaration set is incomplete; findings A-F2, B1, A-F4 of the S4b review, B9 of the S4d review,
A-F1 and A-F2 of the check of S4s) is put under a gap predicate, `env::generated` (its module
documentation holds the inventory of Lean's generators with file and line (one row of it is
untrue, finding R3b-F4: point (11) of step S4v), the sites under the
rule, the sites NOT under it yet, and the rule). The group is only partly closed: the check of
S4t found routes outside the rule, step S4v (below) put the settled ones under it, and the
sites listed as not under the rule stay open. The two inputs real Lean settled: after `structure S where x : Nat deriving Repr` (also
`deriving instance Repr for S`, `instance : Repr W := …`, the delta deriving of a `def`,
`DecidableEq` on an enumeration with `E.ofNat`) Lean refuses `syntax (name := instReprS) …` as
already declared and registers no token, where the port registered it in a known state; and
`open instReprS N` is accepted by Lean (the auxiliary `instReprS.repr` registered the
namespace), where the port dropped the whole `open` in a known state. Now the name checks of
`syntax (name := …)` (and the forms that expand to it), every namespace test that answers
"absent" (by the public name only: the private form is not asked, finding A2 of the check of
S4v, open), and the identifiers of a macro's terms that resolve to nothing (S4b's B1: the
namespace candidates `ns'' ++ id` of `resolveGlobalName` and `id`; the candidates of the open
declarations and of the aliases are not asked there, the state is safe all the same: an
unknown identifier of a macro's term is the rules error, finding B-F11 of the check of S4t) ask whether Lean may have generated the name: (a) a name under a constant of the file or of a module of the import
closure outside the toolchain; (b) an `inst…` name in a namespace where the file (the tracker
records it) or such a module (summary format 16, `instance_namespaces`) ran an instance-name
generator; (c) a component starting with `_`; (d) the `ext_iff` sibling of such a constant; a
namespace also when it is such a constant itself. Where it holds, the state from that command
on is `ContextNotPlain` with `GeneratedNameInDoubt` (decision `R3`), never passed over under the
opt-in Assumed; a doubt the engine meets while it parses (`open … in`) marks the command's own
tree (`EngineGap::GeneratedNameAtParse`). Mode G is unchanged: only the mode-N header sets the
predicate (`FileDecls::generated`), elsewhere it is `None`. Fixtures answered by real Lean:
`pl_gen_*` (`tests/frontend_plain_lean.rs`; the clause, command, anonymous, delta and enumeration
forms, `open instReprS N` and its control `open NoSuchNs N`, the reviewer's `P3Import.lean`,
S4b's B1, B9's shape, a two-module case through `src/PlGenM.lean`);
planted faults `GeneratedNamesUnchecked`, `GeneratedNamespacesUnchecked` and
`GeneratedIdentsUnchecked` (one per class of site under the rule). The premise of S4s's
`deriving` rule has a fixture of its own (finding A-F3 of the check of S4s): `src/Uc/Hd.lean`,
whose only user code is `initialize registerDerivingHandler`, and its importer `drv_handler`
with a `deriving` clause of that class (`tests/frontend_usercode_lean.rs`; Lean runs the
handler and registers its token): `UserCodeInForce` naming `Uc.Hd` from the header, Assumed
under the opt-in; planted `DerivingHandlerRegistrationDropped`. Rule (a) is narrowed from the generators' source: every literal suffix Lean appends below a
declared name starts with a lowercase letter or `_` (no generator of `Lean/Elab`, `Lean/Meta`,
`Lean/Compiler` or `Lean/Server` appends one that starts with an uppercase letter; the
deriving handlers' quotations are hygienic); the written names Lean propagates below a
constant without the port entering them (`where` / `let rec` declarations, `extends h : P`,
computed fields) are recorded by the tracker where the text shows them (a `let rec` a macro
makes: since the eighth run of S4v every name below such a definition is in doubt, group R3,
(9)), and so are the structures with parents, below
which Lean refuses every inherited field (`checkIfShadowingStructureField`); summaries carry
both (`aux_names`, `extending`, format 16). So an uppercase component right below a constant
without parents that is none of the written names is shown free (`pl_gen_free`: `syntax (name
:= S.Free)` registers and `open Other N` is dropped, as in Lean; `S.f.Go`, `S.Hp`, `g.Loop` and
the inherited `S.X` stay gaps, Lean refuses each: `pl_gen_free`, `pl_gen_parent`,
`pl_gen_letrec`, `pl_gen_inherit`, planted `WrittenAuxNamesDropped`). What stays a gap, the wide side: every lowercase or `_`
component below a declared constant (the exact suffixes depend on the constant's kind, which
the declaration sets do not keep), every component below a structure with parents (its
inherited fields are not computed), and every `inst…` name of a namespace where an
instance-name generator ran; the names Lean's rule computes from the text alone are not
entered (`mkInstName` for a file-local type, `T.ofNat`, the recursors and their kin), so they
stay doubts (`pl_gen_b9`: `syntax (name := zzk)` inside `namespace instReprS` is the gap,
Lean registers it: only `instReprS.repr` exists there). STILL OPEN in group R3 after step S4v
(the sites not under the rule yet; their list is in `env::generated`): an identifier that
resolves to one constant where a generated one would change Lean's answer, the other
resolutions (attribute, instance, deriving and alias
targets, parser-definition bodies), the forms of `command::toolchain_macros`, aliases. Asking the predicate in every
`contains` turned known states with Lean's trees into gaps in seven test binaries of the crate
(lowercase or `_` names under a parser constant or a namespace that is a constant of the
file): those sites wait for the exact suffixes per kind of constant. The cost in corpus rows,
measured by the four full runs of the final library row for row against S4s's: 0 rows
entered the known or assumed set and 0 known or assumed rows differ from Lean; the known rows
stay 3,558 in all four runs (with and without the command-kind list, with and without the
opt-in), none left; under the opt-in 2,655 rows stay assumed with the command-kind list (189 +
2,466; S4s 9,804: 7,149 left, in 372 files) and 2,621 without it (189 + 2,432; S4s 3,073: 452
left, in 23 files). Every row that left has one of two names in doubt, both the wide side of
rule (a): the lowercase `Batteries.Linter.env_linter` below the structure `Batteries.Linter`
(the `syntax (name := env_linter) … : attr` of `Batteries/Linter/Basic.lean`, which Lean
registers: S4s's assumed rows after it have Lean's trees), 27 rows in that file and 7,094 rows in 367 importers
(`ImportedSummaryPartial`; without the list 397 rows in 18), and the namespace candidate
`ImportGraph.Lake.WorkspaceSummary.WorkspaceModel` of `open WorkspaceModel` in
`ImportGraph/WorkspaceModel/Build.lean`, below the structure with parents `WorkspaceSummary`
(recorded in the `extending` set of its module's summary; no field of it or of `BaseWorkspace`
is called `WorkspaceModel`), 6 rows in that file and 22 in 3 importers. Before the narrowing
(instance 2 of the step, measured the same way) the runs had cost 220 known rows (37 in the
file itself, 165 in importers, 18 at the parse-time doubt of `open … in`) and 7,468 of 9,804
(with the list) and 771 of 3,073 (without it) assumed rows, at uppercase candidates such as
`Batteries.DList.List`, `Plausible.Random.Rand` and `Aesop.Script.Step.Lean.Elab.Tactic`; the
narrowing returned all 220 known rows and 319 assumed rows, and no row left.

### Group R3, step S4v (fixtures answered by real Lean; third run: rule (a) per kind of constant, the inherited fields of written parents, rule (g) exact by shipped data and the private form of a declaration name built and pinned by real Lean; fourth run: Batteries' `alias` and the two `def`s of `declare_syntax_cat` under `checkNotAlreadyDeclared`; fifth run: `String.isNat` for the numbered reserved shapes and rule (f)'s touched set by Lean's resolution of the target; seventh run: presence with three values; eighth run: Lean's context of a resolution (`mutual` blocks, locals) and no derived state of a name that entered twice; ninth run: the cost of `open` below a rewritten definition; the four full runs of the corpus on the final library are done, figures below; rule (e) exact for the congruence names, the sites outside the rule and nine routes to a wrong known state found by the checks of this step and open at its end, four of them found by the last check, (11) below, and one more suspected; step S4w, part B, closed those four)

**The final library of the step on the pinned corpus** (four full runs, 2026-12-23; 9,332 modules,
443,238 commands): known 3,558 in all four, identical to Lean, with and without the measured
command-kind list; with the opt-in, assumed 297 + 5,009 with the list and 297 + 2,743 without it,
none different from Lean; gap 439,680 without the opt-in, 434,374 / 436,640 with it. Against S4t no
known row moved; 2,656 rows entered the assumed state with the list and 424 without it, all behind
`Batteries.Linter.env_linter`, and 5 rows of `ImportGraph/WorkspaceModel/Build.lean` left it in both.
Against the seventh run's library no row moved. One run takes about 3,200 to 3,300 s of user CPU and
a peak of 1.28 to 1.54 GB (as the system reports it). The paragraphs below were written run by run: a measurement one of them calls not
done was not done on the library of that run, and "the landed step", "the landed state" and "landed
too" mean step S4t (commit 7c0553b1), the state before this step.

The check of S4t (`handover/w11-s4t-check/`, reviewers A and B) found routes to a wrong known
state outside the rule; real Lean settled three from one- or two-line inputs. Step S4v's
first instance wrote the code that puts them under the rule, each by a port of Lean's
predicate where the port holds what it reads, else by the named gap `GeneratedNameInDoubt`
(never "free", never Assumed). Since the step's third instance every input has real Lean's
answer recorded (`lean/`, `gold/`, `gold-src/PlGenT.jsonl`;
`generated_names_fixtures_regenerate` of `tests/frontend_generated_names_lean.rs` answers them
again) and `s4v_inputs_port_side` compares the trees up to the gap: every
refusal Lean gives ("is a reserved name", "has already been declared", "invalid declaration
name … has field", "unknown parser declaration/category/alias", the kind `f.termGo_1`) sits at
the command where the port's gap is, and the controls are known with Lean's trees. Reviewer
B's probes `p1.lean` and `p2.lean` ran (outputs beside them): every case as the reviewer read
the source, except the comment on `open List.headD in`, which Lean answers "unknown
namespace" (an equation lemma of a toolchain definition is realized on demand, no stored
constant, no namespace). The full runs of the final library: above. What is checked:
the port's side of every input of the check (`s4v_inputs_port_side` in
`tests/frontend_generated_names_lean.rs`, moved there from `tests/frontend_plain_lean.rs` in
the second run's third instance, the shared helpers in `tests/plain_support/mod.rs`: the named gap where the reviewers' probes and Lean's source
say Lean refuses or resolves otherwise, known on the controls, `pl_gen_pdef2` known with
Lean's refusal of the second definition as an error) and the seven planted faults on that
side (`s4v_planted_faults_are_caught_port_side`); the existing plain and user-code fixtures
are unchanged (no expectation changed). What the code does:

- names a file generates below a constant it did not declare (the dump is complete only for
  what the toolchain declared): (e) a reserved name (`isReservedName`,
  `Lean/ResolveName.lean:69-70`; every `registerReservedNamePredicate` of the pinned source is
  inventoried in `env::generated` with file, line and what it asks of the prefix) whose prefix
  is a constant: the gap, as the predicates read the prefix's kind, which the shipped data
  does not hold (`syntax (name := Nat.pred.eq_def)`; the number of a numbered shape read by
  `String.isNat`, digit separators included, since the fifth run); (f) names below or beside a
  constant a
  declaring attribute or command was applied to (`attribute [ext]`, `gen_constructor_elims`,
  `method_specs`, `deriving instance … for T`, `gen_injective_theorems%`; recorded by the
  tracker, carried by summaries as `touched`, `SUMMARY_FORMAT` 17; the target resolved as Lean
  resolves an identifier since the fifth run): `Add.ext`, `Add.ext_iff`,
  `Rat.ext_iff`, `T.ofNat` on a toolchain enumeration (also under the opt-in); (g) a
  declaration name `C.s` below a toolchain inductive type `C` (`Monad.pure`,
  `checkIfShadowingStructureField`): the gap; wide in the first two runs (every name below a
  toolchain inductive type), exact since the third run: the gap only for a flattened field of
  a toolchain structure, read from the shipped structure table (below);
- the sites: the resolution of a parser name notes every candidate it passes over
  (`env::names::NotingDecls`; B-F1); the generated kind name notes the name it takes as free
  (A-F4 = B-F2: Lean's `instFoo5_1`, by reviewer A's probe); a parser definition goes through
  `checkNotAlreadyDeclared` (a name the set holds: Lean's refusal, the old value stays; a free
  name is asked; B-F3, A-F7; mode N only, mode G reads its parsers from Lean's tables); the
  identifier of `open N hiding x` / `renaming` / `(x)` and of `export N (x)` notes every miss
  (B-F5);
- planted faults, one per class (caught on the port's side by
  `s4v_planted_faults_are_caught_port_side`; not yet against Lean's trees):
  `ReservedNamesUnchecked`, `TouchedConstantsUnchecked`,
  `ShadowedFieldsUnchecked`, `ParserNameCandidatesUnchecked`, `KindNameLoopUnchecked`,
  `ParserDefNameUnchecked`, `OpenIdUnchecked`; later runs added `PrivateFormUnchecked`,
  `InheritedSetDropped`, `DefinitionListEmpty`, `InductiveListEmpty` and (fourth run, caught
  by `planted_alias_name_unchecked_is_caught` and by the port-side test)
  `AliasNameUnchecked`, `CategoryDeclsUnchecked`, `DeclarationMembersUnchecked`;
- every hit names its rule (`env::generated::DoubtRule`) and its site (`AbsentSite`); its
  text names the command for rules (b) and (f), the prefix for (e), the type for (g); for
  rules (a) and (d) the declarer of the constant above, with the declaring command when it is
  the file's (B-F9, step S4v's second instance: "a declaration under `S` of the file
  (`Lean.Parser.Command.structure`)"; for a constant of a module outside the toolchain only the
  module, as summaries do not record the command), and for rule (c) the auxiliary component
  and the name above it.

Expected cost, not measured: the parser-name resolution notes `curr ++ id` inside every
namespace that is a constant of the file or of a module outside the toolchain (rule (a),
lowercase), and rule (g) makes every unnamed `syntax` / `notation` inside a namespace that is
a toolchain inductive type (`namespace List`, `Nat`, `Option`, ...: inductives, not
structures) the gap: over-width that the shipped flattened fields remove (third run, below).

NOT DONE in step S4v's first instance (the log `handover/w11-s4v.PROGRESS.md` says where it
stands): the fixtures answered by real Lean (inputs written under
`tests/fixtures/frontend/plain/use/pl_gen_{reserved,ext,extstruct,field,enumtc,kind,kindwhere,pdef,pdefinst,pdef2,pname,pname_ctl,openid,openrsv,tmod}.lean`
and `src/PlGenT.lean`, answered by real Lean since the third instance), reviewer B's probes
(run in the third instance), the four full runs, the exact rules
of entry 4 (`Batteries.Linter.env_linter`, `WorkspaceModel`). Step S4v's second instance
(Lean still held by the orchestrator's measurement) added: the reading of entry 4 with the
file and line of every name a generator puts right below a structure without parents
(`env::generated`; a reading, not a rule: no row returns before real Lean answers), its
inputs `pl_gen_structfree` (a free lowercase name against `casesOn`, `rec`, `noConfusion`,
`ctorIdx`, `congr_simp` and a field), `pl_gen_structaux` (`match_1` / `proof_1` of a default
value) and `pl_gen_nsparent` (finding B-F8: a namespace below a structure with a subobject
parent), answered in the third instance: `L.env_linter` and `M.proof_1` register,
`L.casesOn`, `L.rec`, `L.noConfusion`, `L.ctorIdx` and `M.match_1` are declared (Lean's
"has already been declared"), `L.congr_simp` is reserved, `Q0.X` is no namespace and is
refused as a field; reviewer B's case G lists every constant below an `@[ext]` structure
without parents (`casesOn`, `ctorIdx`, `ext`, `ext_iff`, the fields, `mk`, `noConfusion`,
`noConfusionType`, `rec`, `recOn` and `_` names; no `below`, `brecOn` or `ctorElim` for a
structure that is not recursive); the cost of entry 4 while it is not a rule, from the run tables of
S4s and S4t: with the command-kind list 7,121 assumed rows behind `env_linter` and 28 behind
`WorkspaceModel`, without it 424 and 28, none in the plain runs; and the examination of every
other caller of `resolve_global_name` and of every use of the declaration set
(`env::generated`): the pre-resolution of the toolchain's quotations
(`frontend::toolchain_macros`) runs in the toolchain module's own, complete set and concludes
nothing from a name a file adds; the class heads of variables and instances, initializer,
attribute, simproc and `macro` targets, the layered parser declarations, the bodies and types
of parser definitions, alias targets and the own name of Batteries'
`alias` conclude from one or no candidate and are NOT under the rule yet (inputs
`pl_gen_site_{varclass,attr,pdefbody}`, answered in the third instance; alias targets need Batteries); declaration commands
(`def`, `initialize`, `unif_hint`, the expanded `register_option`, Lake's macros, ...) enter
their names without `checkNotAlreadyDeclared`, so where Lean refuses a reserved or inherited
name the port's set holds a constant Lean's lacks (a conclusion from presence, not examined
further). Step S4v's third instance (Lean still held by the orchestrator's measurement at
its start) examined the `private`, `protected` and `_root_` forms (`env::generated`: `_root_`
is removed before any question, a private name is tested by its user name and by itself,
`protected` only removes candidates from Lean's resolution, so a doubt there is wider than
Lean; not narrower as far as the port's hits are Lean's, which the sixth run showed false for
a constant of the file that Lean refused: the presence class below); tried the noting wrapper
of the parser-name site at the sites above
and took it back (at the driver the control `pl_gen_openrsv` became a gap at
`#check @Nat.min.eq_def`, since the user-code scan resolves every identifier of every
command; in `command::pdef` an earlier hit hid the planted fault `KindNameLoopUnchecked`):
those sites need an argument per question, not done; and pinned on the port's side, with the
planted faults, the settled wrong tree of A-F4 = B-F2 (`pl_gen_kind`: the gap at
`syntax "Foo5"` on `instFoo5`), the two-module case of entry 1 (`pl_gen_tmod` importing
`PlGenT`, whose `attribute [ext] Rat.ext` reaches the importer through the summary's
`touched`), finding A-F5 in both runs (`pl_gen_enumtc`: the foreign instance without the
opt-in, and under it the doubt on `Std.Format.FlattenBehavior.ofNat`, never Assumed), the
entry-4 inputs on their wide side and the three site inputs (`pl_gen_site_varclass` and
`pl_gen_site_attr` known: a generated constant there is never of the kind the site asks for;
`pl_gen_site_pdefbody` a gap).

Step S4v, second run (fourth and fifth instances). Entry 4 as a rule: the tracker records every `structure` / `class` without
parents and the conditional members of its closed list (`S.ext`, `S.ext_iff` under `@[ext]`;
`S.ofNat`, `S.ofNat_ctorIdx` with a `deriving` clause); summaries carry them (`parentless`,
`parentless_extra`, `SUMMARY_FORMAT` 18); below such a structure a lowercase component is in
doubt only on the closed list derived from the generators' source (`rec`, `rec_<n>`,
`casesOn`, `recOn`, `below(_<n>)`, `brecOn(_<n>)`, `ctorIdx`, `ctorElimType`, `ctorElim`,
`noConfusionType`, `noConfusion`, `mk`, `match_<n>`, `proof_<n>`, and the names
`isAutoDeclOrPrivate_Internal` lists: `ndrec`, `ndrecOn`, `toCtorIdx`, `ofNat`, `unsafe_…`,
`grind_…`; file and line in `env::generated`), on rule (c), (e) or (f) as before, or a
written auxiliary name; a namespace test below a structure with parents drops the extending
clause (finding B-F8). Real Lean answered the new inputs `pl_gen_structext` (`E.free_name`
registers, `E.ext` refused under `@[ext]`) and `pl_gen_structattr` (`H.ext` registers without
`@[ext]`, `G.ext` refused after `attribute [ext] G`); the expectations of `pl_gen_structfree`,
`pl_gen_structaux` and `pl_gen_nsparent` move to Lean's refusals (`L.casesOn`, `M.match_1`,
`Q0.X`). This repairs the red `frontend_mapping_lean` test (`Mathlib.Util.Superscript`'s
`Mapping.superscript`, a free lowercase name below a structure without parents): green again,
its expectation unchanged. Real Lean also listed every constant below a structure without
parents after a `deriving Repr, BEq, Hashable, Ord, DecidableEq, Inhabited` clause and an
instance written inside its namespace (the step's probe, outside the crate): the closed list's
names, the field, and the instance `SI.instToString`; no `deriving` handler names anything
right below the structure (instances in the current namespace, auxiliary functions below the
instance, `Lean/Elab/Deriving/Util.lean:116-122`; the `BEq` / `Ord` matcher is hygienic,
`Lean/Elab/Deriving/BEq.lean:119`), and the instance name is rule (b)'s gap
(`pl_gen_structinst`: Lean's "has already been declared" at the port's gap). The two-module
case: a structure without parents in the import `PlGenP` reaches the importer through the
summary's `parentless` (`pl_gen_structimp`: `PL.free_name` registers, `PL.casesOn` is the
gap where Lean refuses it). Point 3: a declaration Lean refuses because its own name (or its other form) exists enters nothing in the
tracker (the other refusals of `mkDeclName` and of the member checks are not ported: the open list of step S4v) (mode N; real Lean: `pl_gen_refstruct`, `pl_gen_refwhere`, `pl_gen_refderiv`, all
three free names register in Lean; the port: known, and two named gaps on the wide side;
`pl_gen_refinst`, a refused `instance` and a refused `@[simp] theorem` with free names below
them: known with Lean's trees). Rule (e) at the congruence names: `pl_gen_congr` (real Lean:
`Nat.add.congr_simp` and `g.hcongr_1` "is a reserved name", `Nat.noSuchConst.congr_simp` and
`Nat.add.hcongr_x` register; the port: the gap at `Nat.add.congr_simp`, the two free names
before it known; `FrontendFault::ReservedNamesUnchecked` caught by it as well). Lean's predicate
asks only `env.contains p` (`Lean/Meta/CongrTheorems.lean:408-411`), so its refusal can be
ported exactly; that is not done (the gap stays, the wide side).
Planted `FrontendFault::{ParentlessConditionDropped, ClosedListOnTouched,
RefusedDeclarationsEntered}`, each caught by `s4v_planted_faults_are_caught_port_side` (with
the seven faults of entries 1 and 2). Measured on the final library (fifth instance): the
default suite (87 binaries, every one with rc 0), the doc tests, and the regeneration tests
against real Lean (`plain_fixtures_regenerate`, `limit_defaults_are_leans`,
`usercode_fixtures_regenerate`, `mapping_fixtures_regenerate`, `classes_table_regenerates`).
First causes of the opt-in runs (S4s against S4t): the only new
or larger first causes in S4t are the doubts on `Batteries.Linter.env_linter` and
`WorkspaceModel`, both of entry 4.

The four full runs of the final library (second run, third instance; tables
`handover/w11-s4v-work/i5/full-{m,n,am,an}`, comparisons `i5/cmp/`, `i6/entered-check.out`),
row for row against S4t's and S4s's: 0 known rows differ from Lean in all four; 0 rows
entered against S4s; against S4t exactly 365 rows entered the assumed set (with and without
the command-kind list), every one known or assumed in S4s, behind `Batteries.Linter.env_linter`
in S4t, and identical to Lean (entry 4's closed list); none returned behind `WorkspaceModel`
(its namespace doubt is gone, B-F8, but the same rows now stop earlier, below). Known 3,541
in all four runs (S4t 3,558: 17 left); assumed with the opt-in 297 + 1,861 with the list and
297 + 1,827 without (S4t 189 + 2,466 and 189 + 2,432; 862 assumed rows left in 25 files).
Two assumed rows end in the parse-time gap `GeneratedNameAtParse` (no tree claimed; the run
table counts them as "assumed, not identical": `Aesop/Script/UScript.lean` #7 and
`Aesop/Script/SpecificTactics.lean` #16). Every row that left is a doubt on the WIDE side
(Lean accepts the name), so the rules below are too wide and their exact forms are the repair
(open): rule (g) at a kind name inside a toolchain inductive that is no structure
(`List.«term_<+~_»`, 574 rows; `Float.Model.UnpackedFloat.tacticCases_uf_`, 122: the shipped
data has no structure flag or flattened fields); rule (a) at the parser-name candidates of
B-F1 below a definition of the file (`Aesop.Script.UScript.tacticSeq` and
`Aesop.Script.TacticBuilder.binderIdent` at the parse, 126 rows; `Batteries.Util.LibraryNote.ident`
of `elab "library_note " name:ident`, 28 rows: Lean generates no such name below a
definition, the suffix list per kind of constant is not kept); rule (a) below a structure with
parents at a `def` whose value the port reads (`ImportGraph.Lake.WorkspaceSummary.exeName`, the
17 known rows and 29 assumed: the parent `BaseWorkspace`'s fields are written in the package,
no `exeName` among them; the inherited fields are not computed). First causes after entry 4
(opt-in runs): `Batteries.Util.LibraryNote.ident` is now the first cause of 418,572 imported
rows with the list (395,196 without), in S4s's place of the toolchain macros not ported and in
S4t's place of `env_linter`; `List.«term_<+~_»` of 15,995 + 1,502. The whole fault suite:
the 38 binaries of the fifth instance and the first six of the rest (`i5/f6-suite.log`) with
rc 0 and no failure; the other 54 were not run in that run of the step (later runs ran the
whole suite).

Step S4v, third run (first instance): **rule (a) per kind of constant** replaces the wide
rule below a definition and below an inductive type. The tracker records the kind of the
constant each declaration command makes (`env::generated::DeclKind`: `def`, `theorem`,
`abbrev`, `opaque`, `axiom`, a named `instance`, `inductive`, `class inductive`, `structure`;
the constant's own name, not its members, not a declaration Lean refuses), module summaries
carry it (`decl_kinds`, `SUMMARY_FORMAT` 19: cached summaries of format 18 are refused and
rebuilt), and below a constant with a kind a lowercase component is in doubt only when it is on
the list of the kind, derived from the generators' source (file and line in `env::generated`):
below a definition the auxiliary declarations of `mkAuxDeclName` (`match_…`, `unsafe_…`,
`grind_…`, and `proof_…` as Lean's own list `isAutoDeclOrPrivate_Internal` has it), `mutual`,
`formatter`, `parenthesizer`, `getArgs`, `mdRenderer`, `spec` and the reserved shapes; below
an inductive type the closed list of entry 4. Real Lean answered the port's own inputs
(`pl_gen_defkind`: a free name registers below a `def`, a `theorem`, an `abbrev`, an `opaque`
and an `axiom`, `d.match_1` is refused; `pl_gen_indkind`: `I.free_name` registers,
`I.casesOn` refused; `pl_gen_instkind`: the same below a named instance of a class of the file, `ik.match_1`
refused; `pl_gen_defkindimp`: the kind of an imported definition through the summary;
`pl_gen_defpname`: the parser-name candidate `US.ident` below a definition is absent, the
shape of `Aesop.Script.UScript.tacticSeq`, `TacticBuilder.binderIdent` and
`Batteries.Util.LibraryNote.ident`; `pl_gen_refkind`: a declaration whose own name Lean may
have generated gets no kind, as Lean refuses `theorem Ev.below` after an inductive predicate `Ev`
and holds `Ev.below.rec`). Planted `FrontendFault::{DefinitionListEmpty,
InductiveListEmpty}`. The search of the source behind the lists found two classes of
declaring attributes the inventory of entry 1 lacked, now under rule (f): the documentation
attributes (`doc_role`, `doc_code_block`, `doc_directive`, `doc_command`: `c.getArgs`;
`doc_inline_md`, `doc_block_md`: `c.mdRenderer`; with their `builtin_` forms) and the forcing
parser hooks (`run_parser_attribute_hooks`, `run_builtin_parser_attribute_hooks`:
`c.formatter`, `c.parenthesizer` below an imported constant). NOT MEASURED YET on the corpus:
the four full runs, the whole default suite and the whole fault suite of this library are the
next instance's (the figures above are those of the library before this rule). Still wide
(open, in this order): the inherited fields of a structure with parents (real Lean's answers
on a diamond, a named parent, an abbreviation and a toolchain class as parents are recorded
in `handover/w11-s4v-work/i7/probe/parents.out`: the names Lean refuses below `S` are the
closed list, the flattened fields of `S` and of every ancestor, and the projection of every
parent, `h` for `extends h : P`, else `to<P>` of the structure the parent unfolds to); rule
(g) by shipped data; rule (e) exact for the congruence names; a constant without a kind (a
constructor, a field, a constant of a `coinductive` declaration; the declarations of a
`mutual` block have their kinds, as the third instance showed with real Lean); the
parser definitions a forced parser-hook compilation reaches through the value of its target.

Step S4v, third run (second instance): **rule (g) exact by shipped data** and **the inherited
fields of written parents**. (1) `data/core.structures.jsonl` (2,657 structures of
`import Lean, Lake`, 198 with parents, 9,787 flattened fields; 295 KB) holds what Lean's
structure extension records for every toolchain structure: the direct fields in constructor
order, the subobject fields, the parents with their subobject flag and projection, and the
answer of `getStructureFieldsFlattened`; it is written by `tools/lean-grammar-dump`
(`grammardump structures`, `GD/Structures.lean`), listed in `data/MANIFEST` and `NOTICE`,
read by `env::structures` and regenerated byte for byte by `tests/structures_table.rs`
(ignored; its planted run without Lake must differ). Rule (g) now names the gap exactly where
Lean's `checkIfShadowingStructureField` refuses: a declaration name `C.s` with `C` a toolchain
structure and `s` one of its flattened fields. Below `List`, `Nat`, `Option`,
`Float.Model.UnpackedFloat` (inductive types, no structures) and for a name that is no field
nothing is in doubt by this rule. Real Lean (`pl_gen_tcfield`): free names register below
`List`, `Prod` and `Monad`, the kind name of an infix declared in `namespace List` is taken,
`Prod.fst` and `Monad.map` are refused. (2) Below a structure of a file with parents, the
names Lean refuses are the flattened fields and the projections of the direct parents; the
port computes them as Lean's structure elaborator does (`env::structure_parents`, a port of
`withParents`, `withStruct`, `withStructFields` and `withStructField` of
`Lean/Elab/Structure.lean`: a parent is embedded as a subobject unless one of its fields is
there already, then its new fields are copied and its projection is a constant of its own)
from the written field names and the records of the parents: of the file, of an imported
module (summary record `decl_structs`, `SUMMARY_FORMAT` 20: cached summaries of format 19 are
refused and rebuilt) or of the toolchain table. Below a structure with such a record a name
is in doubt only as a flattened field, a parent projection, a name of the closed list of entry
4, a conditional member or a written auxiliary name, lowercase and uppercase alike. The port
checks its derivation against Lean's own data: each of the 198 toolchain structures with
parents, elaborated again from its parents and new fields, gives the record Lean stored. Real
Lean answered the port's inputs: `pl_gen_parents` (below a diamond a free lowercase and
uppercase name register, `E.toA` registers below `structure E extends h : A`, a free name
registers below a structure that extends the toolchain class `ToString`; the inherited `D.a`
is refused), `pl_gen_parentscopy` (`D.toC`, the projection of a copied parent, is "already
declared"), `pl_gen_parentsanc` (`D.toA`, an ancestor's subobject projection, is a field),
`pl_gen_parentstc` (`G.toString` from the toolchain parent), `pl_gen_parentsimp` (the record
of an imported module's structure through its summary). Planted
`FrontendFault::InheritedSetDropped`. Found on the way and closed: the sets of entry 4
(`parentless`, `parentless_extra`) are kept by user name, so a private structure without
parents of one module and a public constant of the same user name in another shared a key;
the closed list now answers only where the kind, the record and the extending set of the
constant itself do not contradict it. A second hole of entry 4, closed: a structure whose own
name Lean may have generated was given the closed list although Lean refuses it and holds the
generator's constant (`pl_gen_refparentless`: after an inductive predicate `Ev`, `structure
Ev.below` is "already declared" and `Ev.below.step` is a constructor of the generated type);
such a structure now gets no list, no kind and no record. STILL WIDE (open): a structure whose parent the port
cannot place keeps every name below it in doubt (an abbreviation that unfolds to a structure,
`pl_gen_parentsabbr`, where Lean registers the name; a local variable, an overloaded or
possibly generated name, a parent type that is no application of an identifier, a structure
made by a macro); where Lean refuses a field name the port names the gap and
does not give Lean's refusal with its message; rule (e) at `congr_simp` / `hcongr_<n>`; the
records of a declaration Lean refuses (`pl_gen_refwhere`, `pl_gen_refderiv`); a constant
without a kind. MEASURED on this library: the doc tests (116), the thirteen planted faults of the step, the
regeneration against real Lean of the structure table and of every S4v input, and the static
gates; the package is 5.1 MiB compressed. The whole default suite (89 binaries) ran at the
end of the instance; its totals are in the step's result (`handover/w11-s4v.result.json`). A
small corpus run (roots `Batteries` and the 49 modules of `ImportGraph`, with the opt-in, 222
files, 4,964 rows; the library before the wording of one message changed): known 2,164
identical and 0 different, assumed 2,594 identical and 0 different, gap 206 (toolchain macros
not ported). Row for row: against the second run 1,754 rows return to the assumed set and 17
to the known set (behind `List.«term_<+~_»` 925, `Batteries.Util.LibraryNote.ident` 667,
`Float.Model.UnpackedFloat.tacticCases_uf_` 122, `ImportGraph.Lake.WorkspaceSummary.exeName`
40 and the 17 known), none leaves; against S4t 1,322 rows enter, every one behind the two
doubts of entry 4 (`Batteries.Linter.env_linter` 1,294, `WorkspaceModel` 28); against S4s
every row is in the same class. NOT MEASURED on this library: the four full runs and the
whole fault suite.

Step S4v, third run (third instance): **the private form of a declaration name**, and items 1
to 3 attacked with real Lean. (1) A route to a wrong known state, found with real Lean and
closed. `checkNotAlreadyDeclared` (`Lean/Elab/DeclModifiers.lean:44-55`) asks the other form of
a declaration name too: the private form `mkPrivateName env declName` of a public name, the
user name of a private one; and the names Lean generates below a private constant are private
names. Real Lean (`pl_gen_privconst`, `pl_gen_privgen`, `pl_gen_privmatch`, `pl_gen_privrev`):
after `private def foo` it refuses `syntax (name := foo)` ("a private declaration `foo` has
already been declared"); below a private structure `PS` the public `PS.casesOn`; below a
private definition `g` with a `match` the public `g.match_1`; after `def pubc` the `local
syntax (name := pubc)` ("a non-private declaration …"); a free name registers in each. The port
registered every one of the four in a known state (the first run's examination of the private
forms had looked at the user name of a private name only). The declaration-name sites (the
name of a `syntax`, of a syntax abbreviation, of a parser definition, the generated kind name)
now ask the other form as well (`env::decls`, `FileDecls::record_absent`: the constant itself,
rules (a) to (d) and (f), rule (e)); a hit is the named gap (`DoubtRule::PrivateForm`), never
a known state; Lean's refusal with its message stays ported at parser definitions only.
Planted `FrontendFault::PrivateFormUnchecked`. (2) Inputs written against items 1 to 3, each
answered by real Lean, each as the code has it: the parent of a structure is resolved in the
scope of its command (`pl_gen_parentsns`: `structure N.B extends C` is elaborated inside
`namespace N` and takes `N.C`, so `N.B.x` of the root `C` registers and `N.B.y` is refused;
since the sixth run that input gets no record, see (6), and `pl_gen_parentsnsown` pins this;
`pl_gen_parentsopen`: through `open X in`; `pl_gen_parentsexport`: through the alias of
`export X (P)`); the declarations of a `mutual` block have their kinds and a structure there
its record (`pl_gen_mutualkind`: free names register below a function and both types of a
block, `A.below_1` is refused; `pl_gen_mutualstruct`: `MS.p`, inherited inside a block, is
refused). `env::generated` and this file said a constant of a `mutual` block has no kind and a
structure there no record; the tracker enters the declarations of a block one by one (since the
eighth run in the namespace of the block, (8) below) and records both, and Lean generates there
the names of the same lists: the sentences are corrected. Two probes outside the crate (`handover/w11-s4v-work/i9/probe/`, with a checker
that re-types the lists): real Lean printed every constant of a module of 28 definitions, 22
theorems, 9 named instances, 9 inductive types and 6 structures written in many forms (503
constants) and of a module of `mutual` blocks (193); each of the 264 and 116 names right below
a written constant is on the list of the kind of that constant. (3) MEASURED on the library
with (1): the unit tests, the S4v inputs (49 with the nine of this instance) with Lean's
trees, the planted faults of the step, the regeneration of every S4v input against real Lean,
a small corpus run (`Batteries` and `ImportGraph`, the roots of the second instance's)
compared row for row with the one before (1), and the static gates; the figures are in the
step's result (`handover/w11-s4v.result.json`). NOT MEASURED on the library of the third run,
with or without (1): the four full runs of the corpus (started in this instance on the
library before (1) and stopped unfinished: under the load of the machine they could not end
inside the instance), the whole default suite on the library with (1), the whole fault
suite.

Step S4v, fourth run: **the name of Batteries' `alias` and its siblings**. (1) Found by
reading in the third run and confirmed by real Lean: Batteries' `alias` of a description
constant entered its name after a bare `env.contains` (`command::pdef::decl_alias`), though
Lean runs `mkDeclName` and `checkNotAlreadyDeclared` there (`Batteries/Tactic/Alias.lean:190,
208`). Real Lean (`tests/fixtures/frontend/batteries_alias/use/u_gen_*.lean`, each with a free
control that registers) refuses `alias GS.rec` below a structure of the file and `alias
dm.match_1` below a definition with a `match` ("has already been declared"), `alias
Nat.pred.eq_def` ("is a reserved name"), `alias GP.x` for a field `GP` inherits ("structure
`GP` has field `x`"), and the other form both ways ("a private declaration `pv`", "a
non-private declaration `pb`"). The site now calls the port of `checkNotAlreadyDeclared` that
the parser definitions use (`command::pdef::decl`; site `AbsentSite::AliasName`): the other
form of the name is Lean's refusal, every other refused name the named gap
`GeneratedNameInDoubt`; planted `FrontendFault::AliasNameUnchecked`. (2) The search for its
siblings (the places that enter a name into the declarations, the kinds or the parser tables
of a file, found by the uses of `add_const`, `add_alias`, `register_one` and the effects'
namespaces; the table with the verdict of each place is in `env::generated`; not read one by
one: `initialize`, `register_option`, `register_simp_attr`, `binder_predicate`,
`declare_simp_like_tactic`, `declare_config_elab`, the toolchain macros, unexpander names) found one more
route: `declare_syntax_cat c` registered its quotation parser `c.quot` with no test at all,
though Lean elaborates `@[term_parser] def c.quot` and `def Lean.Parser.Category.c` as
commands of their own, each through `checkNotAlreadyDeclared`. Real Lean (`pl_gen_catquot`,
`pl_gen_catquotpriv`): after `def foocat.quot` (or `private def foocat.quot`) the quotation
parser is refused, the category stays, and `` `(foocat| x)`` is read by
`Lean.Parser.Term.dynamicQuot`; the port read it with `foocat.quot`, a wrong tree in a known
state. Both `def`s now run the same check (`command::category`); planted
`FrontendFault::CategoryDeclsUnchecked`. The other places ask already, cannot be reached by a
generated name, or ask what Lean asks, except one: the tracker's entry of every declaration
(`env::context`, `register_declarations`) asked only the presence of the name and of its other
form, so a declaration Lean refuses because its name is an inherited field, a generated or a
reserved name still entered with its members. Real Lean (`pl_gen_trkfield`, `pl_gen_trkrec`,
`pl_gen_trkreserved`, each with a free control below the same constant): after the refused
`structure GP.x` (`GP` inherits `x`), `structure GS.rec` or `structure Nat.pred.eq_def`,
`syntax (name := GP.x.a)` (`GS.rec.b`, `Nat.pred.eq_def.c`) registers; the port refused it in
a known state. (3) Repaired in the fourth run's second instance: before it enters the members
of a declaration, the tracker asks the declaration's constant as a declaration name (site
`AbsentSite::Declaration`: rules (a) to (g) and the other form), and a hit is the named gap
`GeneratedNameInDoubt` at the declaration; planted `FrontendFault::DeclarationMembersUnchecked`.
A declaration without members is not asked at that site. (Corrected in the fifth run by finding
B-G4 of the check of this step:) the tracker enters nothing of a declaration that Lean refuses
because its own name, its private form or its user name exists. It does not port the other
refusals of `mkDeclName` and of the member checks (a
constructor or field name already declared, a field written twice, another member of the same
`mutual` block) and enters such declarations whole: open (the list below). A declaration
without members whose name is an inherited field is refused by Lean, which holds no constant of
that name; the port holds one. With it the gap of
`pl_gen_refparentless` moved from `syntax (name := Ev.below.step)` to the refused `structure
Ev.below` itself (real Lean: "`Ev.below` has already been declared" at that structure). (4)
Measured in the fourth run's third instance on the final library: the whole default suite and
the whole fault suite, every binary green; the whole fault suite showed that the planted
`FrontendFault::WrittenAuxNamesDropped` no longer reaches `pl_gen_parent` (`S.Hp`) and
`pl_gen_inherit` (`S.X`): since the third run another source of rule (a) (the record of a
structure whose parents the port can place) puts the same names in doubt, so the gap stays
under the fault. The fault is now pinned by `pl_gen_kindwhere` (the `where` auxiliary
`f.termGo` read as free gives the kind name `f.termGo` where Lean gives `f.termGo_1`), and two
inputs answered by real Lean pin the refusals below a parent the record cannot place
(`pl_gen_parentsabbrfield`: "structure `F` has field `a`"; `pl_gen_parentsabbrproj`: the named
projection `G.h`; both gaps, also under the fault). The four full runs of the
step's final library are at the head of this section.

(5) The fifth run repaired the two routes to a wrong known state that the read-only check of
this step (`handover/w11-s4v-check/`, reviewers A and B, probes answered by real Lean) found
OPENED by the step itself (in S4t every lowercase component below a declared constant of the
file was in doubt; the step's lists per kind show these names free). Finding A3: the numbered
reserved shapes (`eq_<n>`, `hcongr_<n>`, `congr_eq_<n>`) were tested with ASCII digits only,
while Lean tests `String.isNat` (`Lean/Meta/Eqns.lean:58-59`,
`Lean/Meta/CongrTheorems.lean:396-397`, `Lean/Meta/Match/Basic.lean:316-317`), which admits a
`_` between two digits (`Init/Data/String/Slice/Numeric.lean:45-60`); `env::decls::string_is_nat`
ports it and every reserved test uses it (the table of every digit test of `src/` is in
`env::generated`). Real Lean: `pl_gen_isnat` (`Nat.pred.eq_x`, `eq_1_`, `eq_1__0`, `eq__1`
register; `Nat.pred.eq_1_0` is reserved), `pl_gen_isnathc` (`Nat.pred.hcongr_1_0`),
`pl_gen_isnatdef` (`fR.eq_1_0` below a definition of the file); planted
`FrontendFault::NumberSeparatorsUnchecked`. Finding A1: rule (f)'s touched set recorded the
target of a declaring attribute or command as `p ++ id` and the simple opens' `N ++ id` only;
Lean resolves the target as an identifier. The fifth run took every name the port's own
stopping resolution asks or finds (explicit opens, renamings, `export` aliases, `_root_`,
private forms); that did not close the finding behind a constant the port holds and Lean
refused, and the sixth run replaced it by an enumeration that does not read the port's set
((6) below). Real Lean: `pl_gen_touchopen` (with the control
`N4.S4.ext`, which registers; also under the opt-in, where the doubt stays the gap),
`pl_gen_touchopeniff`, `pl_gen_touchexport`, `pl_gen_touchrename`, `pl_gen_touchderiv`
(`N5.E5.ofNat`; without the opt-in the file's `deriving instance` is the first gap, under it
the doubt), `pl_gen_touchpriv` (after `attribute [ext] PS` on a private structure Lean refuses
`syntax (name := PS.ext)`: "a private declaration `PS.ext` has already been declared");
planted `FrontendFault::TouchedCandidatesDropped`. The table of the recorders that feed a rule
from an identifier of the text, with the resolution each uses and its verdict, is in
`env::generated`.

(6) The sixth run repaired what a narrow check of the fifth run
(`handover/w11-s4v5-check/review.json`, probes Q1, R1, R2, F1 answered by real Lean) found:
finding A3's repair stands, finding A1's was not closed, and a recorder of the third run had
the same fault. Their cause was one sentence: "the port's set is a lower bound of Lean's
environment". It is not: the port holds constants Lean refused (a declaration whose name is an
inherited field, a type with a member Lean refuses, in general every declaration Lean rejects
for a reason the port does not port), and the port's resolution, which returns at its first hit
as Lean's does, stops at such a constant where Lean goes on. The rule of the run: no
conclusion that makes a state known rests on "the first hit of the port's resolution is
Lean's" when that hit is a constant declared by the file being read; a hit on a constant of an
imported module is certain, because the import succeeded (that last sentence is untrue for a
module read from its text, and the seventh run replaced the rule: (7) below). Finding F1, rule
(f)'s touched set:
it is now the enumeration of every name Lean's `resolveGlobalName` can ask for the target, at
every stage and whatever an earlier stage found, read from the identifier, the current
namespace, the open declarations and the alias table and never from the declaration set
(but those two tables were the port's own, built by its stopping resolution: (7) below)
(`env::names::resolution_asks`, with each stage's line of `Lean/ResolveName.lean`: the
namespace walk, the exact name and `_root_`, the private forms, simple opens with their
`hiding` lists, explicit opens and renamings, `export` aliases; only the round without a field
access, because the declaring attributes and commands filter the others,
`filterFieldList`, `Lean/ResolveName.lean:376-379`). Real Lean: `pl_gen_touchref` (inside
`namespace Q`, `theorem Glob` is refused as an inherited field and held by the port;
`open N2 (Glob)`, `attribute [ext] Glob` declares `N2.Glob.ext`; with the control `N4.S4.ext`,
which registers), `pl_gen_touchreftwice` (behind a structure with a field written twice),
`pl_gen_touchrefexport` (the target behind an `export` alias of the root); planted
`FrontendFault::TouchedStopsAtFirstHit` (the fifth run's set), caught by these three and by
none of the fifth run's four. Finding F2, the parents of a structure: the record of flattened
fields is made only when each parent's hit is a constant of an imported module, or a constant
of the file while no other name of that enumeration (any stage, any round of the projection
loop) is a constant the port holds or one Lean may hold (generated or reserved); else no
record, and every component below the structure is in doubt as in step S4t. The argument for
the remaining case (the file's constant is the only candidate: if Lean refused it, the
`extends` fails and Lean holds no structure of that name) is in the module documentation of
`env::context::structs`, conclusion by conclusion. Real Lean: `pl_gen_parentref` (inside
`namespace M` the refused `M.P` hides the root `P`: `M.R.toP : M.R → P`, `M.R.Glob` is refused,
`M.R.Other` registers; the port has the gap at the first of them), `pl_gen_parentrefopen` (the
parent behind `open N (P)`), and the control `pl_gen_parentown` (the file's own parent the only
candidate: the record is made, `M.R.Other` and `M.R.other_name` register, `M.R.Glob` is the
gap); planted `FrontendFault::ParentFirstHitTaken`. ONE EXPECTATION OF THE THIRD RUN CHANGED
with this rule: `pl_gen_parentsns` (`structure N.B extends C` with `N.C` and a root `C` in the
file) is that shape with nothing refused, so it gets no record any more and its gap moved from
`N.B.y` to `N.B.x`, a name Lean registers (the cost of the rule: the port cannot tell this
file from one where Lean refused `N.C`); `pl_gen_parentsnsown` (the same without the root
`C`, answered by real Lean) keeps its record and pins the resolution inside the namespace of
the declaration's name. `pl_gen_touchref` and `pl_gen_parentref`
also run under the opt-in: the same gap, no row Assumed where Lean's tree differs. Of the
fifth run's inputs, `pl_gen_touchopeniff`, `pl_gen_touchexport`, `pl_gen_touchrename` and
`pl_gen_touchderiv` gained a free control in the same file (`N4.S4.ext_iff`, `N4.S4.ext`,
`N4.E4.free_name`: Lean accepts each and the port registers it), regenerated against real
Lean; `pl_gen_touchderiv` and `pl_gen_touchpriv` are answered by real Lean but pin neither
fault (`N5.E5.ofNat` is on the inductive list whatever is touched; `PS` is touched by the
namespace prefixes alone). A default-run test (`touched_set_survives_the_summary`) shows the
touched set, with the private forms and their user names, written to a module summary and read
back unchanged; `s4v_sixth_run_faults_are_caught` (fault build) shows the three faults of this
run on their inputs alone, in a short run. The table of every place that concludes from a hit, with what follows when the
hit is a constant of the file that Lean refused and with the landed step beside it, is in the
module documentation of `env::generated`. The tracker's recorders moved to
`src/env/context/record.rs` (the file limit). The same table showed two more routes OPENED BY
THIS STEP and not by the landed one, both the refusal of a second declaration concluded from a
constant of the file; the second instance of the sixth run settled both with real Lean and
repaired them by the rule of the run. (i) The tracker (`refused_as_declared`, second run):
`structure X where x : Nat; x : Nat` is refused by Lean and held by the port; Lean ACCEPTS a
second `structure X where Glob : Nat` and then refuses the name `X.Glob` (a field), where the
port had refused the second declaration and shown `X.Glob` free in a known state
(`pl_gen_redecl`). (ii) The port of `checkNotAlreadyDeclared` for parser definitions and for
the two definitions of `declare_syntax_cat` (first and fourth run): after `protected def p :
Lean.ParserDescr := …` at the root (refused by Lean, held by the port) a second `def p` is
accepted and `p` is its value, where the port kept the first (`pl_gen_redeclpdef`: Lean reads
`x bb`; since step S4w, part B, the gap stands at the `protected` definition itself, and
`pl_gen_redeclpfield` shows the gap at a second parser definition); after a refused `structure foocat.quot`, `declare_syntax_cat foocat` registers its
quotation parser, where the port registered none (`pl_gen_redeclcat`). The landed step entered
the second declaration in each case (it has the mirror routes). The text does not tell these
files from the ones where Lean refuses the second declaration, so since this run a second
declaration of a name the FILE declared is the named gap (`DoubtRule::Redeclared`: "Lean
refused one of the two declarations of the name and the text does not show which"), with and
without the opt-in, and Lean's refusal is concluded only where a module of the TOOLCHAIN declares the
name (the sixth run said "an imported module"; the seventh corrected it, (7) below;
`pl_gen_redeclimp`: `structure Prod` is
refused, `Prod.Glob` registers). A file Lean accepts declares no name twice, so the gap costs
nothing on a valid file. The rule asks only a name the port read: the handler of definitions
reads the name of a definition as the anonymous name where a macro's expansion put an
identifier in the place of the whole `declId` node (`def $x := 1`; Lean's `expandDeclIdCore`
reads that identifier; the port's `read_def` did not until the seventh run), so two such
definitions of one expansion meet under one unread name; a hit on the anonymous name is neither
Lean's refusal nor the gap, as in the landed step, which had no check there (found by
`g_n0_s2b_fixtures_from_text_alone` on the valid file `files/s2b_c01_cmd_macro`, command
`two_defs b1 b2`, which was a gap for a moment in this run). Seven expectations changed for it, each where Lean does refuse the
second declaration and the port now names the gap there instead of a known state:
`pl_gen_refstruct`, `pl_gen_refinst`, `pl_gen_pdef2`, `pl_gen_catquot`, `pl_gen_catquotpriv`
(known before), `pl_gen_refwhere`, `pl_gen_refderiv` (their gap moved to the second
declaration). Planted fault `FrontendFault::RedeclaredUnchecked` (the hits of the rule dropped:
the fifth run's behaviour), caught by the three inputs where Lean accepts the second
declaration and not by the control. The same holds for a second declaration by Batteries'
`alias` (the tracker reads its name as a declaration, and the alias site calls the same port
of `checkNotAlreadyDeclared`): `batteries_alias/use/u_gen_priv.lean` and `u_gen_privrev.lean`
(an alias whose other form, private against public, the file declared; Lean refuses it) keep
Lean's refusal as their message and are named gaps at the alias since this run (two more
changed expectations, in `tests/frontend_batteries_alias_lean.rs`). NOT DONE in the sixth run
(its result says exactly what): the reason for a dropped record in the gap's message.

(7) The seventh run repairs the CLASS of the fault four checks in a row found one instance of
(the check of the sixth run: `handover/w11-s4v6-check/`, two reviewers, probes P1, P2, P3,
b1mod, B3_nsmacro answered by real Lean). The port holds constants Lean may not hold: every
constant it entered from TEXT. The sixth run's rule spoke only of the first hit of the port's
resolution on a constant of the file. **The rule since the seventh run: presence has three
values.** A constant is CERTAIN only when a module of the toolchain declares it (shipped data,
written from Lean's own environment; `env::FileDecls::is_certain`). Every constant the port
entered from text is DOUBTFUL, Lean may hold it or not: the constants of the file being read
and the constants of the summary of every module outside the toolchain. "The import
succeeded" does not make the second kind certain: Lean writes the `.olean` whenever no error
was REPORTED (`Lean/Elab/Frontend.lean:385-392`), and `#guard_msgs in` swallows the refusal of
a declaration (`Lean/Elab/GuardMsgs.lean:240-242`), so a module that compiles can hold, in the
port's summary, a constant Lean refused (finding B1-F1; real Lean: `src/PlGenB.lean` with its
importers `pl_gen_sumparent` and `pl_gen_sumredecl`). What the run changed:
- *the open table and the alias table* (findings F-a1, F-a2). The port builds the open
  declarations of `open N (x)`, `open N hiding x`, `open N renaming x → y` and the aliases of
  `export` with its stopping resolution (`resolveId`, `Lean/Elab/Open.lean:39-44`: `N.x` when
  the environment holds it, else `resolveGlobalConstNoOverloadCore`), and the namespace of
  every form with a walk that stops at the first namespace held
  (`Lean/ResolveName.lean:237-272`). Behind a doubtful constant or namespace Lean's entry is
  another one. The tracker now keeps, beside its own tables, every entry Lean CAN have and the
  port did not add, with one exception known today: an `open` or `export` that is a later part
  of one command and names a namespace an earlier part declared (R3A-3, point (11); by reading,
  the probe is of a simple `open`). There Lean's entry is in neither the port's table nor the
  possible ones, and the two readers named below miss it too (`env::context::open`, with the table of the three branching places and
  the argument why a wider table is the safe side): the namespaces of the walk up to the first
  certain one, the targets Lean's fallback can ask for `N.x` that the port holds or cannot
  exclude, for each form the open declaration or alias they give. They are kept for the whole
  file, the possible alias targets go to the module summary (`possible_exports`,
  `SUMMARY_FORMAT` 21), and they are read by the step's two readers only: rule (f)'s touched
  set and the certainty test of a structure's parents. The port's own tables and the stopping
  resolution of every other consumer are unchanged. Real Lean: `pl_gen_tblopen`,
  `pl_gen_tblexport` (the two cases of probe P1: `Z.N.Glob.ext` and `W.M.Glob2.ext` 'has
  already been declared'), `pl_gen_tblparent` (probe P2: `R.Foo` is an inherited field);
  planted `FrontendFault::TablesReadAsLeans`;
- *constants of a summary written from text* (finding B1-F1): the refusal of a declaration is
  concluded only where a toolchain module declares the name; a hit on a constant of such a
  summary at a declaring site (the tracker, parser definitions, `declare_syntax_cat`,
  Batteries' `alias`) is the named gap (`DoubtRule::Redeclared`, naming the module), and a
  parent of a structure that is such a constant gives a record only when no other name Lean's
  resolution can ask is held or in doubt (the condition the sixth run set for a parent of the
  file itself); planted `FrontendFault::SummaryConstantsCertain`. The narrower rule (only the
  declarations under an error-swallowing carrier are doubtful, the summary recording the
  carrier) is NOT taken: it is the way to win rows back, and it would have to show every
  carrier of the toolchain that swallows an error and that the port read the declared name as
  Lean did;
- *the name of a definition whose `declId` position holds an identifier* (finding B3-F3): read
  as `expandDeclIdCore` reads it (`Lean/Elab/DeclModifiers.lean:298-304`) in
  `command::pdef::decl`; before, the definition was entered under the name of the current
  namespace. Real Lean: `pl_gen_declidns`, `pl_gen_declidpdef`;
- the round-trip test `step_fields_survive_the_summary` pins `decl_kinds`, `decl_structs`
  ("no record" apart from "a record without parents") and `possible_exports`.
**The table of reads** (seventh run, second instance): section 4 of the module doc of
`env::generated` has one row for every read of port state on the way to a conclusion of the
step, with its source (toolchain data, presence of a constant entered from text, a table built
by a branching resolution, the command's own text) and the argument for both readings of what
it finds, or the word WIDE (since the eighth run also the context of each resolution and every
place a name can enter twice; the arguments of at least these rows do not hold in every case:
`below_variable_let_rec`, `check_not_already_declared`, `enter_handler_constants`,
`record_absent`, `reserved_doubt`, `lean_opens`, `lean_namespaces` and `lean_open_decls`: (11)
below). The search that makes it is written there, and the test
`the_table_of_reads_names_every_reader` (`tests/generated_table_of_reads.rs`) runs it. Making the table and reviewing the first
instance's repairs found five more wrong known states of the same class, each settled by real
Lean and repaired there:
- *a toolchain constant reached through a table entry Lean does not have* is not the parent
  Lean takes. Behind a refused `structure Meta.Simp`, `open Simp (Config)` gives the port
  `Lean.Meta.Simp.Config` and Lean the root `Simp.Config` (`pl_gen_tblnscert`), and `export
  Simp (Config)` gives the port an alias that hides the root `Config` Lean takes
  (`pl_gen_tblalias`). A certain hit now counts only where the text names the constant itself
  (a prefix of the current namespace and the identifier); otherwise it is judged like a
  doubtful one. Planted `FrontendFault::CertainHitTrusted`. Nor does it count where the port
  passed over a constant read from text because that text says `protected`: when Lean refused
  the protected declaration and another module declares the name without the modifier, Lean
  stops there (`pl_gen_sumprot`, `src/PlGenE.lean`, `src/PlGenF.lean`). Planted
  `FrontendFault::ProtectedFlagTrusted`;
- *a level left out because the port holds its name*: rule (a) did not ask whether `Q.below`
  can be generated when the port held a `Q.below` from text; behind a refused `structure
  Q.below` the inductive predicate `Q` makes Lean generate it, with constructors below
  (`pl_gen_belowbase`: `Q.below.zero` 'has already been declared'). Only a toolchain constant
  leaves its level out now. The landed step S4t has the route where the constructor's name is
  uppercase (it shows no other name below a constant of the file free; real Lean:
  `handover/w11-s4v-work/i17/probes/pl_gen_belowupper`). Planted
  `FrontendFault::DoubtfulLevelSkipped`;
- *one name in two modules read from text*: Lean refused one of the declarations and the port
  took the kind and the record of the wrong one (`pl_gen_sumtwice`, `src/PlGenC.lean`,
  `src/PlGenD.lean`: `XC.functor_unfold` of a coinductive predicate). The header now drops both,
  and the closed list of a structure needs a known kind. Planted
  `FrontendFault::ContestedNamesKept`.
The message of a gap below a structure without a record now says why there is none (the parent,
and the other constant Lean may take for it), for a structure of the file being read; one of an
imported module gets no reason.

(8) The eighth run answers the check of the seventh (`handover/w11-s4v7-check/`): three routes to
a wrong known state inside files Lean accepts, and seven more of the same three shapes found by
hunting with real Lean. **The rule of the step now**: a conclusion the step introduced holds for
every subset of the doubtful constants, AND is drawn in the context Lean has at that place, AND
reads no derived state of a name whose meaning may have changed; where the code cannot show all
three, the wide rule (section 4 of the module documentation of `env::generated`, whose table has
rows for the context since this run). Conclusions about a later part of one command do
not meet the second condition ((11) below; by reading): the already-declared check of a parser
definition reads the constants from before the whole command (R3b-F3), and after a later `open`
that took the wrong namespace every conclusion that reads the open declarations, the touched set
and the parent test among them, reads some that are not Lean's, and no gap is named (R3A-3).
Step S4w, part B, has since closed both.
- *Shape 1, the context of a resolution is not Lean's.* The elements of a `mutual` block were
  elaborated in the namespaces of their own names; Lean opens the longest common prefix of ALL
  elements around the block, or nothing (`expandMutualNamespace`, `expandMutualElement`,
  `expandMutualPreamble`, `Lean/Elab/Declaration.lean:215-277`; ported in `env::context`'s module
  `mutual`, mode N only). A parent (`pl_gen_mutns`, `pl_gen_mutcommon`; controls
  `pl_gen_mutwhole`, `pl_gen_mutinner`; a block or an element made by a macro `pl_gen_mutmacro`,
  `pl_gen_mutelem2`; `pl_gen_mutelem` ends in the gap `MacroScopeUnknown` at the block and shows
  nothing after it), an instance name (`pl_gen_mutderiv`) and the body of a parser definition
  (`pl_gen_mutpdef`) were read in the wrong namespace. A block Lean refuses runs nothing (since
  (9) below). Planted `FrontendFault::MutualElementsNamespaced`.
- *Shape 2, Lean resolves the name to a local declaration.* `structure P extends P` skips its
  parent (`pl_gen_selfparent`; a `protected` one is named `M.P` there and does not,
  `pl_gen_selfprot`); `extends h.Foo` with a binder, a section variable or a field `h` is a field
  of `h`'s type (`pl_gen_parentbinder`, `pl_gen_parentvar`, `pl_gen_parentfield`): the first is
  ported (`resolveLocalName`, `Lean/ResolveName.lean:477-636`), the others give no record.
  Planted `FrontendFault::ParentLocalsIgnored`. The body of a parser definition or of a macro
  function that names the definition itself or another element of its block
  (`pl_gen_selfpdef`, `pl_gen_mutpsib`, `pl_gen_selfmacro`) was evaluated with the global
  constant of the name; it is not evaluated now (since step S4w, part B, a parser definition whose
  body names a longer constant, as `f.alts` in the body of `f`, is evaluated, if that is exactly
  one constant and Lean can have generated none that is nearer: `p11_longer_body`; in a definition
  that a macro's template writes, the gap stays).
  Planted `FrontendFault::PdefLocalsIgnored`.
- *Shape 3, derived state outlives the meaning of its name.* A refused `structure T.c` and then
  the constructor `T.c`: the kind and the record of the first stayed (`pl_gen_memberlate`, across
  an import `pl_gen_memberlateimp`, a field `pl_gen_memberfield`). Every constant of the file now
  enters at one place (`ContextTracker::enter_const`), which forgets them (`SUMMARY_FORMAT` 22).
  Planted `FrontendFault::DerivedStateKept`.
- *The rules compose*: a reserved shape below a name Lean may have generated
  (`pl_gen_reservedbelow`: `foo_ext_iff.congr_simp`) or realized (`pl_gen_reservedreal`: there
  Lean's answer depends on `Elab.async`; the command line registers the name, `Elab.async false`
  refuses it, the port names the gap in both cases) is in doubt; the twin where no proof realized the prefix (`pl_gen_reservedtwice`) registers in Lean
  and is a gap here. Planted `FrontendFault::ReservedBelowGeneratedFree`.
- *"Certain" means shipped data*: a summary layered for one of the 37 toolchain modules the crate
  has no data of was read as the toolchain's own (`ModuleSource::is_toolchain_module`; six places
  asked the import graph). Planted `FrontendFault::GraphModulesCertain`.

(9) The first check of the eighth run (`handover/w11-s4v8-check/r1/`) found a FOURTH SHAPE of the
same class, **the text of a declaration is not what Lean elaborates**: Lean expands the macros in
force in every term, and the conclusions of the step read the text as written. Every route was
shown first by a run of the port on the tree before the repair.
- *The parent of a structure* (finding A-M1). A rule `macro_rules | `(Foo $_a) => `(Bar)` makes
  `structure S extends Foo Nat` extend `Bar`; the port recorded `Foo`. The file itself was
  guarded at a later `syntax` (gap `ForeignRule`), but not at a later declaration
  (`pl_gen_rwdecl`), not where the same command adds the rule (`pl_gen_rwsame`), and not in an
  importer that cannot see the rule: a `local` one (`pl_gen_rwparent`, `pl_gen_rwproj`,
  `src/PlGenH.lean`) or one of a module it does not load (`pl_gen_rwpriv`, `src/PlGenR.lean`,
  `src/PlGenS.lean`). A structure with parents has no record while such a rule may be in force.
- *The `let rec` of a macro* (finding A-M2). `def f : Nat := recm! go` with a term macro that
  writes `let rec $x …` declares `f.go`. (The tactic an `autoParam` stores is text of
  another declaration: point (10).) A definition whose text holds a use of a macro or
  elaborator from outside the toolchain, or that stands where a rule from outside the toolchain
  may be in force, is recorded as rewritten, and EVERY component below it is in doubt, lowercase
  and uppercase, also for importers (summary field `rewritten`, `SUMMARY_FORMAT` 23):
  `pl_gen_rwletrec`, `pl_gen_rwletrecup`, `pl_gen_rwwhere` (below a `where` function; a gap before too),
  `pl_gen_rwns` (its namespace), `pl_gen_rwtactic` (a tactic macro), `pl_gen_rwletrecimp`,
  `pl_gen_rwbodyimp` (`src/PlGenI.lean`: a local rule rewrote the body). Nothing below a structure
  or an inductive type comes from a `let rec`: only `Lean/Elab/MutualDef.lean` lifts them.
  Planted for both: `FrontendFault::RewrittenTextRead`. A term ELABORATOR of user code, which could
  add a constant of any name, is user code in force from its definition on (`pl_gen_rwelab`, no
  change). Cost on 653 modules (23,146 commands, opt-in): no row moves.
- *The `let rec` of a `variable` command* (found while repairing; the landed step S4t has the
  route too): `variable (h : Fin (let rec goX … ; goX 1))` and then any definition declare the ROOT
  constant `goX`, whatever the namespace (`pl_gen_varletrec`; summary field `variable_let_recs`).
  A macro can make it as well, and then the name can lie below a structure of the file (`S.go`),
  which made it a route this step opened (found by the third fix round, shown by a run on the
  tree before the repair). Every `let rec` node a macro gives comes from a text or from code, and
  code is user code in force; so every quotation is read. A name it writes is recorded (a template
  under `set_option hygiene false`: `pl_gen_varhyg`, in an import `pl_gen_varhygimp`,
  `src/PlGenN.lean`). A name it takes from an antiquotation sets a mark, and while the mark holds,
  in the file or in an import, every command below a `variable` command whose binders a macro can
  rewrite puts EVERY name in doubt: a definition elaborates the binders again, so a rule added
  after the `variable` counts (`pl_gen_varlate`, `pl_gen_varlateimp`, `src/PlGenU.lean`)
  (`pl_gen_varcode`: `$(Lean.mkIdent `S.go)`; `pl_gen_varhyg2`; in an import `pl_gen_varrecimp`,
  `src/PlGenV.lean`, `src/PlGenO.lean`): `SUMMARY_FORMAT` 25. Mathlib and its packages have one such
  quotation (`Plausible/DeriveArbitrary.lean:253`), in a function that is code and sets no mark.
  Planted `FrontendFault::VariableLetRecsDropped`.
- *A local a macro makes up* (third fix round, opened by this step). A macro in a binder can make
  the auto-bound `h` that `structure R (x : mkv!) extends h.Foo` reads before the constant `h.Foo`:
  no record for a structure with parents whose header or `extends` clause holds a use of a macro
  from outside the toolchain (`pl_gen_parentauto`; caught by `RewrittenTextRead`; a macro in a field
  changes no parent, `pl_gen_fieldmac`), or that stands below a `variable`
  command a macro can rewrite (`pl_gen_parentautovar`; caught by `VariableLetRecsDropped`).
- *The declaration name a term sets* (found while reading this repair again; the landed step has
  the route too where the name is no constant of the file). `with_decl_name% N e`
  (`elabWithDeclName`, `Lean/Elab/BuiltinTerm.lean:269-273`) elaborates `e` below the declaration
  name `N`: `def f : Nat := with_decl_name% Zed (let rec go … ; go 1)` declares `Zed.go`, though
  `Zed` is no constant and `f` no part of the name (`pl_gen_declname`); with `?N` the name lies in
  the current namespace, which a namespaced declaration opens (`pl_gen_declnamens`, whose
  namespace `A.B.Yed` a later `open Yed N` opens); an importer sees it too (`pl_gen_declnameimp`,
  `src/PlGenJ.lean`). Every name below `N` is in doubt from that command on (the same set
  `rewritten`, which so holds names that are no constants: `SUMMARY_FORMAT` 24). In a macro's
  template the use gives the name (`pl_gen_declnamemac`, `pl_gen_declnamenot`), so
  after such a template EVERY name of the file and of its importers is in doubt, also of those
  that do not load the template's module (`pl_gen_declnamepriv`, `src/PlGenK.lean`,
  `src/PlGenL.lean`: the summary passes the mark on). Planted
  `FrontendFault::DeclNameTermIgnored`. A macro whose code builds the node without writing the term
  (`mkNode`) is user code in force from its definition on (`pl_gen_codenode`, a control). The corpus writes the term five times, all in
  `MathlibTest/Perm.lean`.
- *`mutual`, two faults of the landed state*. A block Lean refuses ("invalid mutual block": an
  element that is no declaration, elements of two sorts, preamble commands alone) elaborates
  nothing; the port ran its `open` and `syntax` elements (finding R1b-F2: `pl_gen_mutrefused`,
  `pl_gen_mutpreonly`; planted `FrontendFault::RefusedBlockRuns`). An element `def Foo._bar`
  registers no namespace `Foo` (`registerNamePrefixes`, `Lean/AddDecl.lean:59-72`; finding
  R1b-F1: `pl_gen_mutunder`, planted `FrontendFault::BlockElementNamespaces`); the state after that
  input was a named gap already (rule (c)), the trees were wrong.
Which fixture of the eighth run pins what: `pl_gen_mutelem2` pins the expansion of an element
(planted `MutualElementsNamespaced`); `pl_gen_mutcommon` and `pl_gen_guardprot` are answers of real
Lean the port agrees with, and no planted fault changes them. `tests/frontend_rewritten_names_lean.rs`
holds the inputs of this point.

(10) The second check of the eighth run (`handover/w11-s4v8-check/r2/`) found that point (9) read
too little: **a declaration elaborates text that stands in another one**. The findings' inputs were run
first on the tree before the repair (`handover/w11-s4v-work/i23/red-run.txt`, `red-run2.txt`);
`pl_gen_gencat`, `pl_gen_rootboth`, `pl_gen_varletrecns`, `pl_gen_varmatch` and the present form of
`pl_gen_autodecl` were written during the repair, so only a planted fault shows them wrong, and the
tree test of `pl_gen_syntaxunder` was never run without the repair.
- *Stored tactics* (findings R2A-2, R2A-3). The tactic of `(h : T := by tac)`, or of a structure's
  field, is kept as syntax and elaborated in the declaration that USES the parameter
  (`Lean/Elab/App.lean:827-854`, `Lean/Elab/StructInst.lean:1137`): after
  `def foo (h : Nat := by exact recm! go) : Nat := h`, `def f : Nat := foo` declares `f.go`, though
  no macro stands in its text (`pl_gen_autopar`, `pl_gen_autoparup`, in an importer
  `pl_gen_autoparimp`, a field `pl_gen_autofield`, in a `variable` binder the root constant `S.go`
  `pl_gen_autovar`; without any macro `pl_gen_autorec`). The port does not look for the uses. Once a
  tactic is stored, in the file or an import (summary field `stored_tactics`, `SUMMARY_FORMAT` 26),
  each recorded `let rec` name is in doubt below every name, and every name is while a macro can
  name a `let rec` as it likes. `with_decl_name% ?N` in a stored tactic: every name
  (`pl_gen_autodecl`). A template that stores a tactic can take its text from the use
  (`pl_gen_autotempl`). Planted `FrontendFault::StoredTacticsIgnored`.
- *`x_iff` of a `where` or `let rec` theorem* (finding R2A-1): `@[ext]` on it declares `d.go_iff`
  (`Lean/Elab/Tactic/Ext.lean`), which rule (d) asked only of declared constants. The name is
  recorded with the written ones, for any attribute (`pl_gen_letrecext`, `pl_gen_letrecextup`,
  `pl_gen_letrecextvar`, `pl_gen_letrecextimp`). Planted `FrontendFault::LetRecIffFree`.
- *Constants a syntax command names itself* (findings R2b-F1, F3, F4; the landed step has the
  routes). `declare_syntax_cat foocat` declares `foocat.quot` and so the namespace `foocat`;
  `syntax "foo" : term` declares `termFoo`. The tracker, which reads the text, saw neither: it
  dropped `open foocat Foo` and `open N hiding termFoo`, and called `termFoo.eq_1` free. The driver
  now hands it what the handlers declared (`ContextTracker::enter_handler_constants`; mode N only):
  `pl_gen_catns`, `pl_gen_catnsimp`, `pl_gen_genconst`, `pl_gen_genreserved`. Since step S4w,
  part B, the parts of ONE command (a macro that gives two) are elaborated in Lean's order, so a
  later part reads what an earlier one declared: `pl_gen_gencat` is known with Lean's trees, and
  `pl_gen_gensame` and `pl_gen_macdefs` stay named gaps (the doubt about a generated name). The
  two routes that step S4v left here, a parser definition as a later part (R3b-F3) and a later
  `open` that took the wrong namespace (R3A-3), are closed by that step too.
  Planted `FrontendFault::HandlerConstantsHidden`.
- *`_root_` in the name of a `syntax` command* (finding R2b-F2, landed too): `syntax (name :=
  _root_.X.y)` and `syntax _root_.X.y := …` in a namespace declare `X.y` (`pl_gen_rootname`,
  `pl_gen_rootabbr`, `pl_gen_rootboth`; planted `FrontendFault::SyntaxRootKept`, which since step
  S4w, part B, is caught by `pl_gen_rootopen`); and `syntax (name
  := Bar._b)` opens the namespace `Bar` (finding R2b-F6, `pl_gen_syntaxunder`; the state after it was
  a gap already, only the trees were wrong).
- Found while repairing, both in the landed step too: a `let rec Nq.go` of a `variable` binder
  registers the namespace `Nq` (`pl_gen_varletrecns`), and the matcher of a `match` there is a
  private root constant `match_<n>`, so `syntax (name := match_1)` is refused (`pl_gen_varmatch`).
  The repair of that step covered this one case: `match_` and digits, after a `variable` command of the file.
  A `variable` binder is not the only place that makes a root matcher (`#guard_expr` does,
  R3A-1), and the matcher is not the only root constant a binder makes (`unsafe` makes
  `unsafe_<n>` and `unsafe_impl_<n>`, R3A-2): both were routes to a wrong known state, point (11),
  closed by step S4w, part B.
- Cost on the 653 modules of the small slice (23,146 commands, opt-in): no row moves.

(10a) The ninth run changes the cost of these rules and no outcome. A name at or below a rewritten
definition is always in doubt, so the list of the open declarations Lean may hold doubled with
every identifier opened after one entry lay there; `Constructions.Cofix` and `Dual.Lemmas` of
Mathlib never ended. The entries at or below such a name are now kept as roots and steps
(`env::context`, module `possible`; `env::generated`, module `absorbed`), in the same order and with
the same first hit, and the names an attribute touches through them as patterns. For the written
identifier `id` a pattern holds `S ++ id` for every such entry `S` that does not hide it, its private
forms, the user name of `S ++ id` where `S` is private itself, and for every `S` the name with
`_root_` removed from `id`. Touched by name beside it, in the file and in its summary: the targets
of aliases, and the user name of a private name that `id` itself completes (`_private.M` and `0.x`:
`TouchedPattern::completed_private_user`). No text gives an identifier with a number, but the
description answers as the list for those too; for the same reason an entry that ends inside a
private prefix (`_private.M`) counts as lying below a rewritten definition only when the anonymous
name is one (`a_rewritten_name_inside_the_private_prefix`). The list algorithm stays as a test-only
reference (`env::context::open_reference`), and `every_reader_answers_as_the_list_did` (and
`…_with_numbers`, whose names have numbers at every place) compares every reader's answers with it
on generated command sequences. `SUMMARY_FORMAT` 27: a pattern that stands for at most 4,096 names
is written as names into `touched`, any other as itself (`touched_patterns`); a summary of format 26
is refused and rebuilt. **What still costs as the list did**, each counted for every file by
`ContextTracker::possible_opens_report` and printed by the corpus run on the file's `DONE` line and,
at the end, as sum and largest value (the counts are those of files that ENDED: a file that stalls
shows its `START` line alone):
- *entries that are in doubt with everything below them where that is not shown to last*
  (`unsettled`): since step S4w the names below a generator's component (rule (a)), an `inst…`
  component (rule (b)), a component that starts with `_` (rule (c)) and a recorded `let rec` of a
  `variable` command are roots and steps too (`env::generated`, module `cones`, with the lemma of
  each): 30 opened namespaces take under 2 s, where 17 took about 10 s. One pair is left out,
  because its doubt can END: `ext` or `ext_iff` below an imported structure of which it is not known
  whether it has parents, until the file notes a structure of that user name. Its entries double
  with each identifier opened later, as the list did (`an_unsettled_cone_still_doubles_and_is_counted`);
  the corpus prints them as `unsettled entries`. An entry inside a private prefix (`open _private`)
  is described until an identifier with a number is opened, which no text gives
  (`largest_numbered`; `inside_a_private_prefix_until_a_number`).
- *a set of targets that follows names one by one.* `export N (x)` and the reader of the `x` of an
  earlier `open N (x)` or `open N renaming y → x` (an attribute or a structure parent named `x`)
  compared every namespace `N` can be with every entry: 9 opened namespaces took over a minute, 10
  passed 2.5 GB. Since step S4w an identifier with many possible targets keeps them as a set once the
  list has passed the lengths of `Tables::targets` (below) and the set follows few enough names one by
  one; below those lengths the list is kept, also where a set would be the cheaper form (see *What the
  rules of lengths cost*) (an automaton: `env::context`, modules `targets` and `deferred`; in a summary `possible_export_sets` and the
  `targets` of a touched pattern, `SUMMARY_FORMAT` 28; 29 since the third fix of part A, which writes the
  same fields: see below), and either takes about 2 s after 30 opened
  namespaces. The set still follows names one by one, and can double, while a constant, a touched
  name or a name some rule reads begins with them, while they are in doubt themselves though what
  is below them need not be (`P.foo_iff`, `x.eq_1`), below an `unsettled` name, and inside a private prefix when
  an identifier has a number (`largest_followed`, printed as `entries followed one by one for a
  set`; `largest_set` is the number of states). **The case that doubles from plain text**: a module
  outside the toolchain touches `x` below a rewritten definition and after `k` opened namespaces, and
  its importer opens the same `k` identifiers and exports a namespace. Every name that begins what
  the import's pattern stands for is followed, one for each choice of the shared steps: at 8 of them
  the list is kept (it stays below the 49,152 targets of the first attempt) and no set is made, at 12
  4,152 names are followed, at 14 16,448
  (about 2, 2 and 4 s of user CPU on a loaded machine, 28 to 29, 29 and 57 to 59 billion instructions;
  the list of step S4v
  took 4.2 s at 8 and passed 2,500 MB at 12). `shared_steps_are_followed_one_by_one_and_counted` holds the
  growth at 2, 4 and 6; no file of the corpus makes such a set.
- *which of the two it is* no answer depends on (`Tables::targets`). The first set of a file is tried once
  49,152 different targets are listed (it costs some 6 MB besides, more where it is given up; after seven opened namespaces, with 33,025
  targets, a set took more instructions than this code's list on the input measured; not every list below 49,152
  is the cheaper form, see *What the rules of lengths cost*), a later one once
  16,384 are (4,096 where a set took the place of the list the last time). It is given up when it follows
  too many names one by one for a list of that length (`PossibleOpens::may_follow`: a quarter as many below 65,536 names, twice as
  many there and more with the square); then the same list goes on, and the next attempt comes at twice its length (four times below 32,768).
  A set that is given up reads nothing more and is not finished
  (`a_set_that_is_given_up_reads_nothing_more`, a count of work; planted `TrackerFault::GivenUpSetReadOn`).
  **What the rules of lengths cost**: a file whose first set is the cheaper form from the start
  still lists 49,152 targets before it. With the 14 shared steps of the case above that is 57 to 59 billion
  instructions and 338 to 356 MB, where an attempt behind 4,096 targets (the first fix of part A) took 44
  to 45 billion and 301 to 304 MB (the late first attempt is only a part of that difference: with the first
  set of a file tried as early as a later one, once 16,384 targets are listed, 49 billion and 317 to 319
  MB). The rules of lengths as a whole have a price on other inputs too, measured against the same code
  where a set is tried once 4,096 targets are listed and is never given up. After 8 opened namespaces, on
  five inputs for which this code makes a set (one run each), it takes 25 to 34 billion instructions and
  341 to 355 MB instead of 22 to 26 billion and 312 to 323 MB (step S4v ends on three of the five, with
  116 to 148 billion and 420 to 779 MB); the case above at 8 shared steps takes 29 billion instead of 24
  and 304 MB instead of 302. After 30 opened
  namespaces, on three inputs with many `open N (x)` or mixed commands, it takes up to 6 % more
  instructions and 20 to 30 MB more (against the first fix itself: up to 4 % and 16 MB). A file that
  sets a name `Q` by `with_decl_name%`, declares `Q.Ni.v` and structures `Q.Ni.Nj.S` (`i < j`) for five
  namespaces `N1` to `N5`, opens `Q` and the five, and repeats in turn exports, renamings, hidings and opens
  of their names, the last three each followed by an attribute on a name they open, makes no set: with 24,
  30 and 36 of them it takes 83, 144 and 222 billion instructions and
  779, 1,095 and 1,700 MB (step S4v: 218, 503 and 953 billion and 848, 1,317 and 1,863 MB; the first
  fix of part A, with sets: 57, 70 and 86 billion and 374, 392 and 409 MB; one run each), and at 48
  of them this code passes 2,500 MB, where the first fix ends with 431 MB (step S4v had not ended
  after 120 s of user CPU). The rules are kept; whether they stay at this price is open.
  Behind 4,096 to 32,768 targets the first set of a file put the peak after six and
  seven opened namespaces 5 to 40 MB above the list of step S4v (measured in the second fix), which this
  part may not do. It was measured again after the third fix, four rounds in turn: on the input after
  seven opened namespaces where the attempt is given up, a first attempt as early as a later one (once
  16,384 targets are listed) is above the list of step S4v in every round, by 4 to 13 MB over the largest of
  that list's four rounds; with the rules of lengths taken back together, two of the four rounds there are
  6 to 9 MB above it and two are not. On the two inputs after six opened namespaces the peak stays at that
  list's when the rules are taken back together (with the early first attempt alone, the largest round is 5
  to 6 MB over that list's largest; one round on each input is below it).
  So a file whose names below the opened ones are declared one by one is
  read with the list, as before the step, and an equal set of one alias is kept once
  (`an_equal_set_of_an_alias_is_kept_once`). **A target the alias lists already does not count** against
  these lengths (the third fix of part A): the list of an alias does not grow by it, so an `export` whose
  targets its alias has one by one already leaves the list as it is and makes no set, as the list of
  step S4v did (`a_list_that_does_not_grow_is_not_left_for_a_set`; planted
  `TrackerFault::ListedTargetsCounted`). **The automaton of a set is written in its smallest form**
  (`TargetBuilder::finish`, module `targets` of `env::generated`: for an automaton without a cycle, states
  from which the same is read are one state, a state with free edges only is passed through, the
  numbering reads nothing but the components and that structure). A set made of the same parts as an
  earlier one of the alias is then equal to it and is kept once, and the set a summary writes for an
  alias is as large as what its sets read (`a_copy_shares_the_states_of_the_original`,
  `a_set_among_its_own_targets_does_not_double`; planted `TrackerFault::TargetsCopiesKept`).
  A summary with a set so has other bytes than the second fix wrote for the same names (the smallest
  automaton; the list where it does not grow), with the same fields and the same meaning:
  **`SUMMARY_FORMAT` became 29** (32 since part B), and a summary of format 28 is refused and rebuilt. Where no set is
  written, a summary is the one of step S4v but for the format number.
  **What these two repair**, the input: constants `x` below one, two or three of the opened names under
  `W`, `open W`, six opened namespaces, then `n` times `namespace N1; export Nj (x); end N1` (an alias
  among its own targets: every sixth `export` asks its own alias, and its targets are all the alias has).
  Before the third fix that `export` left a list of 49,926 targets, all listed by the alias, for a set,
  and every later one of them copied all sets of the alias into a new one: 8,746, 61,219 and 550,967
  states in the summary at `n` = 10, 20 and 40 for the same 49,926 names, and a peak of 368, 388 and
  519 MB against 351, 356 and 365 MB of step S4v's list. Now no set is made there: the summary is the
  one of step S4v but for the format number (3,593,715 bytes at every `n`), the peak is 347 to 352 MB
  at every `n` (depth 2: 345 to 349 MB; three or four rounds each before the last change of the third
  fix, which counts work for a test and plants a fault, and one round of the final binary) against
  351 to 365 MB of S4v's list in the same hour, and the run retires 26 to 27, 30 to 31 and 38 to 40
  billion instructions against 81 to 82, 182 to 183 and 344 to 346 billion. After seven opened
  namespaces and `n` = 20 the same input takes 58 to 60 billion instructions and 520 to 525 MB (84
  billion and 551 MB before the third fix); S4v's list does not end there within 400 s of user CPU
  (494 MB by then), so the peaks at seven are not compared.
- *a set that rests on what can end.* Below a structure with parents every name is in doubt (an
  inherited field) until the file declares it. A set keeps the names it was asked for because of
  that, and a later `open` or `export` that reads it asks them again
  (`what_ends_the_doubt_below_a_structure_with_parents_is_seen_behind_a_set`, planted
  `TrackerFault::TargetsRestNotAsked`). Where one of them is held by then, the names of the earlier set are
  followed one by one, and double: 79, 122, 197 and 603 of them after 2, 3, 4 and 6 later identifiers, 30 to 46
  behind any other declaration (`largest_followed`;
  `a_set_that_rests_on_what_ended_is_followed_one_by_one_and_counted`; no file of the corpus makes such a set).
- *a set without its cause.* An importer that has no name in doubt with everything below it reads the
  whole set another module wrote, name by name (`largest_walked`, printed as `names read out of an
  imported set`): 8,320 names after 6 opened namespaces (2 s), 131,584 after 8 (5 s), about four times
  as many with each one more (9: 17 s; 30 do not end). With a name in doubt of its own the
  importer reads the set as a set. `an_imported_set_without_its_cause_is_read_whole_and_counted`.
- *many sets, deep constants.* After 30 opened namespaces each further `export N (x)` with another `x`
  costs about 0.1 s (100: 10 s, 400: 35 to 38 s and 350 MB (492 billion instructions)), and so does each `open N (x)` with
  an attribute on `x` (40 pairs 6 s, 100 pairs 15 s; 400 with one attribute 36 s). Constants
  that begin like many of the names a set stands for cost more: with every constant
  `W.Ni.Nj.x` for `j - i` up to 4, one export takes 14 s and 1,350 to 1,450 MB after 30
  (96,600 names followed, 184 billion instructions; 37 s, 1,650 MB and 415 billion before the third
  fix of part A, when a name read into a state was compared with the component of every edge of that
  state and a set that was given up was still read to its end; 17 s after 24 namespaces then, not
  measured again); one constant 30 components deep 7 s, two such readers and
  an export 25 s. With step S4v's list one such `export` or attribute took over a minute after 9
  or 10 opened namespaces, or passed 2.5 GB.
- *an `open N (x)` that no reader asks for* makes no product
  (`an_explicit_open_over_plain_entries_is_deferred`). With no simple entry at all it is computed at
  once (`largest_explicit`), unless a target list is kept as a set; then it is kept like the
  others.
- *the snapshot of an `open N (x)`*: it keeps the file's tables of its moment. Since step S4w the
  copies of a table share their nodes (`env::shared`; `kept_copies_share_their_nodes`), so a kept
  moment costs the nodes that change until the next one, `log n` per declaration, where the next
  declaration copied whole tables before: 1,600 such commands with two theorems each take 530 MB
  (1.4 GB before), as much as the same theorems without them, for the driver keeps the state after
  every command too. What stays is a copy of the steps and roots of the simple `open`s for each
  snapshot between two of them (40 bytes each). Counted as `deferred opens`.
- *a structure parent whose first hits are the structure itself or settled*: the entries hidden by
  their `hiding` list, or that no name with macro scopes can come from, are no longer made (step S4w:
  module `possible::narrowed`; `hiding` on every one of 30 `open`s takes under 2 s where 23 took
  2.6 GB; `walks behind the first entries` counts the readers that needed it, `largest_parent`
  the entries made).

**What the descriptions cost an ordinary file** (step S4w, part A; instructions retired, summed over ten
modules, each read alone with one thread and its imports' summaries on disk; eight of the ten have
the most plain entries of the corpus run of step S4v; the smaller of two rounds): step S4t 291 billion, step
S4v 318 billion (+9.6 %), this part 313 billion (1.7 % below S4v, 7.7 % above S4t). About 20 billion
of each run are the start of the program, so the shares of the reading itself are larger. Two rounds
of ONE binary differ by up to 6.9 % on a module, so the differences of single modules (5.9 % below to
0.3 % above S4v) say nothing by themselves. Most of what S4v added is still there: these figures do not
say which rule it belongs to. The run over all 9,332 modules retires as many instructions as with
S4v (26.1 and 26.0 trillion); no file of it makes a set of targets, so its equality says nothing about
the sets, for which the unit and differential tests speak.

(11) The third check of the eighth run (`handover/w11-s4v8-check/r3/`, reviewers A and B) found
FOUR ROUTES TO A WRONG KNOWN STATE. (All four are closed since step S4w, part B, told below; the
text of this point is that of step S4v, and so is what it lists as not settled: the root constants
of `simproc_pattern%`, `omit` and `grind` are settled since, and `#discr_tree_key` does add one.)
**This step does not repair them**: each exists in the
landed step S4t (commit 7c0553b1) too, none was opened by this step, and they are the first
entries of the next one. Lean's side of each is settled by a real Lean probe with a control
(paths below that directory); the port's side is BY READING, the port was not run on these
inputs and no fixture holds them. They are the opposite of the presence class below: here Lean holds a constant or a
namespace, and the port concludes without it. The first, second and fourth show at a command
Lean refuses inside `#guard_msgs (drop error) in` (the exit code is 0); the third needs no
refused command.
- *R3A-1 = R3b-F1, a `match` in `#guard_expr`.*
  ```text
  #guard_expr (match (3 : Nat) with | 0 => 1 | _ => 2) =~ 2
  #guard_msgs (drop error) in
  syntax (name := match_1) "zz1" : term
  example (zz1 : Nat) : Nat := zz1
  ```
  Lean: `evalGuardExprCmd` (`Lean/Elab/Tactic/Guard.lean:147-153`) elaborates the terms with
  `runTermElabM`, below no declaration and without `withoutModifyingEnv`, so the matcher
  (`Lean/Elab/Match.lean:1159`) stays as the private root constant `match_1`; the `syntax` is
  refused and `zz1` stays an identifier. The control `match_x` registers
  (`b/probes/RootGuard.lean`, `a/probes/RootMatch.lean`, exit code 0). The index depends on the
  commands before (`a/probes/RootMatchDiag.out`: `match_7`). The port: `frontend::decisions`
  gives `guardExprCmd` `NoEffect`, and the rule for root matchers
  (`GeneratedDoubt::below_variable_let_rec`, `src/env/generated.rs`) asks only while the file has
  a `variable` command (`note_variable_let_recs`, `src/env/context/record.rs`). So `match_1` is
  called free, `zz1` becomes a token, and the `example` has another tree in a known state. S4t has the same
  `NoEffect` and no rule for a root name of this shape.
- *R3A-2 = R3b-F2, `unsafe` in a `variable` binder.*
  ```text
  variable (x : Fin (unsafe (3 : Nat)))
  #guard_msgs (drop error) in
  syntax (name := unsafe_1) "zz1" : term
  example (zz1 : Nat) : Nat := zz1
  ```
  Lean: `elabUnsafe` (`Lean/Elab/BuiltinNotation.lean:562,565`) declares `unsafe_<n>` and
  `unsafe_impl_<n>`, private root constants here; the `syntax` is refused and `zz1` stays an
  identifier. The control `unsafe_x` registers (`b/probes/RootUnsafe2.lean`,
  `a/probes/VarUnsafeOk.lean`, exit code 0). The index depends on the place in the file: after
  one such binder `a/probes/VarUnsafe2.out` shows `unsafe_1`, `unsafe_impl_2`, `unsafe_5` and
  `unsafe_impl_6` refused and the other indices up to 6 free. The port: the `variable` command sets the mark, but
  `is_matcher` in `below_variable_let_rec` accepts `match_` and digits only, so `unsafe_1` is
  called free and `zz1` becomes a token in a known state. S4t has no rule for a root name of this shape.
- *R3A-3, two parts of one command: an `open` that succeeds with the wrong namespace.*
  ```text
  namespace Foo
  scoped syntax "zzq" : term
  end Foo
  namespace A
  macro "gocat " x:ident : command => `(declare_syntax_cat $x  open $x:ident)
  gocat Foo
  example (zzq : Nat) : Nat := zzq
  end A
  ```
  Lean elaborates each part in the environment the one before left: `declare_syntax_cat Foo`
  declares `A.Foo.quot`, so `open Foo` opens `A.Foo` and not the root `Foo` (Lean's own warning
  says so), and `zzq` stays an identifier. **Lean refuses nothing in this file**
  (`a/probes/TwoPart.lean`, `TwoPart.out`, exit code 0; the control is a separate file,
  `a/probes/TwoPartCtl.lean`: with the category named `Other` the same macro opens the root `Foo`
  and `zzq` is a token). The port: the driver (`src/frontend/driver/mod.rs`) runs
  `elaborate_expanding` over all parts and hands `A.Foo.quot` to the tracker afterwards, so the
  `open` resolves to the root `Foo` and activates `zzq`. The miss of `A.Foo` is asked
  (`src/env/context/open.rs`), but no rule of `namespace_possibly_generated_rule` holds for it;
  the gap for the parts of one command needs an issue of the tracker, and an `open` that succeeds
  raises none. S4t runs the parts the same way and never hands the constants over.
- *R3b-F3, two parts of one command: a parser definition as the later part.*
  ```text
  import Lean
  macro "both! " a:command b:command : command => `($a:command $b:command)
  #guard_msgs (drop error) in
  both! syntax "foo" : term @[term_parser] def termFoo.eq_1 : Lean.Parser.Parser := leading_parser "zz2"
  example (zz2 : Nat) : Nat := zz2
  ```
  Lean: `termFoo.eq_1` "is a reserved name" once the first part has declared `termFoo`; the
  definition is refused and `zz2` stays an identifier. The control `termGoo.free` of the same
  shape registers (`b/probes/PartPdef2.lean`, exit code 0; the messages in
  `b/probes/PartPdef3.out`). The same holds for `both! def ff … @[term_parser] def ff.match_1 …`
  ("has already been declared"). The port: `check_not_already_declared`
  (`src/command/pdef/decl.rs`) reads the constants from before the whole command, and the driver
  asks the names of later parts again except those of kind `declaration`
  (`src/frontend/driver/mod.rs`), which a parser definition is; the tracker does not ask the name
  of a declaration without members. No doubt is recorded, the parser registers and `zz2` is a
  token in a known state. S4t has no already-declared check for parser definitions at all.
- *One row of the inventory is untrue* (finding R3b-F4). The module documentation of
  `env::generated` (section 1, the row "`mkAuxDeclName` without a declaration") gives these names
  the shape "a component that starts with `_`". `match_<n>`, `unsafe_<n>` and `unsafe_impl_<n>`
  are made below no declaration too, and by the source `grind_<n>`
  (`Lean/Meta/Tactic/Grind/Main.lean:513`): rule (c) does not cover them. In section 4 at least
  these rows claim more than the code does (by reading): `below_variable_let_rec` (R3A-1, R3A-2);
  `check_not_already_declared` (R3b-F3); `enter_handler_constants` (R3A-3, R3b-F3);
  `record_absent`, which says that a name the port lacks and Lean holds was generated below a
  constant of the set, beside one or in a namespace (all four routes: a root constant
  `match_<n>` or `unsafe_<n>` is none of these, and a constant or namespace of an earlier part of
  the command need not be generated at all); `reserved_doubt`, where a prefix the port lacks can
  also be a constant of an earlier part (`termFoo`, R3b-F3); and `lean_opens`, `lean_namespaces`
  and `lean_open_decls`, whose entries are computed while the later `open` runs and lack `A.Foo`
  (R3A-3).
- *Not settled*: whether `simproc_pattern%` and `builtin_simproc_pattern%` leave a root constant
  (by the source they elaborate the pattern the way `#guard_expr` does; `NoEffect` in the port, no
  probe); `omit`; `grind_<n>` at the root (by the source only); the other two-part forms
  (`export`, `namespace`, `open … in`, `hiding`, `renaming`). `grind_pattern … where guard` with a
  `match` left `match_1` to `match_3` free (`b/probes/RootGrindPat.lean`; other indices were not
  asked), and `#discr_tree_key` adds no root constant (`a/probes/RootMatchDiag.out`).
- *Closed*: each reviewer followed the repairs of the second check's findings of the same side
  and found them right, by reading (R2A-1, R2A-2, R2A-3, R2b-F1 to F3, R2b-F5; R2b-F6 as far as it was asked;
  that the suites pass is the builder's log). R2b-F4 is closed for one
  command per constant; its variation with two parts of one command is R3b-F3.

FAULTS OF THE LANDED STATE repaired by this run, so the landed consumers answer differently from
commit 7c0553b1 there: the tracker's namespaces inside a `mutual` block and the elements of a
refused one (`ContextTracker`'s `elab_command`), the `let rec` of a `variable` command, the names
below the one `with_decl_name%` sets, the constants and namespaces of the syntax commands (point
(10): `syntax_declared_constant`, `syntax_declaration_prefixes`, and everything that reads the
tracker's constants after such a command; a later part of the SAME command still read them
without, point (11), until step S4w, part B), `command::pdef::decl` (`decl_names`, `classify_definition`,
`structure_declaration` for an identifier in the `declId` position), the macro functions of
`frontend`'s effects, and the test "is it a toolchain module" of the header, the command kinds,
the simprocs and the user-code facts.

**Step S4w, part B** closes the four routes of point (11) and further ones that real Lean showed
(`tests/frontend_rootaux_lean.rs`, `tests/frontend_parts_lean.rs`). A name whose first component
has the shape `match_<n>`, `unsafe_<n>`, `unsafe_impl_<n>` or `grind_<n>` is in doubt, whatever
command made it (a name that carries macro scopes is not asked by this rule: no such auxiliary
carries them).
The parts of one command (`A in B`, a macro's list) are elaborated in Lean's
order: each reads the tracker, the macro rules and the section variables of its moment, and what
the handlers of a part declared stands before the next part. In a `mutual` block the names of each
element are asked against the others; a block with a declared name that certainly stands, a block
of definitions whose headers do not agree by their text and `nonrec` in a block of two or more
definitions are named gaps.

On the pinned corpus the hidden code and the template types of step S4w, part B, move no row either:
four full runs (2026-12-30; 9,332 modules, 443,238 commands; with and without the measured
command-kind list, with and without the opt-in) give known 3,558 in all four and assumed 5,306 with
the list and 3,040 without it, none different, and every row and every outcome equals that of the
last full run of its kind before. The suites: default 103 test binaries, 824 passed, 0 failed, 95
ignored; with `instrument-faults` 111 binaries, 981 passed, 0 failed, 140 ignored, not counting
`frontend_rules_in_force_lean` (7 passed) and `native_verso_faults` (93 passed), which ran apart in
optimised builds. The observer path (G-OBS) equals the wrapper path on 2,933 of 2,933 census
commands.

On the pinned corpus the names a command writes and the declarations refused by their text (step
S4w, part B) move no row either: four full runs (2026-12-29; 9,332 modules, 443,238 commands; with
and without the measured command-kind list, with and without the opt-in) give known 3,558 in all
four and assumed 5,306 with the list and 3,040 without it, none different, and every row and every
outcome equals that of the last full run of its kind before. The suites: default 99 test binaries,
810 passed, 0 failed, 95 ignored; with `instrument-faults` 107 binaries, 965 passed, 0 failed, 140
ignored, not counting `frontend_rules_in_force_lean` (7 passed) and `native_verso_faults` (93
passed), which ran apart in optimised builds. The observer path (G-OBS) equals the wrapper path on
2,933 of 2,933 census commands.

On the pinned corpus the earlier state of step S4w, part B, moved no row: four full runs (2026-12-28; 9,332 modules,
443,238 commands; with and without the measured command-kind list, with and without the opt-in)
give known 3,558 in all four and assumed 5,306 with the list and 3,040 without it, none different,
and every row is that of the last full run of its kind before the part (step S4w, part A, for the
run with the list and without the opt-in; step S4v for the three others). The suites: default 97
test binaries, 789 passed, 0 failed, 94 ignored; with `instrument-faults` 105 binaries, 942
passed, 0 failed, 139 ignored, not counting `frontend_rules_in_force_lean`, which ran apart in an
optimised build (7 passed), and `native_verso_faults`, which was not run. The observer path
(G-OBS) equals the wrapper path on 2,933 of 2,933 census commands. The table of the three
figures below has the two rows of the runs with the opt-in.

Step S4w, part B, also keeps the file's macro and elaborator rules in force where Lean has them
(local rules behind `end_local_scope`, scoped rules by the activation of namespaces, the rules of
the moment at the steps of `… in`, a namespaced declaration and a `mutual` block), and names a
gap (`RulesScopeInDoubt`) where it cannot tell (`tests/frontend_rules_in_force_lean.rs`). No
macro written as Lean code outside the toolchain is followed any more, and a rule that makes an
attribute is judged where it stands, as is an attribute written outside an attribute list
(`tests/frontend_macro_code_lean.rs`,
`tests/frontend_rule_attributes_lean.rs`). A name with macro scopes is asked like a written
one, among what carries the same scopes, and a command that declares under a name joined from
two such names is a gap (`tests/frontend_scoped_generated_lean.rs`).

**What mode N can and cannot promise.** The aim: a known state is Lean's state for a file in which
Lean refuses no command, in it or in the modules it imports. Today this has known exceptions,
the list below (ROUTES TO A WRONG KNOWN STATE THAT EXIST TODAY). Some of them need no refused
command: A2 (the namespace of a private constant's auxiliaries), for example; R3A-3 (an `open` that
is a later part of one command) was another, closed by step S4w, part B. The list is not shown to be
complete: each check of this step found routes that were not on it. Of the second check's of the
eighth run (point (10), repaired) three were shown without a refused command (findings R2b-F1, F2
and F3); the others show at a name Lean refuses. Of the third check's four (point (11), closed
since by step S4w, part B) one was shown without a refused command (R3A-3); the other three show at a
name Lean refuses. "Lean accepts the file" is not enough:
`#guard_msgs (drop error) in` swallows a refusal inside the file itself and the exit code is 0
(real Lean, probe `handover/w11-s4v7-check/b/probes/P7.lean`: `#guard_msgs (drop error) in
protected def pfoo : Nat := 1`, then `syntax (name := pfoo) "ptokA" : term` registers, and the
port refused it as already declared; since step S4w, part B, the `protected` definition is a
named gap). For a file with a refused declaration a reader that executes
nothing cannot know every refusal: strict positivity, universe constraints, the kernel's checks are
shown by no text. The port then may hold a constant Lean does not hold, and the routes that
follow from that are the named class of the list below (ROUTES TO A WRONG KNOWN STATE THAT
EXIST TODAY), each with its smallest input. The conclusions step S4v added (the touched set,
the closed lists, the structure records, the refusal at a declaring site) are made so that
they hold whichever of the doubtful constants Lean holds; the landed consumers of a doubtful
constant (the parser-name site, the syntax-name site and the kind-name loop, the class tables)
are not, and they are the next step's. The rule costs rows: every constant of a
module outside the toolchain is doubtful, although nearly all were accepted. The way to win
them back is the narrower rule, that only a declaration under a carrier that swallows errors
(`#guard_msgs in` and its kin) is doubtful and the summary records the carrier. It would have
to show that the list of such carriers is complete for the toolchain and for user macros, and
that a declaration outside them that Lean refuses always makes the module fail to compile. It
could never cover the file being read itself, whose errors nobody has reported yet.

STILL OPEN in step S4v (the next step after the landing starts here; what the third run
learned about each):
- FIRST, the four routes to a wrong known state of the third check of the eighth run (point (11)): R3A-1 = R3b-F1 (`match_<n>` after `#guard_expr`), R3A-2 = R3b-F2
  (`unsafe_<n>`, `unsafe_impl_<n>` after a `variable` binder), R3A-3 (a later `open` of one command
  opens the wrong namespace), R3b-F3 (a parser definition as a later part of one command), all four
  closed since by step S4w, part B; with
  them the untrue rows of the inventory and of the table of reads (R3b-F4) and, of what point (11)
  lists as not settled, `builtin_simproc_pattern%` and the two-part form with `namespace`;
- the costs that stay (point (10a), "What still costs as the list did"; besides, an opened identifier with
  a number in it still lists every entry inside a private prefix, which no text can write);
- rule (e) exact for `congr_simp` and `hcongr_<n>`: Lean's predicate is
  `isCongrReservedNameSuffix s && env.contains p` (`Lean/Meta/CongrTheorems.lean:408-411`), so
  Lean's refusal can be ported where the prefix is in the set and the doubt kept only where the
  prefix itself may have been generated; real Lean's answers are in
  `handover/w11-s4v-work/i6/probe/congr.out` (`Nat.add.congr_simp` and `g.hcongr_1` reserved,
  `Nat.noSuchConst.congr_simp` and `Nat.add.hcongr_x` register); the fixture `pl_gen_congr`
  (today the gap at `Nat.add.congr_simp`, the wide side) is ready to flip;
- the records of a declaration Lean refuses (`pl_gen_refwhere`, `pl_gen_refderiv`): the
  tracker's `register_declarations` notes the instance generators, the written auxiliary names
  and the touched constants of a command before it skips a refused declaration, so a refused
  declaration can still widen rules (a) and (b) (wide, never wrong);
- finding B-F9 for constants of lower-bound modules: the summaries do not record the command
  that declared a constant, so a hit of rule (a) there names the module only;
- the concluding resolution sites outside the rule (`frontend::driver::plain_checks`, the
  attribute and initializer targets, `command::pdef::elab` bodies and `command::pdef::ty` (both
  asked since step S4w, part B, for the identifiers of the binders, type and body of a definition
  that is read as a parser, description, string, number or name),
  alias targets): the wrapper of the parser-name site was tried there in
  the second run and taken back (a reference to `f.eq_def` or `S.rec` cost its file, and a hit
  in `command::pdef` hid the planted `KindNameLoopUnchecked`); each needs its own argument
  (whether the resolved constant is of a kind a generated constant never is);
- Lean's refusal with its message at the syntax-name sites (`command::syntax_cmd`) where the
  other form of the name is a constant of the file: the port names the gap there, and gives
  the refusal at parser definitions, Batteries' `alias` and `declare_syntax_cat` only;
- the two probes of the third run (`handover/w11-s4v-work/i9/probe/kinds.lean`, `mutual.lean`
  with `check_kinds.py`: every name right below a written constant is on the list of its kind)
  as a regenerable ignored test of the crate;
- parents that are abbreviations, and the other parents the port cannot place (a possible
  local, an overloaded or possibly generated name, a parent type that is no application of
  an identifier, a structure made by a macro): real Lean (`i7/probe/parents.out`) names the
  projection of `extends A'` with `abbrev A' := A` `toA`; the port keeps no record there and the
  doubt stays (wide, never wrong);
- the parent parts of the written auxiliary names (`extends h : P`, the extending set): no
  input reaches them alone since the third run's structure records (the planted
  `FrontendFault::WrittenAuxNamesDropped` leaves `pl_gen_parent`, `pl_gen_inherit`,
  `pl_gen_parentsabbrfield` and `pl_gen_parentsabbrproj` gaps); whether an input exists where
  they are the only source of the doubt (an imported summary's `extending` set, a `class
  abbrev`) is not examined;
- the cost of the sixth run's rule for a second declaration: a file that declares a name of
  its own twice (an error in Lean either way) is a named gap from the second declaration on,
  also where Lean refuses the second one (`pl_gen_refstruct`, `pl_gen_pdef2`,
  `pl_gen_catquot`); telling the two cases apart needs Lean's reasons to refuse the FIRST
  declaration (the presence class below). A declaration whose header only fails to elaborate
  is no member of that class: Lean adds it with `sorry` (probe
  `handover/w11-s4v-work/i13/probe/declagain`);

ROUTES TO A WRONG KNOWN STATE THAT EXIST TODAY (found by the checks of this step, settled by
real Lean; those of step S4v are present already in the landed step S4t and were the first entries
of the next step; the port's side of them is by reading. Step S4w, part B, closed the four of
point (11) and added the entries at the end of the list, run on both sides except where an entry
says otherwise):
- the presence class (it exists in the landed step S4t: the port entered these constants
  there too): a declaration Lean refuses and the port enters. Known members: a declaration
  without members whose name is an inherited field or reserved (reviewer B's
  `handover/w11-s4v-check/b/probes/q2/Q2C.out`: `def S.Glob` for an inherited field `Glob`);
  the types of A4 = B-G2 below and of what stays of B-G3, entered whole; and in general every
  declaration Lean rejects for a reason the port does not port (a failing `extends`, a type the
  kernel refuses), which no rule of the text shows today. The sentence "no tree difference
  found" was untrue: probe R1 case B of the check of the fifth run
  (`handover/w11-s4v5-check/probes/R1.lean`, `R1.out`; fixture `pl_gen_touchref`) is one. What
  follows from such a constant AFTER the sixth run: every site that resolves an identifier with
  the stopping resolution and concludes from its hit can take the refused constant where Lean
  takes a later candidate or none: the identifiers of `open N (x)`, `open N hiding x`,
  `open N renaming x → y` and `export` (through the namespace `N` the port resolved), the
  parser name of a syntax item, the class tables that narrow the instance and section-variable
  rules, the terms of macros and parser definitions, alias targets; a name the port refuses as
  already declared where Lean registers it (the syntax-name site `command::syntax_cmd` and the
  generated kind-name loop, each with the test the landed step has; smallest input:
  `def T.c : Nat := 1`, then `inductive T where | c | d`, then `syntax (name := T) "zz" : term`); a
  namespace the port opens where Lean reports it unknown. What does NOT follow any more, since
  the seventh run (the sixth run claimed it and the check of that run refuted it with probes
  P1, P2 and b1mod): rule (f)'s touched set and the record of a structure with parents, which
  now read every open declaration and alias Lean can have beside the port's own (since step S4w,
  part B, also where an `open` or `export` is a later part of one command and names a namespace an
  earlier part declared, which was R3A-3) and take a
  constant of a summary written from text as doubtful; and the refusal of a second declaration
  at the tracker, at parser definitions, at `declare_syntax_cat` and at Batteries' `alias`,
  concluded only from a constant a toolchain module declares (the conclusions this step had
  added on top of such a hit, and the alias's landed test with them). The same class ACROSS
  MODULES (a module that compiles under `#guard_msgs` and whose summary holds a constant Lean
  refused; `src/PlGenB.lean`) reaches every landed consumer named above in the importer too;
- A2, a namespace registered by the user name of a private constant's auxiliaries:
  `private def gA (n : Nat) : Nat := match n with | 0 => 1 | _ => 2`, then `open gA ZA`: Lean
  opens both (the matcher `_private.….gA.match_1` registers `gA`: `registerNamePrefixes` takes
  the prefixes of `privateToUserName`, `Lean/AddDecl.lean:59-72`), the port drops the `open`
  as an unknown namespace in a known state; the same for `open TB.c` below a private
  constructor and for `open gC` after a private definition with a `where` auxiliary. The
  namespace test does not ask the private form. Probe `handover/w11-s4v-check/a/probes/P2.lean`
  and `P2.out`, cases A, B, C and the controls A0, B0;
- A4 = B-G2, a type whose member name Lean refuses: `def T.c : Nat := 1` then
  `inductive T where | c | d`; Lean refuses the whole type ("`T.c` has already been declared"),
  so `syntax (name := T)` registers, the port entered `T` and refuses it; the same for a field
  `S.x` after `def S.x` and for a field written twice (`structure S2 where x : Nat; x : Nat`).
  Probes `a/probes/P3.lean`, `P3.out` and `b/probes/P1.lean`, `P1.out`;
  `Lean/Elab/DeclModifiers.lean:247-254` (`applyVisibility` → `checkNotAlreadyDeclared` for
  every constructor, field and parent projection), `Lean/Elab/Structure.lean:673, 783`,
  `Lean/Elab/Inductive.lean:31-79`;
- B-G3, a `mutual` block with one refused member: `def MB : Nat := 1` then
  `mutual inductive MA | a; inductive MB | b end` (and the same with `def mda`, `def mdb`):
  Lean declares nothing of the block, so `syntax (name := MA)` registers; the port enters `MA`
  (every view of the block is made, its names checked, before any declaration is added:
  `Lean/Elab/MutualInductive.lean:1709`, `mkInductiveView` for each member;
  `Lean/Elab/MutualDef.lean:1211`, `expandDeclId` for each view). Probe `b/probes/P1.lean`,
  `P1.out` lines 36, 39, 44, 47. By reading, these two inputs are named gaps since the sixth run (the
  member is a second declaration of a name of the file, `DoubtRule::Redeclared`). Since step S4w,
  part B, a block with a member whose name a toolchain module declares (`mutual inductive MA | a;
  inductive Nat | b end`) is a named gap too. The route stays for a block that Lean refuses for a
  reason the port does not know (the last entries of this list name some);
- A declaration, written plain or alone in its `mutual` block, with a constructor or field whose
  name already stands (`inductive Lean.Parser where | Parser | …`): Lean refuses the whole
  declaration; the port enters the type and its members;
- A plain definition with the name of a section variable, in a `mutual` block and outside it
  (`variable (p : Nat)`, then `def p : Nat := 1`): Lean refuses it and registers a later `syntax
  (name := p)`, which the port refuses. This is by Lean's source (`Lean/Elab/Term.lean`, line 21),
  not asked of Lean; a parser of such a name, or of the name `_root_`, is a named gap;
- A `mutual` block of types whose headers do not agree (`meta` beside a type without it, different
  numbers of parameters, `unsafe` beside a safe type): Lean refuses the block; the port enters the
  types and their namespaces, so it reads on where Lean reports the namespace unknown, and
  registers what follows from that;
- With `autoImplicit` on, Lean's default, a universe auto-bound in one header of a `mutual` block
  of definitions makes Lean refuse the block; the port is known with its token;
- A `set_option maxRecDepth` below the default: Lean keeps the lowered limit behind the end of its
  scope and can refuse a later command for it; the port reads the limit from the scope's options and
  can call such a command known (Lean's side was measured with a macro that is a gap now; the port's
  side is by reading);
- A macro that makes `@[term_parser] syntax (name := k) "t" : command`: by reading Lean's source the
  parser is in the category `term` too; the port is known and has it in `command` only;
- A `let rec` that the text of the command does not show: one inside another one in the template of
  a term macro, or one below an `instance` without a name whose name has macro scopes. Lean refuses
  a later name; the port registers its token. By reading, the same holds below an `initialize`
  without a name and for some `let rec` that a rule on the toolchain's own syntax makes;
- A name in the body of a parser definition that two constants can be under two opened namespaces,
  both functions of a `String`, one giving a `Parser` and one a `String`, where it is not the
  definition's own name (`open A B`): Lean refuses the definition ("Ambiguous term"); the port can
  take one and be known with its token;
- In a `macro_rules`, an antiquotation that is an identifier counts as a variable of the pattern
  also where no pattern binds it. Lean runs a definition there, and syntax with code in it can come
  from it; the port calls the state known;
- In a `macro`, code in an antiquotation that stands in or behind a splice (`$[..],*`), or behind an
  inner quotation, is not seen, and the port calls the state known;
- A `@[csimp]` theorem of the file can make Lean refuse the definition of a later macro; the port
  calls the state known;
- In a `module` file with `prelude`, a splice in a macro's template can call a constant of `Init`
  that the file has for run time only. Lean refuses the macro, the port calls the state known;
- In an `@[expose] meta section`, an identifier of a macro's template that names a private constant,
  or one of a module that is not exported, denotes nothing in Lean; the port calls it that constant;
- With `allowUnsafeReducibility`, a global `[implicit_reducible]` on an abbreviation that macros
  rest on (`Lean.MacroM`) makes Lean refuse every later macro; the port calls the state known;
- At the head of an application in the body of a parser definition, where the name has several
  global readings and one of them gives a parser, the port takes that one. Lean elaborates every
  reading, and where another one types too (a function that gives a `String`, which coerces to a
  parser) it refuses the definition ("Ambiguous term"); the port calls the state known, with the
  parser. The same holds where such an application is an operand of `>>` or `<|>`, the value of a
  `let` or the body of a definition without a type: Lean expects no type there and keeps every
  reading that types;
- By reading only: Mathlib's `scoped[NS]` makes a `with_weak_namespace` command, which the port
  plays without asking the file's rules for that kind; and a file whose header Lean refuses, where
  Lean runs no command, still gets known states from the port.

What neither reviewer of the check examined (their `not_examined` lists): whether each planted
fault's test fails when its code is removed, in depth; private parents, parents later in a
`mutual` block, structures redeclared after a refusal, autoParam fields; the opt-in Assumed
side of A1 to A4 (A1's is pinned since the fifth run: the doubt stays a gap); Lake's constants
by kind; whether the resolution sites (`MacroIdent`, `ParserName`, `OpenId`) need the private
form as well; a refused named instance and the class tables of S4p and S4q; `where`, `let rec`
and `deriving` on refused declarations; the attribute `@[macro k]` on a refused definition
itself; the member-less inherited-field constant behind `export` or a parser-name resolution
(behind `open N (Glob)` it changes a tree: probe R1 case B of the check of the fifth run, the
presence class above); Batteries' `alias` in detail (protected
and private forms, `alias ⟨a, b⟩`, `setExporting false` in a module file); the completeness of
the table of places that enter names beyond `add_const`, `add_alias`, `register_one` and the
effects' namespaces (`initialize`, `register_option`, `register_simp_attr`, `binder_predicate`,
`declare_simp_like_tactic`, `declare_config_elab`, the toolchain macros, unexpander names); the
argument of B-F11; the README's open list item by item.

The one name in doubt on the corpus (finding B-G6): `ImportGraph.WorkspaceModel.InferredLibraryGlob`
(4,498 rows under the opt-in and 33 more against the third run's library). The doubt is Lean's
own question (reviewer B's probe `handover/w11-s4v-check/b/probes/q2/`: Lean refuses a
declaration named after an inherited field, private or not), but the record that would place it
is missing at its source: the tracker of `ImportGraph.WorkspaceModel.Model` made no structure
record for the three structures whose parents are declared in
`ImportGraph.WorkspaceModel.Base` (the summaries carry records; `Model`'s `decl_structs` holds
only `.Module`). The cost is the parent resolution of that module (`Model.lean:75, 90, 157`,
under `open Lean System ImportGraph Lake Lake Shake`), not the site.

**Premises of every known state.** Besides the data and the rules above, a known state assumes
the process configuration the corpus runs use: no `--plugin` and no `--load-dynlib` of user
code (a plugin's `builtin_initialize` runs at start-up and can register a deriving handler, or
anything else, that the text does not show; finding A-N1 of the check of S4s).

- Rule E in the driver (step S4i, entry 2; S-U3 of the W11 user-code decision, D3.2 with the
  narrowing of the fourth door checker): the state before a command is known only if Lean ran
  no code from outside the toolchain up to there (`frontend::usercode`). InForce, the gap
  `UserCodeInForce` from the registering command on, in the file and (through the summary's
  `user_code`, format 9) in every importer: an attribute applied by `@[…]`, `attribute […]`,
  `local` / `scoped` (named as Lean names it, `Lean/Elab/Attributes.lean:51-62`, after its
  macros: a node whose kind has a rule in force is a registration, step S4l) that is no
  toolchain attribute, an `R` row (`R undecided` included: the table's safe default), or an
  `R-if-simproc` row on a simproc declaration (the summary's `simprocs`); `attribute [-a]` of a
  user attribute; `elab`, `elab_rules`, the `simproc` / `dsimproc` commands, a `macro` /
  `macro_rules` / `syntax … =>` whose right side is code (a `macro` the port's template check
  runs itself stays exempt), a `deriving` class outside the toolchain's handlers (until step
  S4s: since then no `deriving` is an entry, its handlers being the toolchain's or an import
  initializer's), an explicit
  `autoParam T c` with a user constant, `deprecated_syntax` with alternatives. A template rule
  whose right side holds a door (a `kind … C` node, `decide` with a native configuration) is
  code in force by itself (entry `Rule`): the toolchain builds syntax of extensible kinds that
  no tree shows (`get_elem_tactic` for `a[i]`, `trivial`), so a user rule for such a kind runs
  user code at a plain `def`; since such a rule is in force from its own command on, no
  closure over other rules is needed. RunAt, the gap `UserCodeRunAt { kind }`: a node of a
  `kind … C` row anywhere in the command's tree or in an expansion the driver follows (a node
  inside a quotation is data, except through a rule's right side), and the `by` defaults of
  the closure (`auto_tactic_kinds`) at the header; `decide`'s configuration is read as Lean
  reads it (names unescaped, only the literals `true` / `false` as values; anything else is a
  door); the Verso docstring body is a door where the port builds it, which it does as Lean's
  parser does, only where `doc.verso` is true. `#eval`, `run_cmd`, `#guard` and the other
  command kinds with a row are decided by the table (`frontend::decisions`), not by hand;
  `Lake.DSL.metaIf` and `Lake.DSL.requireDecl` stay without elaborator in `lean` (their rows
  describe the `lake` binary: a lakefile read by Lake itself is not what mode N models).
  `simp`, `decide` without configuration, `omega`, `by`, `#check` are not doors. Real Lean on
  the fourth checker's probe cases G, T, K with their controls, a module with
  `(h : p := by native_decide)` and its importer, and seven more files
  (`tests/frontend_usercode_lean.rs`; the decision's own fixtures status-only). The table is
  applied as it is (provisional); since step S4k `inherit_doc` is an `attrnot` row and
  `dynamicQuot` is conditional (the audit of those two verdicts, door round six). The summary also records the
  attributes the module's initializers register (`attributes_defined`: the `name` of
  `registerBuiltinAttribute`, `registerTagAttribute`, `registerParametricAttribute` when the
  port reads it as a name literal, with the registering declaration); the driver does not need
  it (an attribute that is no toolchain attribute is a registration wherever it is applied).
  A summary of a module outside the toolchain whose `user_code`, `auto_tactic_kinds` or (since
  step S4l) `text_eval_hatches` is not recorded (`None`: a summary a caller supplies, or another producer's) leaves its importers'
  headers the gap `UserCodeNotRecorded { module }` (step S4j; the toolchain's own summaries are
  exempt, the door table speaks for them), and an `R-if-simproc` attribute (`simp`, …) on a
  constant of an import asks only the summaries outside the toolchain whether it is a simproc.
  A node whose kind names a door is a door whatever parser built it: real Lean runs the
  builtin `#eval` elaborator on a node of kind `Lean.Parser.Command.eval` that a user
  `@[command_parser]` `ParserDescr` built (`u_kind_name`); the port stops at that definition
  (registering a parser from an evaluated `ParserDescr` is not ported: the real gap
  `CommandNotImplemented`), so the door there is checked by unit tests only. Real Lean on
  three Verso fixtures (`v_verso`, `v_verso_control`, `ih_verso_toolchain`); the Verso body
  row stays wider than Lean where the port cannot tell whether `doc.verso` is set (listed
  under "still too wide" below).
- The opt-in status Assumed (step S4j; S-U4 of the W11 user-code decision, D3.5):
  `Frontend::assume_user_code(true)` (default `false`) is a trust decision of the caller, not a
  claim of the crate. Under it the gaps of user code (`UserCodeInForce`, `UserCodeRunAt`, an
  import whose summary is `Assumed`) do not end what is claimed; the state records
  `UserCodeAssumed { first, count }` (the first user code passed over, and how many), never
  `None`, and any other gap replaces it (the first real gap wins). `FrontendState::status()`
  says `Known`, `Assumed` or `Gap`; the computed state is the same with and without the opt-in.
  Assumed claims: the port's state equals Lean's IF the user code passed over left the parser's tables alone AND declared no name or namespace that a later conclusion of the port tests (an attribute of an imported module whose `add`
  declares `foo_gen` makes Lean refuse a later `syntax (name := foo_gen)` without touching any
  parser table: the assumption covers the names and namespaces user code declares, finding
  B-F7 of the check of S4t; the Assumed figures below rest on the assumption in this full
  form). It does not claim that it did: in `use_attr` (an attribute whose `add`
  adds the token `uctkAttr`) the state is Assumed and the tree of the second `#check uctkAttr`
  differs from Lean's; in `as_inert_attr` (the same attribute with an `add` that does nothing)
  every tree is Lean's (real Lean on both, `tests/frontend_usercode_lean.rs`). A summary made
  under the opt-in has the status `Assumed`; an importer without the opt-in reads it as
  `ImportedSummaryPartial`. The three figures of the pinned corpus (443,238 commands;
  `OXILEAN_MODE_N_ASSUME=1` on `mode_n_corpus_run`; since step S4m "kind answers" is the
  measured list of command kinds, `Frontend::with_measured_no_effect`, and
  `OXILEAN_MODE_N_NO_MEASURED=1` runs without it; until S4l "measured answers" also meant the
  initializer answers of `OXILEAN_MODE_N_INIT_ANSWERS`, which could count rows as known through a
  probe that cannot see what an initializer left running: the figures of S4j and S4k that rest
  on them are RETRACTED, see the `UserCodeInForce` item above):

  | run | known (identical / different) | assumed, gold mode `full` (identical / different) | assumed, gold mode `scoped` (identical / different) | gap |
  |---|---|---|---|---|
  | kind answers (S4w, part B: hidden code, template types) | 3,558 / 0 | 297 / 0 | 5,009 / 0 | 434,374 |
  | no measured answers (S4w, part B: the same two) | 3,558 / 0 | 297 / 0 | 2,743 / 0 | 436,640 |
  | kind answers (S4w, part B: the names a command writes, declarations refused by their text) | 3,558 / 0 | 297 / 0 | 5,009 / 0 | 434,374 |
  | no measured answers (S4w, part B: the same two) | 3,558 / 0 | 297 / 0 | 2,743 / 0 | 436,640 |
  | kind answers (S4w, part B: rules in force, macro code, names with macro scopes) | 3,558 / 0 | 297 / 0 | 5,009 / 0 | 434,374 |
  | no measured answers (S4w, part B: the same) | 3,558 / 0 | 297 / 0 | 2,743 / 0 | 436,640 |
  | kind answers (S4w, part B: the parts of one command, root auxiliaries, `mutual` blocks) | 3,558 / 0 | 297 / 0 | 5,009 / 0 | 434,374 |
  | no measured answers (S4w, part B) | 3,558 / 0 | 297 / 0 | 2,743 / 0 | 436,640 |
  | kind answers (S4v: the doubt per kind of constant) | 3,558 / 0 | 297 / 0 | 5,009 / 0 | 434,374 |
  | no measured answers (S4v) | 3,558 / 0 | 297 / 0 | 2,743 / 0 | 436,640 |
  | kind answers (S4t: the declaration set as a lower bound, rule (a) narrowed) | 3,558 / 0 | 189 / 0 | 2,466 / 0 | 437,025 |
  | no measured answers (S4t) | 3,558 / 0 | 189 / 0 | 2,432 / 0 | 437,059 |
  | kind answers (S4s: the `deriving` rule, `maxSynthPendingDepth` by value) | 3,558 / 0 | 738 / 0 | 9,066 / 0 | 429,876 |
  | no measured answers (S4s) | 3,558 / 0 | 297 / 0 | 2,776 / 0 | 436,607 |
  | kind answers (S4r, final library: value positions and the `ElabError` rule) | 3,414 / 0 | 262 / 0 | 5,066 / 0 | 434,496 |
  | no measured answers (S4r, final library) | 3,129 / 0 | 192 / 0 | 2,090 / 0 | 437,827 |
  | kind answers (S4r, instance 1: every value position shown accepted) | 3,414 / 0 | 262 / 0 | 5,066 / 0 | 434,496 |
  | no measured answers (S4r, instance 1) | 3,129 / 0 | 192 / 0 | 2,090 / 0 | 437,827 |
  | kind answers (S4q: the narrowing in the file's closure) | 3,414 / 0 | 262 / 0 | 5,066 / 0 | 434,496 |
  | no measured answers (S4q) | 3,129 / 0 | 192 / 0 | 2,090 / 0 | 437,827 |
  | kind answers (S4p, entry 1: the class table) | 3,414 / 0 | 262 / 0 | 5,066 / 0 | 434,496 |
  | no measured answers (S4p, entry 1) | 3,129 / 0 | 192 / 0 | 2,090 / 0 | 437,827 |
  | kind answers (S4o) | 3,414 / 0 | 262 / 0 | 5,066 / 0 | 434,496 |
  | no measured answers (S4o) | 3,129 / 0 | 192 / 0 | 2,090 / 0 | 437,827 |
  | kind answers (S4n, final library) | 3,419 / 0 | 274 / 0 | 5,064 / 0 | 434,481 |
  | no measured answers (S4n, final library) | 3,134 / 0 | 204 / 0 | 2,088 / 0 | 437,812 |
  | kind answers (S4n, instance 2: entries 1 to 4) | 2,898 / 0 | 794 / 0 | 9,776 / 3 (repaired in instance 3) | 429,767 |
  | no measured answers (S4n, instance 2) | 2,860 / 0 | 248 / 0 | 2,419 / 1 (repaired in instance 3) | 437,710 |
  | kind answers (S4n, instance 1: entries 1 to 3) | 3,809 / 0 | 951 / 0 | 9,233 / 0 | 429,245 |
  | no measured answers (S4n, instance 1) | 3,329 / 0 | 227 / 0 | 2,242 / 0 | 437,440 |
  | kind answers (S4m) | 3,809 / 0 | 952 / 0 | 9,745 / 0 | 428,732 |
  | no measured answers (S4m) | 3,329 / 0 | 228 / 0 | 2,279 / 0 | 437,402 |
  | measured answers (S4l; S4m measured that its initializer answers carried no row: the same as S4m's kind answers) | 3,809 / 0 | 952 / 0 | 9,745 / 0 | 428,732 |
  | no measured answers (S4l) | 3,329 / 0 | 228 / 0 | 2,279 / 0 | 437,402 |
  | measured answers (S4k), RETRACTED (initializer answers; 311 rows wrong, S4l) | 4,120 / 0 | 945 / 0 | 9,441 / 0 | 428,732 |
  | no measured answers (S4k) | 3,329 / 0 | 228 / 0 | 2,279 / 0 | 437,402 |
  | measured answers (S4j), RETRACTED (initializer answers) | 3,095 / 0 | 973 / 0 | 10,438 / 0 | 428,732 |
  | no measured answers (S4j) | 2,984 / 0 | 249 / 0 | 2,603 / 0 | 437,402 |

  Only a `full` gold record ran the user's code; in a `scoped` one Lean did not either, so an
  identical tree there is weaker evidence. The assumed figure is small because of 25 modules
  whose own gap is no user code: toolchain macros not ported yet (`declareCoreConfigElab` in
  `Mathlib.Tactic.Simps.Basic`, `declareTacticConfig`, the `simproc` command macros,
  `declareCommandConfig`, `unseal`), ProofWidgets' demo commands, Lake's manifest; almost every
  Mathlib file imports one of them (`ImportedSummaryPartial`, 428,071 rows with the measured
  answers). A command run by the file's own elaborator stays the real gap
  `ElabCommandEffectUnknown` under the opt-in (`as_real_after`).
- Rules at any depth, `mutual`, `hygiene` and parser attributes (step S4f, entries 2, 5, 6, 7):
  the imports' macro and elaborator entries for a toolchain kind, and the entries of any module
  other than the declaring one for a kind ported by hand, are asked for every command node the
  tracker elaborates (`… in`, `mutual`, expansions), against the entries in force at that node
  (`u_open_in`: an import's `macro_rules` for `open` under `open Foo in`; `u_rebound_rule`: a
  newer `macro_rules` for Batteries' `alias` kind, with a stand-in declaring module). Not done:
  such an imported entry is not run there, it is the named gap (`MacroNotExpanded` when a
  macro comes first, else `ElabCommandEffectUnknown`). The preamble of a `mutual` block
  (`open`, `set_option`, `variable`, `universe`, `#check` before the first declaration) is
  elaborated inside `section … end` as `expandMutualPreamble` does (mode N; `f_mutual_preamble`).
  A `macro` (or a `Macro`-typed definition) defined where `hygiene` is false is kept as Lean
  code the port does not run, so its uses are `MacroNotExpanded` (Lean quotes its identifiers
  without a macro scope; not ported). An `attribute` command that gives or erases a parser
  attribute `<cat>_parser` (also `local` / `scoped`) or `run_parser_attribute_hooks` on an
  existing constant is the named gap `ElabCommandEffectUnknown` (Lean adds the constant's parser
  to the category; not ported). Real Lean on ten files of `tests/fixtures/frontend/rule_entries/`
  (`f_*`) and two importers of `tests/fixtures/frontend/imported_rules/`. A command after an
  own `macro` whose template is `open Foo` is still `MacroNotExpanded` (`f_nested_open_rule`,
  conservative: the template is not instantiated).
- Left from the reports of steps S4c and S4d (finding B7 of their review): the corpus driver
  does not compare the rule records of the summaries it makes with the dump's (scoped entries
  are not compared either); a residual of 861 rows of S4c's run was not investigated; an
  erasure of a constant without the entry (`attribute [-command_elab] f` where `f` has none)
  gives no copy of Lean's error message; the `ImportedSummaryPartial` closure of `module` files
  over-carries (an import that a `module` file does not re-export still carries its gap).
- The whole corpus is read command by command in mode N. Step S4b's last full run (9,332
  modules, 443,238 commands, 482 s, 881 MB) gave 443,229 commands identical to Lean in a known
  state, none different, and 9 under a carried gap (a count step S4c showed to be overstated:
  imported macros and elaborators were taken as toolchain commands without effect; its own
  figures are below); 6 summaries are partial. Their root causes:
  the ProofWidgets `#browse` macro (its right-hand side is Lean code applied to a quotation),
  `#expr_graph` of `ExprGraph` (its own `elab`, not in the measured list because gold could not
  import the file), and `Lake.Load.Manifest`, whose data is not shipped (two `importGraph`
  modules and the two modules that import them). All 9,159 summaries made from source equal
  the dump's (Batteries' `alias inProject` of a description now declares its constant).
  That figure needs the measured list the corpus driver computes from the gold dump
  (`Frontend::with_measured_no_effect`, the kinds whose every gold row has an empty
  `scoped_reason`). The crate ships no such list: a user's run over the same files without it
  makes every module that uses an `elab` command of its own or of an import (Mathlib's
  `AdaptationNote`, `CompileInductive`, `Sat.FromLRAT`, the `Counterexamples` file with its own
  `elab`, …) a partial summary, and every file that imports such a module (directly or not)
  starts with the gap `ImportedSummaryPartial`.
- `ImportedSummaryPartial`: a file whose import closure holds a partial summary starts with this
  gap (the nearest such module and its root cause), so every command of it is carried, even
  where the partial module's missing part could not reach the file.
- A command whose kind an imported module outside the toolchain registered, or for which an
  import adds a macro or elaborator, is classified by what the imports export (step S4c,
  `frontend::cmdkinds`, crate-internal): the toolchain's macros and elaborators ship as
  `data/core.cmdkinds.jsonl` (163 kinds, `grammardump cmdkinds --import Lean,Lake`), a module
  summary from source records the global and scoped macro and elaborator entries of its file
  (`ModuleSummary::command_rules`, `SUMMARY_FORMAT` 5). The template of an imported `macro`
  command is recorded with its rule (`command::cmd_macro::TemplateRecord`: the quotation's body
  in canonical bracket form, the pattern variables, the functions of its antiquotation terms as
  resolved where the macro was defined) and instantiated on the importer's commands, a scoped
  one only where its namespace is active (newer than every global macro of the kind, as
  `activateScoped` puts it on top of the table); Aesop's `declare_aesop_exception` is. A
  template with an identifier of its own text inside `open`, `export` or `attribute` is not
  instantiated (`MacroNotExpanded`): Lean resolves such a name where the macro was defined
  (the quotation's `preresolved` bindings; real Lean opens `P.Inner` for `open Inner` of a
  macro defined in `namespace P`), which the port does not record. An
  imported macro of any other form (`macro_rules` with
  a pattern of its own, a `notation` used as a command, which summaries do not record;
  scoped macros of one kind from two namespaces, whose order is the
  order of the activations) is the named gap `MacroNotExpanded`. **Which macros are followed:**
  the templates of `macro` commands, the file's and the imports', and the toolchain's own macros
  (by hand ports); a macro written as Lean code outside the toolchain (`@[macro k] def f : Macro
  := …`), Mathlib's `lemma` first of all, is not run: it is the named gap `UserCodeInForce` at
  its attribute and at the header of every importer, until a later step follows it. A rule of any form that makes an attribute other than one written, harmless
  one is the same gap at the rule. An imported elaborator is
  `ElabCommandEffectUnknown` unless the measured list names the kind. A summary without these
  records (one made from the grammar dump's records, or of an older format) leaves every
  command of a kind the imports could have a rule for unknown. A full mode-N run with these rules (step S4c, with imported templates
  expanded): 443,238 rows, 353,779 in a known state and identical, 0 known and different,
  89,459 carried, 1,956 partial summaries, 9,159 summaries made from source equal to the
  dump's; 89,444 of the carried rows go back to one gap, Mathlib's `suppress_compilation`
  (a macro whose body is a `do` block; it puts `elabSuppressCompilationDecl`, Lean elaborator
  code, in front of the declaration elaborator for the rest of the section: 14 files use it
  themselves, 1,925 inherit it through a partial summary), the rest to `htmlCmd` (6 rows),
  `#browse` (1) and the headers that import `Lake.Load.Manifest` (8).
- The hand ports of kinds of modules outside the toolchain (Batteries' `alias`, `notation3`,
  `scoped[NS]`, `name_poly_vars`, `name_power_vars`, `unsuppress_compilation … in`,
  `with_weak_namespace`) apply only to the kind their declaring module registered, and the port
  of Mathlib's `mkMapping` only where `Mathlib.Util.Superscript` is in the environment
  (`frontend::ported`, `CommandEnv::has_module`); a file that registers such a kind itself gets
  the general rules, and a kind of that name the tracker would take apart is
  `ElabCommandEffectUnknown`. A parser attribute on Batteries' `alias` is the named gap
  `CommandNotImplemented` (Lean applies the attributes to the new constant).
- Command macros whose antiquotations are Lean terms are expanded only for the closed set of
  `command::macro_eval` (pattern variables, `x.getId`, literals, `++`, `mkIdent`, `quote`,
  application, `$`, `<|`, parentheses); any other term (`Name.appendAfter`, a function of the
  file such as its own `mkIdent`) is the named gap `MacroNotExpanded`; an identifier the port
  cannot resolve inside a term outside that set is also this gap (conservative: Lean would add
  no rule). An identifier the port cannot resolve inside the closed set is read as Lean's
  "unknown identifier" (no rule), which is not Lean's answer when the constant exists but the
  port's set of declarations lacks it (an unnamed instance, a generated name: finding B1 of the
  S4b review, step S5). The macro scope numbers of nested expansions and of expansions under
  `… in` are Lean's `nextMacroScope` (step S4d: one per `elabCommand` call, null nodes
  included, one per macro entry tried; `tests/frontend_macro_scopes_lean.rs`, real Lean's
  `_hyg.3` to `_hyg.17`); after an elaborator whose own scope use the port does not count (a
  declaration, any leaf) the number is unknown for the rest of the command, and a later
  expansion that registers syntax or declares a name under it is the named gap
  `MacroScopeUnknown` (Lean's `_hyg.9` in `s_leaf`). The `usedQuotCtxts` entries Lean's declaration elaborators add with declaration-name hints
  are not followed; they change a context index only on a 32-bit hash collision.
- A command the file elaborates with Lean code (`elab`, `elab_rules`, `@[command_elab]`) is the
  named gap `ElabCommandEffectUnknown` unless the caller gives a measured list
  (`Frontend::with_measured_no_effect`); the crate ships none (the corpus driver computes it
  from the gold dump).
- A file's own parser definition that uses a hand-written parser function of an imported
  module (Mathlib's `Superscript.scriptParser`) is a named gap: the evaluator knows the
  signatures of ported parser functions only. A definition of a character mapping type
  (`Mathlib.Tactic.Superscript.Mapping`) is evaluated when its value is `mkMapping` of two
  string literals (fixtures `tests/fixtures/frontend/script`, records equal the dump's).
- A `Layered` source compiles each imported registration once, with every alias of its
  summaries; a file whose alias table differs (an alias of a summary not in force,
  `frontend::alias`) recompiles the registrations and constants that reach such an alias with
  its own table, as Lean's `mkLazyImportedParser` does, and the header cache is not used for
  that file (no corpus file is in that case: Mathlib's only aliases are registered in a `meta
  section`). A failing lazy imported parser keeps the information (first tokens, tokens,
  kinds) of the shared compile; Lean keeps the recorded first tokens and drops the collected
  tokens and kinds on error (its token table comes from the `.olean` token entries, which the
  shared compile reproduces).
- Batteries' `alias` of a `Parser`-typed constant, and a public alias of a private description
  in a `module` file, are the named gap `CommandNotImplemented` (an alias of a `ParserDescr` /
  `TrailingParserDescr` constant is ported, `command::pdef::decl_alias`, with its `meta` mark:
  the target's mark or the alias's own modifier, so a `syntax` in a `module` file refuses an
  alias of a run-time description as Lean does). `meta alias` of a run-time target and
  `noncomputable alias` are the named gap too (Lean leaves such an alias without code).
- Resolving parser constants by name over every summary of one `Layered` source differs from
  Lean in one case: two modules that define the same parser constant and are never imported
  together. Lean reads each module's own constant. A source built per import closure matches
  Lean (as the corpus driver does). A shared source marks a file that loads either module as
  not known (`ModuleSource::defines_duplicate`).
- The data of the 37 toolchain modules outside `import Lean, Lake` is not shipped (their edges
  are): such a module loads no data and the state is marked as not known.
- A summary made from the grammar dump's records does not say which constants are marked
  `meta`. A parser constant read from such a summary is never refused. Summaries made from
  source carry the mark (`SummaryConst::meta`), and the driver refuses an unmarked constant of
  a module imported for run time, as Lean does (fixture `m_mark_pub`).
- A `ParserDescr` definition of the file is evaluated only when its value is constructor
  applications of `ParserDescr` with literal arguments (`def pd10 : ParserDescr :=
  ParserDescr.node `k 1024 (.symbol "pd10!")`, by position or by name, scalar constants such as
  `maxPrec`; fixture `s2b_c09_descr_term`, 30 commands answered by real Lean, and
  `w9c_c06_pdef` #23 now equal). Any other value (a function call such as `toString "x"`, a
  reference to another description constant, a `let`) needs Lean's evaluator and is a named
  "not implemented" gap (`s2b_c09_descr_term` #24); a parser attribute on such a definition is
  not implemented either.
- Macro scope numbers after an elaborator the port does not count are the named gap
  `MacroScopeUnknown`, and `isValidSyntaxNodeKind` is approximated by the active kinds; a file rule that Lean would reject with
  `unsupportedSyntax` still gives a named gap (conservative); nested scope commands whose kind
  has a file rule are not flagged.
- Exporting is decided per command from its tree (a non-local `attrKind` child, or a syntax
  abbreviation with an explicit `public`), not by each elaborator: for `macro`, Lean resolves
  the argument parsers first without exporting and fails later in `elabSyntax`; the port fails
  in the first resolution with the same message text, and nothing is registered in both.
- The messages of predicted elaboration errors (`CommandStep::effect_messages`) are positioned
  at the command's start and are not compared with real Lean's; the text of "must be imported
  publicly" is checked only through its effect on the following commands.
- No known difference in a gate row (`w9c_c06_pdef` #25 differed until the evaluation of
  `ParserDescr` constructor applications), and a command of a wrapper kind at a leaf
  (`unsuppress_compilation … in`) gets a named gap instead of its scope.
- The data of `Lake.Load.Manifest` is not shipped (it is among the toolchain modules outside
  `import Lean, Lake`): the gold file `importGraph/ImportGraphLake/CurrentModule.lean` carries a
  named state gap for it (`HeaderNotKnown`; with `ImportGraphLake/Workspace.lean`, which imports
  `Lake.Load.Workspace`, at most 8 rows of the corpus). Step S4s left it (its entry E6): every
  shipped `core.*` file is one dump of the environment `import Lean, Lake`, so shipping these
  modules means dumping a wider environment, which changes every data file, its checksum and
  the pinned counts of the grammar tests (parsers, modules, declarations) and mode G's toolchain
  grammar, a change larger than the 8 rows; the imports of those modules are shipped already
  (`core.imports.jsonl`, the 37 `.olean` files outside the environment).
- The language server's import level (`Elab.inServer`, which only the initializer rule of
  aliases reads) is not modelled.

Known limits of the parser, for a consumer that parses text being typed:

- **A run of `$(` is exponential** in the parse (H1 of the W10 review): about 1.9 times per
  `$(` in a debug build (8 repetitions 3.3 s, 10 repetitions 10.9 s, 12 over 20 s). Real Lean
  v4.37.0-rc1 does the same and is slower: 5 repetitions parse in 2 s, 10 repetitions in a file
  ran over 5 CPU minutes without finishing, 40 reached a 4 GB limit. It is Lean's own behaviour
  (the category parser backtracks over the antiquotation alternatives with no memoisation), so
  it is not changed. A consumer needs a time budget per parse (`h1_dollar_paren_run_is_exponential`
  is the named, ignored case).
- **Memory grows with nested scopes that each define parsers** (M1): `N` unclosed `section`
  lines each followed by a `notation` use 0.7 GB at N=50 and 2.3 GB at N=100 in a debug build,
  and 5.2 GB (killed at the 4 GB limit) at N=300 with `syntax`; 2,000 plain `section` lines
  cost 0.19 GB. Each level's parser state is copied on its first write
  (`env::stack::ParserStateStack::insert_into`), where Lean's persistent structures share.
  Real files nest one to three deep. Not changed in this release.
- **A run of unclosed `namespace A` lines costs more than linear time** (R1, found by the long
  mutation run on this tree; not in the review's report): debug build, loaded machine, 250 lines
  1.4 s, 500 lines 2.8 s, 1,000 lines 14.3 s (named, ignored case
  `r1_nested_namespace_run_is_slower_than_linear`). Real files nest a few levels. Not changed;
  the same remedy as above (a time budget).
- **Two more time costs on odd text, found when the default mutation tests were given fixed
  sets** (D1, D2): 2,000 nested list lines in a Verso doc comment (4 MB of indentation) take 8 s
  alone in a debug build; a run of `{r}[` openers in a doc comment takes about 2 s at depths 159,
  161, 330 and 2,000 alike (the depth limit of 160 caps it; depth 40 is fast), and 5 to 11 s with
  the crate's other tests running beside it. Named, ignored cases `d1_two_thousand_nested_list_lines`
  and `d2_doc_role_nesting_near_and_past_the_limit`. Not changed.
- Debug-build cost of a parse is about 80 ms for a file without imports and several seconds for
  `import Lean` headers on a loaded machine (the W10 review; release builds were not measured).

The crate does not depend on any other OxiLean crate, performs no file access outside of its tests
and builds for `wasm32-unknown-unknown`.

The crates.io package does not ship `tests/fixtures/native/` (real Lean's recorded answers for the
hand-written parsers, about 149 MB; the registry accepts 10 MB per package). The tests that read
it, `tests/native_*.rs` (the family replays and their `*_faults.rs` tests), `tests/native_harness.rs`
(with `tests/native/harness/`) and `tests/engine_oracle.rs`, need a checkout of the repository;
everything else in `tests/` runs from the package.

## Licence

Apache-2.0. The algorithms are ported from Lean 4 and the shipped grammar data is extracted from the
Lean 4 toolchain (Apache-2.0); the dump tool also extracts Mathlib 4's grammar, which is not shipped.
The test fixtures of the package include copies of three third-party files (Apache-2.0, their
headers kept): Batteries' `Batteries/Tactic/Alias.lean` and `Batteries/CodeAction/Deprecated.lean`
(verbatim, `tests/fixtures/frontend/batteries_alias/src`), and Mathlib's
`Mathlib/Util/Superscript.lean` (modified: one import line, marked in the file, with a notice at its
end; `tests/fixtures/frontend/script/src`), plus two records of the Mathlib grammar dump
(`tests/fixtures/frontend/script/dump-mappings.jsonl`) and real Lean's answers for them.
See `NOTICE`.
