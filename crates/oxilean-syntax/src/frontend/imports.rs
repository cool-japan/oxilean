//! **Imports**: the header of a file read as Lean reads it, and the import edges of the toolchain's
//! modules.
//!
//! * [`HeaderSyntax`]: `HeaderSyntax.isModule` and `HeaderSyntax.imports`
//!   (`Lean/Elab/Import.lean:26-41`) over the tree of `Lean.Parser.Module.header`, the tree
//!   [`crate::api::CommandParser::parse_header`] gives.
//! * [`ToolchainGraph`]: the imports every toolchain module's `.olean` header records
//!   (`data/core.imports.jsonl`, [`crate::grammar::embedded::CORE_IMPORTS`]), an
//!   [`ImportGraph`] for [`crate::module::import_modules`].
//!
//! ```
//! use oxilean_syntax::frontend::imports::ToolchainGraph;
//! use oxilean_syntax::module::ImportGraph;
//! use oxilean_syntax::name::Name;
//!
//! let graph = ToolchainGraph::shipped().expect("the shipped edges read");
//! assert_eq!(graph.len(), 2_657);
//! let imports = graph.imports_of(&Name::dotted("Init.Coe")).expect("a toolchain module");
//! assert_eq!(imports[0].module, Name::dotted("Init.Prelude"));
//! assert!(graph.is_module(&Name::dotted("Init.Coe")) == Some(true));
//! ```

use super::FrontendError;
use crate::grammar::embedded;
use crate::module::{header_imports, Import, ImportGraph, ImportLine};
use crate::name::Name;
use crate::syntax::Syntax;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::Arc;

/// What the header of a file says: `HeaderSyntax.isModule`, the `prelude` keyword, and its
/// `import` lines with their keywords.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HeaderSyntax {
    /// `module` was written (`HeaderSyntax.isModule`: `!header.raw[0].isNone`).
    pub is_module: bool,
    /// `prelude` was written.
    pub is_prelude: bool,
    /// The `import` lines in order.
    pub lines: Vec<ImportLine>,
}

impl HeaderSyntax {
    /// Reads the tree of `Lean.Parser.Module.header`
    /// (`optional moduleTk >> optional prelude >> many import`, `Lean/Parser/Module/Syntax.lean:26`;
    /// an import is `optional public >> optional meta >> "import" >> optional all >>
    /// identWithPartialTrailingDot`, line 22). A tree of another shape (the header parser failed
    /// before it built the node) reads as an empty header, as an empty file does.
    ///
    /// ```
    /// use oxilean_syntax::api::CommandParser;
    /// use oxilean_syntax::frontend::imports::HeaderSyntax;
    /// use oxilean_syntax::frontend::toolchain::Toolchain;
    /// use oxilean_syntax::parser::InputContext;
    ///
    /// let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    /// let input = InputContext::new("module\npublic import all Std.Data.HashMap\n", "<input>");
    /// let header = toolchain.frontend().parse_header(&input);
    /// let read = HeaderSyntax::read(&header.syntax);
    /// assert!(read.is_module && !read.is_prelude);
    /// assert!(read.lines[0].public && read.lines[0].all && !read.lines[0].meta);
    /// ```
    pub fn read(header: &Syntax) -> HeaderSyntax {
        let module_tk = header.get_arg(0);
        let prelude_tk = header.get_arg(1);
        let lines = header
            .get_arg(2)
            .get_args()
            .iter()
            .map(|import| ImportLine {
                public: !import.get_arg(0).is_none(),
                meta: !import.get_arg(1).is_none(),
                all: !import.get_arg(3).is_none(),
                module: import.get_arg(4).get_id().clone(),
            })
            .collect();
        HeaderSyntax {
            is_module: !module_tk.is_none(),
            is_prelude: !prelude_tk.is_none(),
            lines,
        }
    }

    /// `HeaderSyntax.imports stx (includeInit := true)`: `Init` twice unless `prelude`, then each
    /// line ([`crate::module::header_imports`]).
    pub fn imports(&self) -> Vec<Import> {
        header_imports(self.is_module, self.is_prelude, &self.lines)
    }
}

#[derive(Deserialize)]
struct ImportJson {
    module: Name,
    all: bool,
    exported: bool,
    meta: bool,
}

#[derive(Deserialize)]
struct ModuleJson {
    #[serde(rename = "type")]
    kind: String,
    module: Name,
    is_module: bool,
    imports: Vec<ImportJson>,
}

/// One module's `.olean` header: `isModule` and its imports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModuleHeader {
    /// The module.
    pub module: Name,
    /// `ModuleData.isModule`.
    pub is_module: bool,
    /// `ModuleData.imports`, in order (`Init` first unless a prelude module).
    pub imports: Arc<[Import]>,
}

/// The import edges of the toolchain's modules (`data/core.imports.jsonl`).
#[derive(Clone, Debug, Default)]
pub struct ToolchainGraph {
    modules: Vec<ModuleHeader>,
    index: HashMap<Name, usize>,
}

/// A planted defect of the reader of the import edges (the feature `instrument-faults` only):
/// gate G-IMP must catch it.
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ImportsFault {
    /// Read every edge's `exported` flag as `false`.
    ExportedFalse,
}

impl ToolchainGraph {
    /// Reads a text in the format of `core.imports.jsonl` (one `imports` record per line).
    pub fn parse(text: &str) -> Result<ToolchainGraph, FrontendError> {
        parse(text, false)
    }

    /// [`ToolchainGraph::parse`] with a planted defect ([`ImportsFault`]).
    #[cfg(feature = "instrument-faults")]
    pub fn parse_with_fault(
        text: &str,
        fault: ImportsFault,
    ) -> Result<ToolchainGraph, FrontendError> {
        parse(text, fault == ImportsFault::ExportedFalse)
    }
}

fn parse(text: &str, exported_false: bool) -> Result<ToolchainGraph, FrontendError> {
    let mut out = ToolchainGraph::default();
    for (i, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let rec: ModuleJson = serde_json::from_str(line)
            .map_err(|e| FrontendError::Data(format!("core.imports.jsonl:{}: {e}", i + 1)))?;
        if rec.kind != "imports" {
            return Err(FrontendError::Data(format!(
                "core.imports.jsonl:{}: record type {:?}",
                i + 1,
                rec.kind
            )));
        }
        let imports: Arc<[Import]> = rec
            .imports
            .into_iter()
            .map(|j| Import {
                module: j.module,
                import_all: j.all,
                is_exported: j.exported && !exported_false,
                is_meta: j.meta,
            })
            .collect();
        if out.index.contains_key(&rec.module) {
            return Err(FrontendError::Data(format!(
                "core.imports.jsonl:{}: {} listed twice",
                i + 1,
                rec.module
            )));
        }
        out.index.insert(rec.module.clone(), out.modules.len());
        out.modules.push(ModuleHeader {
            module: rec.module,
            is_module: rec.is_module,
            imports,
        });
    }
    Ok(out)
}

impl ToolchainGraph {
    /// The edges shipped with the crate ([`embedded::CORE_IMPORTS`]).
    pub fn shipped() -> Result<ToolchainGraph, FrontendError> {
        ToolchainGraph::parse(embedded::CORE_IMPORTS)
    }

    /// The modules in the order of the file.
    pub fn modules(&self) -> &[ModuleHeader] {
        &self.modules
    }

    /// The header of `module`.
    pub fn get(&self, module: &Name) -> Option<&ModuleHeader> {
        self.index.get(module).map(|&i| &self.modules[i])
    }

    /// `ModuleData.isModule` of `module`.
    pub fn is_module(&self, module: &Name) -> Option<bool> {
        self.get(module).map(|m| m.is_module)
    }

    /// The number of modules.
    pub fn len(&self) -> usize {
        self.modules.len()
    }

    /// `true` when no module is known.
    pub fn is_empty(&self) -> bool {
        self.modules.is_empty()
    }
}

impl ImportGraph for ToolchainGraph {
    fn imports_of(&self, module: &Name) -> Option<&[Import]> {
        self.get(module).map(|m| &m.imports[..])
    }
}
