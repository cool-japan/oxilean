//! Grammar data: the dump taken from real Lean, and the interface from that data to parsers.
//!
//! Lean's grammar is not in its parser engine: it is the set of parsers registered in the
//! environment, most of them compiled from data (`ParserDescr`). This crate takes that data from
//! a **grammar dump** written by a Lean program (the dump tool) that walks a real environment.
//! This module holds
//!
//! 1. the record types of the dump ([`Record`] and the trees [`DescrTree`], [`ExprTree`]),
//!    whose documentation **is the specification of dump format v2**, and
//! 2. the interface of the compiler from a description or a walked expression to a parser
//!    ([`GrammarCompiler`], with the parser type in [`ParserAlgebra`] and constant evaluation
//!    injected through [`ConstSource`]).
//!
//! The computations (rules C2-C4 of the command study) are here too:
//!
//! * [`Grammar`] and [`GrammarLayer`]: dump text as layers
//!   (toolchain, Mathlib, one per-file dump) and the [`ConstSource`] over them, with the loader
//!   rules below;
//! * [`Compiler`]: the [`GrammarCompiler`] for any [`ParserAlgebra`] and [`ConstSource`];
//! * [`InfoAlgebra`]: the algebra whose parser is [`crate::parser::ParserInfo`] (first tokens,
//!   tokens, kinds), with [`ParserSummary`] for what a `parser` record stores;
//! * [`natives`]: the information of the primitives the engine implements, with the table the
//!   engine's algebra reuses ([`native_spec`], [`native_info`], [`NATIVE_FUNCTIONS`]; how, in the
//!   module documentation); every other native (the hand-written parsers and the four primitives
//!   whose function is in [`crate::native`]) is declared once in its family module of the
//!   registry ([`crate::native::registry`]), which [`native_spec`] and [`native_info`] ask;
//! * [`combinators`]: ports of the Lean combinators the natives are written with
//!   (`mkAntiquot`, `many`, `optional`, …) at the level of information;
//! * [`filing`](mod@filing): `addLeadingParser`/`addTrailingParser` and `indexed`.
//!
//! Measured against the pinned dumps of format 2 (task 1.4, test `grammar_gate`): the
//! information computed from records whose stored first tokens, filing and tokens were removed
//! before loading equals the stored values for **every** `parser` record, without exception:
//! core 1,217/1,217, Mathlib 1,821/1,821, per-file 1,431/1,431 (475 files).
//!
//! # Dump format v2
//!
//! ## Files
//!
//! A dump is a directory. `<env>` is `core` (the toolchain: `import Lean` and `import Lake`) or
//! `mathlib` (what `import Mathlib` adds to `core`; no record of a toolchain module is repeated
//! there).
//!
//! | file | content | since |
//! |---|---|---|
//! | `<env>.jsonl` | one [`HeaderRecord`], then [`CategoryRecord`]s, [`RootRecord`]s, [`ParserRecord`]s, [`DefRecord`]s | v1 |
//! | `checks/ptyped-<env>.tsv` | every constant whose type is a parser or description type or a function type ending in one (`grammardump ptyped`, columns `name module result arity class reason type`); each is a constructor, a primitive or has a record (W9; checked by `tests/dump_v2.rs`); not input to a loader | **v2 (W9)** |
//! | `<env>.aliases.jsonl` | [`AliasRecord`]s | v1 |
//! | `<env>.consts.jsonl` | [`ConstRecord`]s: every parser-typed constant with its module | **v2** |
//! | `<env>.namespaces.jsonl` | [`NamespacesRecord`]s: the registered namespaces per module | **v2** |
//! | `<env>.mappings.jsonl` | [`MappingRecord`]s: character mappings as data | **v2** |
//! | `<env>.modules.txt` | the modules of the environment, one per line, **in import order** (the order in which Lean replays their entries) | v1 |
//! | `<env>.tokens.txt` | the token table after import, one token per line, sorted | v1 |
//! | `<env>.tokens.tsv` | the same with the module that adds each token ([`TOKENS_COLUMNS`]): v2 writes `builtin` for every token of the builtin token table, otherwise the first module (in import order) with a global token entry for it, and `builtin` again for a token without such an entry (`GD/Env.lean`, `tokModule`; the shipped `core` dump has none: its `builtin` tokens are exactly `core.builtin-tokens.txt`); scoped token entries are not listed (each is a token of a scoped parser entry of the same module and namespace, checked by `grammardump stokens`) | v1 |
//! | `<env>.defs.txt` | the names of the `def` records of `<env>.jsonl` | v1 |
//! | `core.builtin-tokens.txt` | the token table `Lean.Parser.parseHeader` starts from, `getTokenTable (← mkEmptyEnvironment)` (the builtin token table), one token per line, sorted (`grammardump builtintokens`, no import; shipped, [`embedded::builtin_tokens`]) | **v2 (W9 instrument 2)** |
//! | `local/<path>.jsonl` | per-file dump of the source file `<path>.lean`: one [`HeaderRecord`], then the records of what the file itself registers (in format 2 also its `const` and `namespaces` records when made in full mode) | v1 |
//! | `primitives.tsv`, `opaque.tsv`, `categories.tsv` | summaries ([`PRIMITIVES_COLUMNS`], [`OPAQUE_COLUMNS`], [`CATEGORIES_COLUMNS`]), written by `grammardump summaries` from the records; not input to a loader | v1 (v2: no `kind` column in `primitives.tsv`) |
//!
//! `.jsonl` files are UTF-8, one compact JSON object per line, no blank lines. No object nests
//! deeper than 100 levels (the deepest record of the pinned v1 dump has 38).
//!
//! ## Declaration side files
//!
//! Written by `grammardump decls` (`tools/lean-grammar-dump/GD/Decls.lean`, since the W8
//! gatekeeper's fix R7), for the environment `core` (`import Lean, Lake`) and `mathlib`
//! (`import Mathlib` minus the modules of `core.modules.txt`); each pair has a marker
//! `<env>.decls.READY` with the date, the counts and the command. They are **oracle data for the
//! instruments** (the context tracker's view of the declarations, [`crate::env::ModuleDecls`]),
//! not read by a loader of this module and not embedded in `data/`:
//!
//! | file | content |
//! |---|---|
//! | `<env>.declnames.tsv` | header line `name\tmodule\tprotected\texported`, then one line per constant of every module, modules in import order, constants in the order of the module's `.olean`: `name` and `module` as `Name.toString` when that text reads back to the same name, otherwise as a JSON array of components; `protected` (`isProtected`) and `exported` (the constant is in the module's exported part, what an import without `all` loads) as `0`/`1` |
//! | `<env>.exports.jsonl` | one `{"type":"export","module":M,"alias":A,"target":T}` per entry of Lean's `aliasExtension` (the `export` command), per module in the order of its entries |
//!
//! The pinned dump: core 233,739 constants of 2,620 modules, 305 export entries; mathlib 622,273
//! constants of 9,160 modules, 402 export entries.
//!
//! ## What v2 adds to v1
//!
//! * **A format version**: [`HeaderRecord::format`], absent in v1.
//! * **Leaves that are data.** The `expr` leaves of v1 (pretty-printed Lean text, 34
//!   occurrences) are gone. The fifteen closed values become literals ([`ExprTree::Strs`],
//!   [`ExprTree::Int`], [`ExprTree::Char`]); the five that depend on a parameter are written in
//!   a small vocabulary ([`ExprTree::NameAppend`], [`ExprTree::StrAppend`],
//!   [`ExprTree::TrimAscii`], and [`ExprTree::If`] with its structured condition `on`); the
//!   seven proofs are dropped; the two superscript/subscript tables become
//!   [`ExprTree::Mapping`] leaves with [`MappingRecord`]s; the five function-valued leaves become
//!   [`ExprTree::Native`] leaves, to be matched by native code.
//! * **The whole toolchain**: `core` imports `Lean` and `Lake`, with scoped registrations
//!   ([`ParserRecord::scope`], [`ParserRecord::ns`]).
//! * **Parser-typed constants with their module** ([`ConstRecord`]).
//! * **Registered namespaces per module** ([`NamespacesRecord`]).
//! * **Registration order inside a module** ([`ParserRecord::reg_index`],
//!   [`CategoryRecord::reg_index`]).
//! * **Names that do not survive `Name.toString`** may be written as arrays of components.
//! * **Alias values** ([`AliasRecord::value`]): what Lean's alias table holds, read from the
//!   initialisers that register the aliases.
//! * **Every constant of the description compiler** has a record (`nodeWithAntiquot` too,
//!   although no built-in parser uses it); the list is [`DumpStats::descr_consts`].
//!
//! ## What a v1 reader or a v1 file cannot do (incompatible changes)
//!
//! Everything else is additive: a v2 reader reads every v1 file (the test `grammar_v1` reads the
//! whole pinned v1 dump through these types and writes it back unchanged). The exceptions:
//!
//! 1. **`expr` leaves are replaced, proofs are dropped.** A v2 file has none of the 34 `expr`
//!    leaves; the argument lists that held a proof are one shorter. A v1 file still *loads*
//!    ([`ExprTree::Expr`]), but the definitions that contain such a leaf cannot be *compiled*
//!    ([`CompileError::UnevaluatedExpr`]); a v1 reader does not know the new node kinds.
//! 2. **The condition of `if`.** v2 gives it as the tree `on`; `cond` stays as text. A v1 file
//!    has only the text; the reading rule for it is at [`ExprTree::If`].
//! 3. **The meaning of `core` and `mathlib`.** `core` grows by the Lake modules, and their
//!    records leave `mathlib.jsonl`. Counts of v1 (1,180 and 1,823 `parser` records) do not
//!    carry over, and a v1 `mathlib.jsonl` must not be combined with a v2 `core.jsonl`.
//! 4. **Array-valued names.** A v1 reader expects every name to be a string.
//! 5. **`null` and absent are the same.** v1 writes some absent values as `null` (`kind`, `ns`,
//!    `lhs_prec`, `line`, `tree`); a v2 writer may omit them, so a reader must not require the
//!    key.
//!
//! The new record kinds are in new files, so that a v1 reader of `<env>.jsonl` meets no record
//! type it does not know; per-file dumps of format 2 may contain `const` and `namespaces`
//! records.
//!
//! ## Rules for a loader
//!
//! * Environments are layered: `core`, then `mathlib`, then per-file dumps or the definitions of
//!   the file being parsed. A `def` is written once, by the first layer that reaches it.
//! * The identity of a `parser` record is (`cat`, `decl`). A constant can be registered in
//!   several categories.
//! * A `ref` or `parser` node may name a `parser` record instead of a `def` record.
//! * A tree-less `def` stub of a per-file dump does not replace a definition of a lower layer.
//! * The alias table of Lean holds **values**: an alias is compiled from
//!   [`AliasRecord::value`] (v2), never from its declaration (`colGt` is `checkColGt
//!   "checkColGt"`, `notFollowedBy` is `fun x => notFollowedBy x "element"`); an alias without a
//!   value (a v1 file) cannot be compiled.
//! * The tables of a category in the dump are those of the environment after import: only
//!   `global` registrations of imported modules are in them (scoped ones are activated by `open`;
//!   `import Mathlib` does not import every toolchain module, so a few `core` registrations are
//!   not in the Mathlib environment).
//! * The order of the tables of a category is determined by: the tier (builtin, imported,
//!   in-file, activated by `open … in`), then the position of `reg_module` in
//!   `<env>.modules.txt`, then `reg_index` (rule E25a; the computation belongs to
//!   [`crate::env`] and [`crate::module`]).

pub mod combinators;
mod compile;
mod compiler;
pub mod embedded;
pub mod filing;
mod info_algebra;
mod loader;
pub mod natives;
mod records;
mod tree;

#[cfg(test)]
mod tests;

pub use compile::{
    AliasDef, CompileError, ConstDef, ConstSource, FnValue, GrammarCompiler, ParserAlgebra, Value,
};
pub use compiler::{Compiler, CompilerParts, OwnsConst, DESCR_CONSTS};
pub use filing::{add_parser, filing, Filing};
pub use info_algebra::{InfoAlgebra, ParserSummary};
pub use loader::{Grammar, GrammarLayer, LayerKind, ParserEntry, ParserKey};
pub use natives::{
    is_record_lambda, native_function, native_info, native_spec, parser_fn_map_function, HasInfo,
    NativeFunction, NativeOrigin, NativeParam, NativeSpec, ParamKind, NATIVES, NATIVE_FUNCTIONS,
    OMITTED_PRIMITIVES, PARSER_FN_MAPS,
};
pub use records::{
    AliasRecord, CategoryRecord, ConstRecord, DefBody, DefRecord, DumpFallbacks, DumpRunError,
    DumpStats, HeaderRecord, HeaderSeconds, MappingRecord, NamespacesRecord, ParamRecord,
    ParserRecord, Record, RecordError, RootRecord, Scope, TsvTable, UncoveredKinds,
    CATEGORIES_COLUMNS, FORMAT_VERSION, OPAQUE_COLUMNS, PRIMITIVES_COLUMNS, TOKENS_COLUMNS,
};
pub use tree::{DescrTree, ExprTree, FirstTokensRecord, Tree};
