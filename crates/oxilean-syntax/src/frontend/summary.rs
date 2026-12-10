//! **Module summaries** (task 5.3, design W11 M4): what a module gives the files that import it,
//! by Lean's export rules, in a form that can be written to a file and read back.
//!
//! What Lean exports of a module, and so what a [`ModuleSummary`] holds:
//!
//! * the parser extension's **new entries** in registration order, global and scoped, never the
//!   local ones (`Lean/ScopedEnvExtension.lean:120-153`: `addEntryFn` puts global and scoped
//!   entries into `newEntries`; `addLocalEntry`, lines 262-290, changes the state stack only;
//!   `exportEntriesFn`, lines 155-170, exports `newEntries` at every `.olean` level because the
//!   parser extension sets no `exportEntry?`, `Lean/Parser/Extension.lean:409-415`): the
//!   categories ([`SummaryCategory`]) and the parser registrations ([`SummaryParser`], with the
//!   tree the importer compiles);
//! * the parser-typed constants the module declares ([`SummaryConst`]) with the definitions of
//!   the walked ones (`def` records: what `mkParserOfConstant` evaluates) and the character
//!   mappings they read;
//! * the parser aliases its initializers register ([`SummaryAlias`]; in force in an importer by
//!   the initializer rule of `Lean/Compiler/InitAttr.lean:192-233`, step S4);
//! * the namespaces it adds (`namespacesExt`, `Lean/Namespace.lean:23-58`);
//! * its declarations with their `protected` and `exported` flags ([`SummaryDecl`]) and its
//!   `export` aliases ([`SummaryExport`]);
//! * its own header: whether it is a `module`, and its imports (the edges of the module graph).
//!
//! A summary says whether its producer followed the whole module ([`SummaryStatus`]). Two
//! producers exist: the shipped toolchain records ([`super::toolchain::Toolchain`], every
//! toolchain module) and, in the tests, the grammar dump's records of Mathlib grouped by module.
//! Summaries computed from a module's source are step S4 of the design.
//!
//! The serialized form is JSON ([`ModuleSummary::to_json`], [`ModuleSummary::from_json`]); a
//! reader refuses a summary of another format version.
//!
//! ```
//! use oxilean_syntax::frontend::summary::{ModuleSummary, SummaryImport};
//! use oxilean_syntax::name::Name;
//!
//! let mut summary = ModuleSummary::new(Name::dotted("My.Notation"), false);
//! summary.imports.push(SummaryImport::plain(Name::dotted("Init")));
//! summary.namespaces.push(Name::dotted("My"));
//! let text = summary.to_json().expect("a summary serializes");
//! assert_eq!(ModuleSummary::from_json(&text), Ok(summary));
//! ```

use crate::grammar::{AliasRecord, DefRecord, MappingRecord, Scope, Tree};
use crate::module::Import;
use crate::name::Name;
use crate::parser::{LeadingIdentBehavior, Prec, Prio};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The format version of [`ModuleSummary`]; changed with any change of the summary types.
pub const SUMMARY_FORMAT: u32 = 1;

/// One import of a module's header (`Lean.Import`), as the module graph keeps it.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SummaryImport {
    /// The imported module.
    pub module: Name,
    /// `importAll` (`import all M`).
    #[serde(default)]
    pub all: bool,
    /// `isExported` (`public import M`, or any import of a file that is not a `module`).
    pub exported: bool,
    /// `isMeta` (`meta import M`).
    #[serde(default)]
    pub meta: bool,
}

impl SummaryImport {
    /// An import with Lean's defaults (`importAll := false`, `isExported := true`, `isMeta :=
    /// false`).
    pub fn plain(module: Name) -> SummaryImport {
        SummaryImport {
            module,
            all: false,
            exported: true,
            meta: false,
        }
    }

    /// The import as the module order reads it.
    pub fn to_import(&self) -> Import {
        Import {
            module: self.module.clone(),
            import_all: self.all,
            is_exported: self.exported,
            is_meta: self.meta,
        }
    }
}

impl From<&Import> for SummaryImport {
    fn from(i: &Import) -> SummaryImport {
        SummaryImport {
            module: i.module.clone(),
            all: i.import_all,
            exported: i.is_exported,
            meta: i.is_meta,
        }
    }
}

/// A category the module declares (`declare_syntax_cat`, `registerParserCategory`: a global
/// entry of the parser extension).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryCategory {
    /// The category.
    pub name: Name,
    /// Its declaration (`Lean.Parser.Category.<name>`).
    pub decl: Name,
    /// Its leading identifier behaviour.
    pub behavior: LeadingIdentBehavior,
    /// Its position among the module's entries, when the producer knows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reg_index: Option<u32>,
}

/// Where a registration is in force (Lean's `AttributeKind` of an exported entry: a local entry
/// is never exported).
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "kind", content = "ns")]
pub enum SummaryScope {
    /// In force wherever the module is loaded.
    Global,
    /// In force while the namespace is open.
    Scoped(Name),
}

/// A parser registration of the module (an exported entry of the parser extension): the
/// registration and the tree the importer compiles.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryParser {
    /// The category.
    pub cat: Name,
    /// The declaration registered.
    pub decl: Name,
    /// The node kind at the top of the tree, when there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<Name>,
    /// Leading (`true`) or trailing.
    pub leading: bool,
    /// The precedence of the node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prec: Option<Prec>,
    /// The precedence of the left operand of a trailing parser.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lhs_prec: Option<Prec>,
    /// The priority of the registration.
    pub prio: Prio,
    /// How it was registered: `descr` (a description) or `parser` (a parser-typed constant
    /// registered by a parser attribute). Builtin registrations are never in a summary: Lean's
    /// own initialisation registers them in every file.
    pub origin: String,
    /// Global or scoped.
    pub scope: SummaryScope,
    /// Its position among the module's entries (the order of registration).
    pub reg_index: u32,
    /// The module of the declaration (it may differ from the registering module).
    pub decl_module: Name,
    /// The source file of the declaration, when known (empty otherwise).
    #[serde(default)]
    pub file: String,
    /// The first line of the declaration, when known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    /// Every definition and primitive the tree mentions.
    #[serde(default)]
    pub refs: Vec<Name>,
    /// `descr` or `expr`: the form of the tree.
    pub tree_form: String,
    /// The tree.
    pub tree: Tree,
}

/// A parser-typed constant the module declares (`Parser`, `TrailingParser`, `ParserDescr`,
/// `TrailingParserDescr`): what `syntax` and `ParserDescr.parser` resolve a name to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryConst {
    /// The constant (a private name in its `_private.` form).
    pub name: Name,
    /// The head of its type.
    pub ty: Name,
}

/// A parser alias the module's initializers register (`register_parser_alias`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SummaryAlias {
    /// The alias as the grammar dump records it.
    #[serde(flatten)]
    pub record: AliasRecord,
    /// Whether the `initialize` that registers it is `meta` (written in a `meta section` or as
    /// `meta initialize`); `None` when the producer does not know (the grammar dump's records do
    /// not say). Step S4 decides with it whether the alias is in force in an importer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta_initializer: Option<bool>,
}

/// A declaration of the module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryDecl {
    /// The full name (a private name in its `_private.` form).
    pub name: Name,
    /// `protected`.
    #[serde(default)]
    pub protected: bool,
    /// In the module's exported part (what a `module` importer sees without `import all`).
    pub exported: bool,
}

/// An `export` alias of the module (`aliasExtension` entry): `alias ↦ target`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryExport {
    /// The alias.
    pub alias: Name,
    /// The declaration it stands for.
    pub target: Name,
}

/// Whether the producer followed the whole module.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase", tag = "status")]
pub enum SummaryStatus {
    /// Everything the module exports is in the summary.
    #[default]
    Complete,
    /// The producer reached a command whose effect it cannot know: what follows it is missing
    /// or not known to be Lean's.
    Partial {
        /// The index of that command (0-based, header excluded).
        command_index: usize,
        /// Why, in words (the named cause of [`super::StateGapCause`]).
        cause: String,
    },
}

/// **What a module gives its importers** (see the [module documentation](self)).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModuleSummary {
    /// [`SUMMARY_FORMAT`].
    pub format: u32,
    /// The module.
    pub module: Name,
    /// Its header says `module`.
    pub is_module: bool,
    /// Its imports as `HeaderSyntax.imports` gives them (`Init` included unless it is a
    /// `prelude` module).
    pub imports: Vec<SummaryImport>,
    /// Its declared categories, in registration order.
    #[serde(default)]
    pub categories: Vec<SummaryCategory>,
    /// Its global and scoped parser registrations, in registration order.
    #[serde(default)]
    pub parsers: Vec<SummaryParser>,
    /// Its parser-typed constants.
    #[serde(default)]
    pub consts: Vec<SummaryConst>,
    /// The definitions of its parser-typed constants (`def` records: descriptions, walked bodies,
    /// opaque ones).
    #[serde(default)]
    pub defs: Vec<DefRecord>,
    /// Its character mappings (`mapping` records).
    #[serde(default)]
    pub mappings: Vec<MappingRecord>,
    /// The parser aliases it registers.
    #[serde(default)]
    pub aliases: Vec<SummaryAlias>,
    /// The namespaces it adds.
    #[serde(default)]
    pub namespaces: Vec<Name>,
    /// Its declarations.
    #[serde(default)]
    pub decls: Vec<SummaryDecl>,
    /// Its `export` aliases.
    #[serde(default)]
    pub exports: Vec<SummaryExport>,
    /// Whether the producer followed the whole module.
    #[serde(default)]
    pub status: SummaryStatus,
}

/// Why a serialized summary does not read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SummaryError {
    /// The text is not a summary.
    Json(String),
    /// The summary is of another format version.
    Format {
        /// The version the text carries.
        found: u32,
        /// [`SUMMARY_FORMAT`].
        expected: u32,
    },
}

impl fmt::Display for SummaryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SummaryError::Json(e) => write!(f, "summary: {e}"),
            SummaryError::Format { found, expected } => {
                write!(f, "summary format {found}, this reader reads {expected}")
            }
        }
    }
}

impl std::error::Error for SummaryError {}

/// The format field alone, read before the rest.
#[derive(Deserialize)]
struct FormatOnly {
    format: u32,
}

impl ModuleSummary {
    /// The summary of a module that exports nothing yet.
    pub fn new(module: Name, is_module: bool) -> ModuleSummary {
        ModuleSummary {
            format: SUMMARY_FORMAT,
            module,
            is_module,
            imports: Vec::new(),
            categories: Vec::new(),
            parsers: Vec::new(),
            consts: Vec::new(),
            defs: Vec::new(),
            mappings: Vec::new(),
            aliases: Vec::new(),
            namespaces: Vec::new(),
            decls: Vec::new(),
            exports: Vec::new(),
            status: SummaryStatus::Complete,
        }
    }

    /// The imports as the module order reads them.
    pub fn import_list(&self) -> Vec<Import> {
        self.imports.iter().map(SummaryImport::to_import).collect()
    }

    /// The serialized form (one JSON object).
    pub fn to_json(&self) -> Result<String, SummaryError> {
        serde_json::to_string(self).map_err(|e| SummaryError::Json(e.to_string()))
    }

    /// Reads a summary written by [`ModuleSummary::to_json`]; a summary of another format version
    /// is refused.
    pub fn from_json(text: &str) -> Result<ModuleSummary, SummaryError> {
        let format: FormatOnly =
            serde_json::from_str(text).map_err(|e| SummaryError::Json(e.to_string()))?;
        if format.format != SUMMARY_FORMAT {
            return Err(SummaryError::Format {
                found: format.format,
                expected: SUMMARY_FORMAT,
            });
        }
        serde_json::from_str(text).map_err(|e| SummaryError::Json(e.to_string()))
    }

    /// The records of the summary as lines of the grammar dump (`parser`, `def`, `const`,
    /// `alias`, `mapping` and `category` records), for a [`crate::grammar::GrammarLayer`] that
    /// compiles its parsers. The counts of a `category` record (`kinds`, table sizes) are the
    /// dump's statistics, which no reader of a layer uses: they are written as 0.
    pub fn layer_lines(&self) -> Result<String, SummaryError> {
        let mut out = String::new();
        let mut push = |value: serde_json::Value| -> Result<(), SummaryError> {
            let line =
                serde_json::to_string(&value).map_err(|e| SummaryError::Json(e.to_string()))?;
            out.push_str(&line);
            out.push('\n');
            Ok(())
        };
        let tagged = |kind: &str, value: serde_json::Value| -> serde_json::Value {
            let mut value = value;
            if let serde_json::Value::Object(map) = &mut value {
                map.insert("type".to_owned(), serde_json::Value::from(kind));
            }
            value
        };
        for c in &self.categories {
            push(serde_json::json!({
                "type": "category",
                "name": c.name,
                "behavior": c.behavior,
                "origin": "declared",
                "decl": c.decl,
                "module": self.module,
                "scope": Scope::Global,
                "new_here": true,
                "kinds": 0,
                "leading_table_entries": 0,
                "leading_any": 0,
                "trailing_table_entries": 0,
                "trailing_any": 0,
            }))?;
        }
        for p in &self.parsers {
            let (scope, ns) = match &p.scope {
                SummaryScope::Global => (Scope::Global, None),
                SummaryScope::Scoped(ns) => (Scope::Scoped, Some(ns)),
            };
            push(serde_json::json!({
                "type": "parser",
                "cat": p.cat,
                "decl": p.decl,
                "kind": p.kind,
                "leading": p.leading,
                "prec": p.prec,
                "lhs_prec": p.lhs_prec,
                "prio": p.prio,
                "origin": p.origin,
                "scope": scope,
                "ns": ns,
                "reg_module": self.module,
                "reg_index": p.reg_index,
                "module": p.decl_module,
                "file": p.file,
                "line": p.line,
                "refs": p.refs,
                "tree_form": p.tree_form,
                "tree": to_value(&p.tree)?,
            }))?;
        }
        for d in &self.defs {
            push(tagged("def", to_value(d)?))?;
        }
        for c in &self.consts {
            push(serde_json::json!({
                "type": "const",
                "name": c.name,
                "module": self.module,
                "ty": c.ty,
            }))?;
        }
        for a in &self.aliases {
            push(tagged("alias", to_value(&a.record)?))?;
        }
        for m in &self.mappings {
            push(tagged("mapping", to_value(m)?))?;
        }
        Ok(out)
    }
}

/// A record as a JSON value.
fn to_value<T: Serialize>(record: &T) -> Result<serde_json::Value, SummaryError> {
    serde_json::to_value(record).map_err(|e| SummaryError::Json(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::grammar::{DescrTree, GrammarLayer, LayerKind};

    fn notation_summary() -> ModuleSummary {
        let mut s = ModuleSummary::new(Name::dotted("My.Notation"), true);
        s.imports.push(SummaryImport::plain(Name::dotted("Init")));
        s.categories.push(SummaryCategory {
            name: Name::dotted("myCat"),
            decl: Name::dotted("Lean.Parser.Category.myCat"),
            behavior: LeadingIdentBehavior::Default,
            reg_index: Some(0),
        });
        s.parsers.push(SummaryParser {
            cat: Name::dotted("term"),
            decl: Name::dotted("My.termW11tok"),
            kind: Some(Name::dotted("My.termW11tok")),
            leading: true,
            prec: Some(1024),
            lhs_prec: None,
            prio: 1000,
            origin: "descr".to_owned(),
            scope: SummaryScope::Scoped(Name::dotted("My")),
            reg_index: 1,
            decl_module: Name::dotted("My.Notation"),
            file: String::new(),
            line: None,
            refs: Vec::new(),
            tree_form: "descr".to_owned(),
            tree: Tree::Descr(DescrTree::Symbol {
                val: "w11tok".to_owned(),
            }),
        });
        s.consts.push(SummaryConst {
            name: Name::dotted("My.termW11tok"),
            ty: Name::dotted("Lean.ParserDescr"),
        });
        s.decls.push(SummaryDecl {
            name: Name::dotted("My.termW11tok"),
            protected: false,
            exported: true,
        });
        s.exports.push(SummaryExport {
            alias: Name::dotted("w11"),
            target: Name::dotted("My.termW11tok"),
        });
        s.status = SummaryStatus::Partial {
            command_index: 3,
            cause: "a cause".to_owned(),
        };
        s
    }

    #[test]
    fn a_summary_reads_back_equal() {
        let s = notation_summary();
        let text = s.to_json().expect("serializes");
        assert_eq!(ModuleSummary::from_json(&text), Ok(s));
    }

    #[test]
    fn another_format_is_refused() {
        let mut s = notation_summary();
        s.format = SUMMARY_FORMAT + 1;
        let text = s.to_json().expect("serializes");
        assert_eq!(
            ModuleSummary::from_json(&text),
            Err(SummaryError::Format {
                found: SUMMARY_FORMAT + 1,
                expected: SUMMARY_FORMAT
            })
        );
        assert!(matches!(
            ModuleSummary::from_json("{}"),
            Err(SummaryError::Json(_))
        ));
    }

    #[test]
    fn layer_lines_load_as_a_grammar_layer() {
        let s = notation_summary();
        let text = s.layer_lines().expect("lines");
        let layer = GrammarLayer::parse(LayerKind::Mathlib, &text).expect("the lines load");
        let entry = layer
            .parser(&Name::dotted("term"), &Name::dotted("My.termW11tok"))
            .expect("the parser record");
        assert_eq!(entry.reg_module, Name::dotted("My.Notation"));
        assert_eq!(entry.ns, Some(Name::dotted("My")));
        assert_eq!(entry.reg_index, Some(1));
        assert_eq!(layer.categories().count(), 1);
        assert_eq!(layer.consts().count(), 1);
    }
}
