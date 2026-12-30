//! **The toolchain grammar shipped with the crate**: the files of `data/` (the `core` dump of
//! format 2: `import Lean, Lake`, see `data/MANIFEST`), compiled into the library byte for byte
//! with `include_str!`, so that a program (also on `wasm32`) gets the grammar of the pinned
//! toolchain without file access.
//!
//! [`core_layer`] reads them through the same loader as a dump on disk ([`GrammarLayer`]);
//! [`core_grammar`] puts that layer into a [`Grammar`]; [`builtin_tokens`] is the token table
//! the module header is parsed with. The texts themselves are [`FILES`] (and the constants
//! named there), for a reader that wants the side files too (module order, namespaces,
//! tokens).
//!
//! ```
//! use oxilean_syntax::grammar::{embedded, Compiler, InfoAlgebra};
//! use oxilean_syntax::name::Name;
//! use std::sync::Arc;
//!
//! let grammar = Arc::new(embedded::core_grammar().expect("the shipped data loads"));
//! let term = Name::dotted("term");
//! let app = grammar
//!     .parser(&term, &Name::dotted("Lean.Parser.Term.app"))
//!     .expect("a parser record");
//! let compiler = Compiler::new(InfoAlgebra, grammar.clone());
//! let info = compiler.compile_tree(&app.tree).expect("compiles");
//! assert!(info.kinds().contains(&Name::dotted("Lean.Parser.Term.app")));
//! ```

use super::{Grammar, GrammarLayer, LayerKind, RecordError};

/// `data/MANIFEST`: provenance, record counts and checksums of the shipped files.
pub const MANIFEST: &str = include_str!("../../data/MANIFEST");
/// `data/core.jsonl`: header, categories, root, parser and `def` records.
pub const CORE_JSONL: &str = include_str!("../../data/core.jsonl");
/// `data/core.aliases.jsonl`: the alias records with their values.
pub const CORE_ALIASES: &str = include_str!("../../data/core.aliases.jsonl");
/// `data/core.consts.jsonl`: every parser-typed constant with its module.
pub const CORE_CONSTS: &str = include_str!("../../data/core.consts.jsonl");
/// `data/core.mappings.jsonl`: character mappings (none in the toolchain).
pub const CORE_MAPPINGS: &str = include_str!("../../data/core.mappings.jsonl");
/// `data/core.namespaces.jsonl`: the registered namespaces per module.
pub const CORE_NAMESPACES: &str = include_str!("../../data/core.namespaces.jsonl");
/// `data/core.modules.txt`: the modules in import order.
pub const CORE_MODULES: &str = include_str!("../../data/core.modules.txt");
/// `data/core.tokens.txt`: the token table after import, sorted.
pub const CORE_TOKENS: &str = include_str!("../../data/core.tokens.txt");
/// `data/core.tokens.tsv`: the tokens with the module that adds each.
pub const CORE_TOKENS_TSV: &str = include_str!("../../data/core.tokens.tsv");
/// `data/core.defs.txt`: the names of the `def` records.
pub const CORE_DEFS: &str = include_str!("../../data/core.defs.txt");
/// `data/core.builtin-tokens.txt`: the token table `Lean.Parser.parseHeader` starts from
/// (`getTokenTable (← mkEmptyEnvironment)`, the builtin token table), sorted, one per line;
/// dumped by `tools/lean-grammar-dump` (`grammardump builtintokens`).
pub const CORE_BUILTIN_TOKENS: &str = include_str!("../../data/core.builtin-tokens.txt");

/// `data/core.signatures.jsonl`: the parameters of every `Parser`/`TrailingParser`-valued
/// constant (binder, parser or proof, printed type, the `optParam` default walked as a tree, the
/// `autoParam` tactic) and the value of every scalar definition (`Nat`, `String`, `Name`,
/// `Bool`); dumped by `tools/lean-grammar-dump` (`grammardump signatures`). What the evaluator
/// of parser-typed definitions ([`crate::command`], task 4.5) fills omitted arguments from.
pub const CORE_SIGNATURES: &str = include_str!("../../data/core.signatures.jsonl");

/// `data/core.imports.jsonl`: the imports every toolchain module's `.olean` header records
/// (`ModuleData.imports` with the flags `all`, `exported`, `meta`, and `isModule`), one record per
/// module: the 2,620 modules of `import Lean, Lake` in their order, then the 37 other `.olean`
/// files of the toolchain sorted by name; dumped by `tools/lean-grammar-dump`
/// (`grammardump imports`). Read by [`crate::frontend::imports`].
pub const CORE_IMPORTS: &str = include_str!("../../data/core.imports.jsonl");

/// `data/core.decls.txt`: every constant of every toolchain module with its `protected` and
/// `exported` flags and the `export` aliases, front-coded ([`crate::frontend::decls`]), from the
/// grammar dump's `core.declnames.tsv` and `core.exports.jsonl` (`grammardump decls`).
pub const CORE_DECLS: &str = include_str!("../../data/core.decls.txt");

/// `data/core.meta-unmarked.txt`: the parser-typed constants of the toolchain that are not
/// `isMarkedMeta` (one name per line, sorted), from `tools/lean-grammar-dump/meta_unmarked.lean`.
/// Read by [`crate::frontend::meta_marks`] (`getIRPhases` of an imported parser in a `module`
/// file).
pub const CORE_META_UNMARKED: &str = include_str!("../../data/core.meta-unmarked.txt");

/// `data/core.cmdkinds.jsonl`: every command kind of the toolchain with the macros and
/// elaborators `elabCommand` finds for it (the global entries of `macroAttribute` and
/// `commandElabAttribute`, newest first, with their modules), from `tools/lean-grammar-dump`
/// (`grammardump cmdkinds`). Read by the crate-private module `frontend::cmdkinds` (class 1 of the driver's
/// no-handler rule).
pub const CORE_CMDKINDS: &str = include_str!("../../data/core.cmdkinds.jsonl");

/// `data/core.classes.jsonl`: every type class of the toolchain with its out- and
/// semi-out-parameters, every instance (global and scoped) with its priority, the heads of its
/// conclusion's arguments and the premises of its stored synthesis order, the default instances,
/// and the reducible type formers that may unfold to a class, from `tools/lean-grammar-dump`
/// (`grammardump classes`, the format in `GD/Classes.lean`). Read by the crate-private module
/// `frontend::classes` (step S4p: the harmless-instance rule of the plain elaboration context).
pub const CORE_CLASSES: &str = include_str!("../../data/core.classes.jsonl");

/// `data/core.structures.jsonl`: every structure of the toolchain (`isStructure`) with its direct
/// fields, its subobject fields, its parents and its flattened fields, as Lean's structure
/// extension records them, from `tools/lean-grammar-dump` (`grammardump structures`, the format
/// in `GD/Structures.lean`). Read by [`crate::env::structures`] (step S4v: the exact rule (g) of
/// [`crate::env::generated`], `checkIfShadowingStructureField`).
pub const CORE_STRUCTURES: &str = include_str!("../../data/core.structures.jsonl");

/// `data/core.syntax-coercions.tsv`: every global instance of `Coe` and its kin between two types
/// of quoted syntax, with what it makes of the syntax, the module that declares it and the modules
/// of the constants it calls; and the constants that stand between a coercion and its instance, with
/// their modules; from `tools/lean-grammar-dump/syntax_coercions.lean`. Read by the
/// crate-private module `command::coercions` (step S4w, part B, entry S4w-90: the types of a
/// macro's antiquotations).
pub const CORE_SYNTAX_COERCIONS: &str = include_str!("../../data/core.syntax-coercions.tsv");

/// `data/doors.tsv`: the door table of the user-code rule (W11 user-code decision D1.3, step
/// S4i): the toolchain syntax kinds whose elaborator or macro evaluates code taken from the
/// command (`kind K C site`, one with the test `optconfig-native`), one row per toolchain
/// attribute (`attr A R site`, `R undecided`, `R-if-simproc`, or `N how`: whether applying it
/// makes Lean evaluate the tagged constant), the function fields of the toolchain's
/// registration functions with the times Lean runs them (`reg F field times`) and the
/// evaluation sites a declaration form feeds (`site root R by times`); computed from the
/// compiled IR of the toolchain by `tools/lean-grammar-dump` (`grammardump doors`) with the
/// hand files of `tools/lean-grammar-dump/doors/`. PROVISIONAL: the premises it rests on are
/// listed in the crate's README; a later round of the door table replaces it.
pub const DOORS: &str = include_str!("../../data/doors.tsv");

/// Every shipped file: (name in `data/`, text), in the order of the checksums of
/// [`MANIFEST`].
pub const FILES: [(&str, &str); 19] = [
    ("core.aliases.jsonl", CORE_ALIASES),
    ("core.builtin-tokens.txt", CORE_BUILTIN_TOKENS),
    ("core.classes.jsonl", CORE_CLASSES),
    ("core.cmdkinds.jsonl", CORE_CMDKINDS),
    ("core.consts.jsonl", CORE_CONSTS),
    ("core.decls.txt", CORE_DECLS),
    ("core.defs.txt", CORE_DEFS),
    ("core.imports.jsonl", CORE_IMPORTS),
    ("core.jsonl", CORE_JSONL),
    ("core.mappings.jsonl", CORE_MAPPINGS),
    ("core.meta-unmarked.txt", CORE_META_UNMARKED),
    ("core.modules.txt", CORE_MODULES),
    ("core.namespaces.jsonl", CORE_NAMESPACES),
    ("core.signatures.jsonl", CORE_SIGNATURES),
    ("core.structures.jsonl", CORE_STRUCTURES),
    ("core.syntax-coercions.tsv", CORE_SYNTAX_COERCIONS),
    ("core.tokens.tsv", CORE_TOKENS_TSV),
    ("core.tokens.txt", CORE_TOKENS),
    ("doors.tsv", DOORS),
];

/// The toolchain layer: `core.jsonl` with its side files `core.aliases.jsonl`,
/// `core.consts.jsonl` and `core.mappings.jsonl`, loaded as [`LayerKind::Core`]. The stored
/// information fields of the parser records (first tokens, filing, tokens) are loaded as they
/// are; the compiler does not read them.
pub fn core_layer() -> Result<GrammarLayer, RecordError> {
    let mut layer = GrammarLayer::parse(LayerKind::Core, CORE_JSONL)?;
    for side in [CORE_ALIASES, CORE_CONSTS, CORE_MAPPINGS] {
        layer.add_text(side)?;
    }
    Ok(layer)
}

/// A [`Grammar`] holding the toolchain layer ([`core_layer`]) only.
pub fn core_grammar() -> Result<Grammar, RecordError> {
    let mut grammar = Grammar::new();
    grammar.push(core_layer()?);
    Ok(grammar)
}

/// The **builtin token table** of the toolchain, the table `Lean.Parser.parseHeader`
/// (`Lean/Parser/Module.lean`) starts from: `getTokenTable (← mkEmptyEnvironment)`, whose
/// parser extension state is `ParserExtension.mkInitial`'s, i.e. `builtinTokenTable` (the tokens
/// of the parsers registered by Lean's own initialisation). `parseHeader` extends it by the
/// header's tokens (`Module.updateTokens`). Read from [`CORE_BUILTIN_TOKENS`], the table dumped
/// from the toolchain (W9 instrument 2, K4; before, the tokens `core.tokens.tsv` attributes to
/// `builtin` were taken for it: the same 242 tokens, `tests/grammar_embedded.rs`).
pub fn builtin_tokens() -> crate::token::TokenTable {
    let mut table = crate::token::TokenTable::new();
    for token in CORE_BUILTIN_TOKENS.lines() {
        table.insert(token);
    }
    table
}
