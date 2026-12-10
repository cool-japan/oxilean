# oxilean-syntax

A Rust port of Lean 4's parser engine. The grammar is not written in this crate: it is data,
dumped from real Lean (the toolchain and Mathlib), and the engine runs it the way Lean runs its
own parsers. The pinned versions are Lean v4.37.0-rc1 and Mathlib `a855d08be9`.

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
  defaults, scalar values), which the evaluator of parser-typed definitions reads;
  Mathlib's grammar is not shipped.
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
  `Native` primitive. The corpus figures above are those of phase 3d; the pass over the gold
  dump after this merge is the orchestrator's.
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

Not done (from the reports of steps S2, S2b and S3 of wave W11):

- Summaries of other libraries are not computed from their sources yet (step S4 of the wave):
  a caller supplies them (`Layered`). With summaries made from the grammar dump's records the
  state after every one of the 9,308 gold headers equals gold's (G-B1); without a summary, an
  import of a module that is not a toolchain module gives the header issue for an unknown
  module prefix and the state of the file is marked as not known. The whole corpus read command
  by command in mode N is steps S4 to S6; Mathlib's own commands are parsed in mode G (the gold
  dump), where all 443,238 are identical.
- The initializer rule of parser aliases from summaries (in force in a `module` importer only
  through `meta import`, `import all` or a `meta` initializer) is step S4. Until then the
  aliases of every summary of a `Layered` source are in the alias table of every file read
  with it, whether the file loads the declaring module or not (a known wrong state for a file's
  own `syntax` naming such an alias; the toolchain's aliases are builtin and unaffected).
- The data of the 37 toolchain modules outside `import Lean, Lake` is not shipped (their edges
  are): such a module loads no data and the state is marked as not known.
- The `meta` phase check of parser constants imported from modules OUTSIDE the toolchain
  (module summaries) is not done: which of their constants are marked `meta` is not in a
  summary yet, so such a parser is never refused. The check of toolchain parsers is done
  (`getIRPhases`: the 1,159 marked constants are `.comptime`, the other 616, listed in
  `data/core.meta-unmarked.txt`, have their module's `irPhases`; fixtures `s2b_m06` to `s2b_m08`
  and `s2b_c08`, 40 commands answered by real Lean), and so is the check of the file's own
  parser declarations; the message names the constant as `delabConst` shows it
  (`unresolveNameGlobal`: `app` under `open Lean.Parser.Term in`).
- A `ParserDescr` definition of the file is evaluated only when its value is constructor
  applications of `ParserDescr` with literal arguments (`def pd10 : ParserDescr :=
  ParserDescr.node `k 1024 (.symbol "pd10!")`, by position or by name, scalar constants such as
  `maxPrec`; fixture `s2b_c09_descr_term`, 30 commands answered by real Lean, and
  `w9c_c06_pdef` #23 now equal). Any other value (a function call such as `toString "x"`, a
  reference to another description constant, a `let`) needs Lean's evaluator and is a named
  "not implemented" gap (`s2b_c09_descr_term` #24); a parser attribute on such a definition is
  not implemented either.
- The exporting `hasConst` of `elabSyntax`'s generated-name loop reads the private part; it
  differs from Lean only when a privately imported module has a constant of the generated name.
- Macro scope numbers of expansions are the driver's own counter, and `isValidSyntaxNodeKind`
  is approximated by the active kinds; a file rule that Lean would reject with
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
  named state gap for it.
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
See `NOTICE`.
