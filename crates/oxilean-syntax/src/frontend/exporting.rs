//! **The public part of a `module` file's environment** (`Environment.isExporting`).
//!
//! A command elaborator of a `module` file can run with exporting on (`withExporting`,
//! `Lean/Environment.lean`, line 3365; ignored in a file that is not a `module`, line 762).
//! The environment then answers from its public part (`VisibilityMap.get`, line 722): the
//! constants of the modules imported with `isExported` (`public import`, and what those
//! re-export), each through its exported part (`finalizeImport`, lines 2825-2832: the
//! `publicModule?` trees of the modules with `mod.isExported`), and the file's own public
//! constants. A non-local `syntax` (and every command that expands into one) runs with
//! exporting on (`Lean/Elab/Syntax.lean`, line 432): a parser constant of a module imported
//! without `public` does not resolve there, and a category declared in such a module fails
//! with "unknown category `c`, must be imported publicly" (lines 93-95, 433-436). Real Lean
//! answers the fixtures `s2b_m01_module_private` (private `import Lean`: nothing registered)
//! and `s2b_m02_module_public` (`public import Lean`: registered).
//!
//! [`ExportView`] is that public part for the parser: the imported declarations through the
//! exported modules, and the parser-typed constants of those modules and of the file (its
//! private names left out).
//!
//! The file's own declarations are named by the context tracker as Lean names them
//! (`applyVisibility`: private by default in a `module` file outside a `public section`,
//! [`crate::env::context::Visibility::is_inferred_public`]); the public part keeps those whose
//! name is not a private name (fixture `s2b_m05_own_visibility`, answered by real Lean).
//!
//! # Not here
//!
//! The `meta` check of parser constants (`getIRPhases`, `Lean/Elab/Syntax.lean`, line 100) is
//! not here: [`crate::frontend::meta_marks`] for the toolchain's, the driver's run-time
//! constants for the file's own ([`crate::command::env::check_parser_meta`]).

use super::header::HeaderState;
use super::layered::ModuleSource;
use crate::command::outcome::{CommandEffect, ConstValue};
use crate::env::{ConstTable, FileDecls, ImportedDecls, ModuleView, ParserConstInfo, StateEnv};
use crate::name::{Name, NameComponent};
use std::sync::Arc;

/// `isPrivateName`: the root component is `_private` (`Lean/Modifiers.lean`).
pub(crate) fn is_private_name(name: &Name) -> bool {
    matches!(
        name.components().first(),
        Some(NameComponent::Str(s)) if *s == "_private"
    )
}

/// The public part of the environment of a `module` file, as the parser and the command
/// handlers read it.
#[derive(Clone, Debug)]
pub(crate) struct ExportView {
    /// The imported declarations through the exported modules.
    imported: ImportedDecls,
    /// The parser-typed constants of the exported modules and the file's public ones.
    consts: Arc<ConstTable>,
}

impl ExportView {
    /// The public part after the header; `None` for a file that is not a `module` (exporting is
    /// ignored there) or when the declarations are not shipped.
    pub(crate) fn of_header(state: &HeaderState, source: &dyn ModuleSource) -> Option<ExportView> {
        if !state.is_module {
            return None;
        }
        let index = source.decls().ok()?;
        let main_module = &state.env.main_module;
        let exported = |m: &Name| {
            state
                .order
                .get(m)
                .is_some_and(|i| i.has_data && i.is_exported && m != main_module)
        };
        let view = |m: &Name| {
            if exported(m) {
                ModuleView::Exported
            } else {
                ModuleView::Hidden
            }
        };
        let imported = ImportedDecls::new(index, &view);
        let mut consts = ConstTable::new();
        for m in state.order.modules() {
            if !exported(&m.module) {
                continue;
            }
            if let Some(data) = source.module_data(&m.module) {
                for (name, info) in &data.consts {
                    consts.insert(name.clone(), info.clone());
                }
            }
        }
        Some(ExportView {
            imported,
            consts: Arc::new(consts),
        })
    }

    /// The view with the file's public parser-typed constants of `effect` added.
    pub(crate) fn with_effect(&self, effect: &CommandEffect) -> ExportView {
        let mut added = Vec::new();
        for c in &effect.constants {
            if is_private_name(&c.name) {
                continue;
            }
            let info = match &c.value {
                ConstValue::Descr { trailing, .. } => ParserConstInfo {
                    module: None,
                    is_descr: true,
                    leading: !trailing,
                },
                ConstValue::Parser(def) => ParserConstInfo {
                    module: None,
                    is_descr: false,
                    leading: !def.sig.trailing,
                },
                _ => continue,
            };
            added.push((c.name.clone(), info));
        }
        if added.is_empty() {
            return self.clone();
        }
        let mut table = (*self.consts).clone();
        for (name, info) in added {
            table.insert(name, info);
        }
        ExportView {
            imported: self.imported.clone(),
            consts: Arc::new(table),
        }
    }

    /// The declarations of the public part: the exported modules' and the file's own public ones
    /// (`file`'s without its private names: a `private` declaration, and in a `module` file one
    /// without `public` outside a `public section`).
    pub(crate) fn decls(&self, file: &FileDecls) -> FileDecls {
        FileDecls {
            imported: self.imported.clone(),
            own: file.own.without(&is_private_name),
            main_module: file.main_module.clone(),
            // The private names of `import all` modules are not in the public part.
            import_all: Arc::from(Vec::new()),
            is_module: file.is_module,
            generated: file.generated.clone(),
        }
    }

    /// `env` with exporting on: its declarations and parser-typed constants replaced by the
    /// public part's.
    pub(crate) fn env(&self, mut env: StateEnv) -> StateEnv {
        if let Some(file) = &env.decls {
            env.decls = Some(self.decls(file));
        }
        env.consts = self.consts.clone();
        env.import_all_modules = Arc::from(Vec::new());
        env
    }
}
