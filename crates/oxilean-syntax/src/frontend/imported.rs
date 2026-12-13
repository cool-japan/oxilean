//! **Imported parsers compiled with the importing file's alias table** (wave W11, step S4b,
//! entry 7).
//!
//! Lean files every imported parser registration as a lazy parser
//! (`ParserExtension.OLeanEntry.toEntry`, `Lean/Parser/Extension.lean`, lines 392-397):
//!
//! ```text
//! mkLazyImportedParser env opts s.aliases s.categories declName firstTokens   -- lines 370-390
//!   p := mkParserOfConstantCore env opts aliases categories declName
//!   info.firstTokens := firstTokens      (recorded by the declaring module)
//!   fn := p.fn, or  s.mkUnexpectedError "failed to load parser `declName`: <error>"
//! ```
//!
//! `s.aliases` is the parser alias table after the imported modules' initializers ran
//! (`ParserExtension.mkInitial`, lines 400-406): the aliases in force in the importing file
//! ([`super::alias::AliasesInForce`]), not every alias of every module. A `syntax` command that
//! names an imported description compiles it with the same table (`compileParserDescr` reads
//! `parserAliasesRef`).
//!
//! The port compiles the registrations and constants of a [`super::layered::ModuleSource`] once,
//! with every alias of its summaries (the shared [`crate::engine::core_env::CoreParsers`]).
//! That is the file's table except for the **differing** aliases: those a summary registers
//! whose resolution in the file is another (not in force, or another module's entry)
//! ([`AliasesInForce::differing`]). [`ImportedCompile`] exists only when some alias differs; it
//! decides per constant whether its compilation reaches a differing alias (through the
//! description tree, the constants it refers to and the values of the aliases it names) and
//! compiles exactly those with the file's table. When that fails, the parser keeps the shared
//! compilation's information (its first tokens: what the declaring module recorded, as Lean's
//! olean entry does) and fails at its use with Lean's message.

use super::alias::AliasesInForce;
use super::state::{FileCompiler, FileSource};
use crate::command::pdef::visit_expr;
use crate::engine::quotation::registration_parser;
use crate::engine::EngineAlgebra;
use crate::env::EntrySpec;
use crate::grammar::{
    Compiler, ConstDef, ConstSource, DescrTree, ExprTree, Grammar, GrammarCompiler, Tree,
};
use crate::name::Name;
use crate::parser::{Parser, ParserConst, ParserConstError, ParserContext, ParserState};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// The compiler of imported parsers whose compilation reaches an alias that differs in the file
/// (see the [module documentation](self)).
pub(crate) struct ImportedCompile {
    grammar: Arc<Grammar>,
    compiler: FileCompiler,
    differing: HashSet<Name>,
    memo: Mutex<HashMap<Name, bool>>,
}

impl std::fmt::Debug for ImportedCompile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ImportedCompile")
            .field("differing", &self.differing)
            .finish_non_exhaustive()
    }
}

/// The parser Lean's `mkLazyImportedParser` gives when the constant does not compile: the
/// information of `shared`, a function that fails with "failed to load parser `decl`: …".
fn failed_lazy_parser(shared: Parser, decl: &Name, error: &str) -> Parser {
    let msg = format!("failed to load parser `{decl}`: {error}");
    Parser::new(
        shared.info,
        Arc::new(move |_c: &ParserContext, s: &mut ParserState| {
            s.mk_unexpected_error(&msg, Vec::new(), true);
        }),
    )
}

impl ImportedCompile {
    /// The compiler for a file with the alias table `aliases` over `grammar` (the source's
    /// grammar); `None` when no alias of the table differs from the shared compilation.
    pub(crate) fn new(grammar: &Arc<Grammar>, aliases: &Arc<AliasesInForce>) -> Option<Self> {
        let differing = aliases.differing(&**grammar);
        if differing.is_empty() {
            return None;
        }
        let source = FileSource::imported_only(grammar.clone(), aliases.clone());
        Some(ImportedCompile {
            grammar: grammar.clone(),
            compiler: Compiler::new(EngineAlgebra, source),
            differing,
            memo: Mutex::new(HashMap::new()),
        })
    }

    /// Whether compiling the constant `name` reaches a differing alias.
    pub(crate) fn touches(&self, name: &Name) -> bool {
        let mut memo = self.memo.lock().unwrap_or_else(|p| p.into_inner());
        self.const_touches(name, &mut memo)
    }

    fn const_touches(&self, name: &Name, memo: &mut HashMap<Name, bool>) -> bool {
        if let Some(b) = memo.get(name) {
            return *b;
        }
        // A cycle reaches nothing new through itself.
        memo.insert(name.clone(), false);
        let b = match self.grammar.const_def(name) {
            Some(ConstDef::Descr { tree, .. }) => self.descr_touches(&tree, memo),
            Some(ConstDef::Expr { body, .. }) => self.expr_touches(&body, memo),
            _ => false,
        };
        memo.insert(name.clone(), b);
        b
    }

    fn alias_touches(&self, alias: &Name, memo: &mut HashMap<Name, bool>) -> bool {
        if self.differing.contains(alias) {
            return true;
        }
        match self.grammar.alias(alias).and_then(|a| a.value) {
            Some(value) => self.expr_touches(&value, memo),
            None => false,
        }
    }

    fn descr_touches(&self, tree: &DescrTree, memo: &mut HashMap<Name, bool>) -> bool {
        match tree {
            DescrTree::Const { alias } => self.alias_touches(alias, memo),
            DescrTree::Unary { alias, p } => {
                self.alias_touches(alias, memo) || self.descr_touches(p, memo)
            }
            DescrTree::Binary { alias, p, q } => {
                self.alias_touches(alias, memo)
                    || self.descr_touches(p, memo)
                    || self.descr_touches(q, memo)
            }
            DescrTree::Node { p, .. }
            | DescrTree::TrailingNode { p, .. }
            | DescrTree::NodeWithAntiquot { p, .. } => self.descr_touches(p, memo),
            DescrTree::SepBy { p, psep, .. } | DescrTree::SepBy1 { p, psep, .. } => {
                self.descr_touches(p, memo) || self.descr_touches(psep, memo)
            }
            DescrTree::Parser { decl } | DescrTree::Ref { decl } => self.const_touches(decl, memo),
            DescrTree::Symbol { .. }
            | DescrTree::NonReservedSymbol { .. }
            | DescrTree::UnicodeSymbol { .. }
            | DescrTree::Cat { .. } => false,
        }
    }

    fn expr_touches(&self, tree: &ExprTree, memo: &mut HashMap<Name, bool>) -> bool {
        let mut names = Vec::new();
        visit_expr(tree, &mut |t| match t {
            ExprTree::Call { name, .. } | ExprTree::Ref { name } => names.push(name.clone()),
            _ => {}
        });
        names.iter().any(|n| self.const_touches(n, memo))
    }

    fn tree_touches(&self, tree: &Tree) -> bool {
        let mut memo = self.memo.lock().unwrap_or_else(|p| p.into_inner());
        match tree {
            Tree::Descr(d) => self.descr_touches(d, &mut memo),
            Tree::Expr(e) => self.expr_touches(e, &mut memo),
        }
    }

    /// The parser of the imported registration `spec` in the file: `shared` (the source's
    /// compilation) unless its compilation reaches a differing alias; then the compilation with
    /// the file's table, or Lean's failing lazy parser.
    pub(crate) fn entry_parser(
        &self,
        spec: &EntrySpec,
        shared: &dyn Fn() -> Result<Parser, ParserConstError>,
    ) -> Result<Parser, ParserConstError> {
        let Some(entry) = self.grammar.parser(&spec.cat, &spec.decl) else {
            return shared();
        };
        if !self.tree_touches(&entry.tree) {
            return shared();
        }
        match self.compiler.compile_tree(&entry.tree) {
            Ok(p) => Ok(registration_parser(entry, p)),
            Err(e) => shared().map(|p| failed_lazy_parser(p, &spec.decl, &e.to_string())),
        }
    }

    /// The parser of the imported constant `decl` (`mkParserOfConstant` with the file's table):
    /// `None` when its compilation reaches no differing alias (the shared one is the file's).
    pub(crate) fn parser_of_const(
        &self,
        decl: &Name,
    ) -> Option<Result<ParserConst, ParserConstError>> {
        if !self.touches(decl) {
            return None;
        }
        Some(
            self.compiler
                .parser_of_const(decl)
                .map(|(leading, parser)| ParserConst { leading, parser })
                .map_err(|e| ParserConstError::Failed {
                    decl_name: decl.clone(),
                    message: e.to_string(),
                }),
        )
    }
}
