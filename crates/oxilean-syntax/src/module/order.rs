//! **Lean's module order**: which modules a header imports, in which order Lean replays them, and
//! which of them have their data loaded.
//!
//! A port of `Lean.importModulesCore` and its local function `go` (`Lean/Environment.lean`, the
//! version pinned by the crate, with `loadIRSig = false`), and of `HeaderSyntax.imports`
//! (`Lean/Elab/Import.lean`). The order is observable: the entries of the parser extension are
//! replayed module by module in this order (rule E25a), so it decides the order of the parser
//! lists of every category, and with it the order of the children of `choice` nodes.
//!
//! The import graph is an input ([`ImportGraph`]): the imports each module's `.olean` records
//! (its own header, `Init` first). The crate reads no files; a caller that has the graph (a
//! module summary, a dump, the headers of the sources) gives it here.

use crate::name::Name;
use std::collections::{BTreeSet, HashMap};

/// `Lean.Import`: one import of a header, with the flags of the module system.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Import {
    /// `module`.
    pub module: Name,
    /// `importAll`: `import all M`.
    pub import_all: bool,
    /// `isExported`: `public import M`, or any import of a file that is not a `module`.
    pub is_exported: bool,
    /// `isMeta`: `meta import M`.
    pub is_meta: bool,
}

impl Import {
    /// An import with the defaults of Lean's structure (`importAll := false`, `isExported :=
    /// true`, `isMeta := false`).
    pub fn plain(module: Name) -> Import {
        Import {
            module,
            import_all: false,
            is_exported: true,
            is_meta: false,
        }
    }
}

/// One `import` line of a header as written: the keywords present.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportLine {
    /// The module named.
    pub module: Name,
    /// `public` was written.
    pub public: bool,
    /// `meta` was written.
    pub meta: bool,
    /// `all` was written.
    pub all: bool,
}

/// `HeaderSyntax.imports stx (includeInit := true)`: the imports of a header.
///
/// Unless the header says `prelude`, `Init` comes first, twice (once plain, once as `meta`
/// import). An import is exported when it says `public` **or the file is not a `module`**.
pub fn header_imports(is_module: bool, is_prelude: bool, lines: &[ImportLine]) -> Vec<Import> {
    let mut out = Vec::with_capacity(lines.len() + 2);
    if !is_prelude {
        let init = Name::mk_simple("Init");
        out.push(Import::plain(init.clone()));
        out.push(Import {
            is_meta: true,
            ..Import::plain(init)
        });
    }
    out.extend(lines.iter().map(|line| Import {
        module: line.module.clone(),
        import_all: line.all,
        is_exported: line.public || !is_module,
        is_meta: line.meta,
    }));
    out
}

/// `Lean.OLeanLevel`, ordered as Lean orders it: `exported < server < private`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum OLeanLevel {
    /// `exported`: what a `module` file sees of its imports.
    Exported,
    /// `server`.
    Server,
    /// `private`: everything (files that are not a `module`).
    Private,
}

impl OLeanLevel {
    /// The level `processHeader` imports a file at: `exported` for a `module`, `private`
    /// otherwise (the command-line frontend, `Lean/Elab/Import.lean`).
    pub fn of_header(is_module: bool) -> OLeanLevel {
        if is_module {
            OLeanLevel::Exported
        } else {
            OLeanLevel::Private
        }
    }
}

/// `Lean.IRPhases`: which phases a module's IR is needed for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IrPhases {
    /// `all`.
    All,
    /// `comptime`.
    Comptime,
    /// `runtime`.
    Runtime,
}

/// The imports recorded by each module (its header's imports, `Init` included).
pub trait ImportGraph {
    /// The imports of `module`, or `None` when the graph does not know the module (Lean would
    /// fail to find its `.olean`).
    fn imports_of(&self, module: &Name) -> Option<&[Import]>;
}

impl ImportGraph for HashMap<Name, Vec<Import>> {
    fn imports_of(&self, module: &Name) -> Option<&[Import]> {
        self.get(module).map(Vec::as_slice)
    }
}

/// A module of the import closure with the flags Lean keeps for it (`ImportedModule` in
/// `ImportState.moduleNameMap`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportedModule {
    /// The module.
    pub module: Name,
    /// `importAll` (the level is `all` or `privateAll`).
    pub import_all: bool,
    /// `isExported` (the level is `all` or `public`).
    pub is_exported: bool,
    /// `hasData`: its `.olean` data is loaded, so its environment extension entries (parser
    /// entries, namespaces, declarations) are in the environment.
    pub has_data: bool,
    /// `needsIRTrans`.
    pub needs_ir_trans: bool,
    /// `irPhases`.
    pub ir_phases: IrPhases,
}

/// The result of [`import_modules`]: Lean's `moduleNames` with the flags of each module.
#[derive(Clone, Debug, Default)]
pub struct ModuleOrder {
    modules: Vec<ImportedModule>,
    index: HashMap<Name, usize>,
    missing: BTreeSet<Name>,
}

impl ModuleOrder {
    /// The modules in Lean's order (`env.header.moduleNames`).
    pub fn modules(&self) -> &[ImportedModule] {
        &self.modules
    }

    /// The position of `module` in the order.
    pub fn position(&self, module: &Name) -> Option<usize> {
        self.index.get(module).copied()
    }

    /// The flags of `module`.
    pub fn get(&self, module: &Name) -> Option<&ImportedModule> {
        self.position(module).map(|i| &self.modules[i])
    }

    /// Modules reached whose imports the graph did not know (their own imports are missing from
    /// the order).
    pub fn missing(&self) -> &BTreeSet<Name> {
        &self.missing
    }

    /// The modules whose data is loaded, in order.
    pub fn with_data(&self) -> impl Iterator<Item = &ImportedModule> {
        self.modules.iter().filter(|m| m.has_data)
    }
}

/// `importModulesCore imports globalLevel (isExported := globalLevel < .private)` with
/// `loadIRSig = false`: the modules in the order Lean appends them to `moduleNames` (a module
/// after its imports, the first time it is reached), with the flags of the final fixed point.
///
/// A module that is needed neither for its data nor for its IR is not visited at all (it may be
/// reached later through another import). When a module is reached again with stronger flags,
/// its flags are raised and its whole closure is visited again; its position does not change.
pub fn import_modules(
    graph: &dyn ImportGraph,
    imports: &[Import],
    global_level: OLeanLevel,
) -> ModuleOrder {
    let mut run = Run {
        graph,
        global_level,
        order: ModuleOrder::default(),
    };
    run.go(
        imports,
        true,
        global_level < OLeanLevel::Private,
        true,
        false,
    );
    run.order
}

struct Run<'g> {
    graph: &'g dyn ImportGraph,
    global_level: OLeanLevel,
    order: ModuleOrder,
}

impl Run<'_> {
    fn go_rec(
        &mut self,
        module: &Name,
        import_all: bool,
        is_exported: bool,
        needs_data: bool,
        needs_ir_trans: bool,
    ) {
        match self.graph.imports_of(module) {
            Some(imports) => {
                let imports = imports.to_vec();
                self.go(
                    &imports,
                    import_all,
                    is_exported,
                    needs_data,
                    needs_ir_trans,
                );
            }
            None => {
                self.order.missing.insert(module.clone());
            }
        }
    }

    fn go(
        &mut self,
        imports: &[Import],
        import_all: bool,
        is_exported: bool,
        needs_data: bool,
        needs_ir_trans: bool,
    ) {
        for i in imports {
            // `B > none`?
            let needs_data = needs_data && (i.is_exported || import_all);
            // `B ≥ privateAll`?
            let import_all = self.global_level == OLeanLevel::Private || import_all && i.import_all;
            // `B ≥ public`?
            let is_exported = is_exported && i.is_exported;
            let needs_ir_trans = needs_ir_trans || (needs_data && i.is_meta);
            let needs_ir = needs_ir_trans || import_all || self.global_level > OLeanLevel::Exported;
            if !needs_data && !needs_ir {
                continue;
            }
            let ir_phases = if import_all {
                IrPhases::All
            } else if needs_ir_trans {
                IrPhases::Comptime
            } else {
                IrPhases::Runtime
            };
            if let Some(&at) = self.order.index.get(&i.module) {
                // The module is already imported: raise its flags.
                let known = self.order.modules[at].clone();
                let merged_import_all = import_all || known.import_all;
                let merged_is_exported = is_exported || known.is_exported;
                let merged_needs_data = needs_data || known.has_data;
                let merged_needs_ir_trans = needs_ir_trans || known.needs_ir_trans;
                let merged_ir_phases = if ir_phases == known.ir_phases {
                    ir_phases
                } else {
                    IrPhases::All
                };
                if merged_import_all != known.import_all
                    || merged_is_exported != known.is_exported
                    || merged_needs_ir_trans != known.needs_ir_trans
                    || merged_needs_data != known.has_data
                    || merged_ir_phases != known.ir_phases
                {
                    self.order.modules[at] = ImportedModule {
                        module: known.module.clone(),
                        import_all: merged_import_all,
                        is_exported: merged_is_exported,
                        has_data: merged_needs_data,
                        needs_ir_trans: merged_needs_ir_trans,
                        ir_phases: merged_ir_phases,
                    };
                    // Bump the entire closure. Lean's `goRec` is bound before the merge
                    // (`Lean/Environment.lean:2597-2599`), so the closure is visited with the
                    // flags of this import, not the merged ones: a module reached again through a
                    // path without `needsIRTrans` makes the modules below it `.all` when they were
                    // `.comptime` (measured: `Init.SizeOf` in a `module` file importing `Init`,
                    // `tests/frontend_header_lean.rs`).
                    self.go_rec(
                        &known.module,
                        import_all,
                        is_exported,
                        needs_data,
                        needs_ir_trans,
                    );
                }
                continue;
            }
            // A newly discovered module: its imports first, then the module itself.
            self.go_rec(
                &i.module,
                import_all,
                is_exported,
                needs_data,
                needs_ir_trans,
            );
            // Lean inserts into the map only after the recursion; the graph is acyclic, so the
            // module cannot have been reached in between, but a malformed graph could: keep the
            // first insertion then.
            if self.order.index.contains_key(&i.module) {
                continue;
            }
            self.order
                .index
                .insert(i.module.clone(), self.order.modules.len());
            self.order.modules.push(ImportedModule {
                module: i.module.clone(),
                import_all,
                is_exported,
                has_data: needs_data,
                needs_ir_trans,
                ir_phases,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imp(module: &str, public: bool) -> Import {
        Import {
            module: Name::dotted(module),
            import_all: false,
            is_exported: public,
            is_meta: false,
        }
    }

    fn graph(edges: &[(&str, &[(&str, bool)])]) -> HashMap<Name, Vec<Import>> {
        edges
            .iter()
            .map(|(m, imps)| {
                (
                    Name::dotted(m),
                    imps.iter().map(|(n, p)| imp(n, *p)).collect(),
                )
            })
            .collect()
    }

    fn names(order: &ModuleOrder) -> Vec<String> {
        order
            .modules()
            .iter()
            .map(|m| m.module.to_string())
            .collect()
    }

    #[test]
    fn post_order_first_reach() {
        let g = graph(&[
            ("Init", &[]),
            ("A", &[("Init", true), ("C", true)]),
            ("B", &[("Init", true), ("C", true)]),
            ("C", &[("Init", true)]),
        ]);
        let lines = [
            ImportLine {
                module: Name::dotted("B"),
                public: false,
                meta: false,
                all: false,
            },
            ImportLine {
                module: Name::dotted("A"),
                public: false,
                meta: false,
                all: false,
            },
        ];
        let imports = header_imports(false, false, &lines);
        assert!(imports.iter().all(|i| i.is_exported));
        let order = import_modules(&g, &imports, OLeanLevel::of_header(false));
        assert_eq!(names(&order), ["Init", "C", "B", "A"]);
        assert!(order.modules().iter().all(|m| m.has_data));
        assert!(order.missing().is_empty());
    }

    #[test]
    fn module_files_load_data_through_public_imports_only() {
        // R imports P (private import); P imports Q privately and S publicly.
        let g = graph(&[
            ("Init", &[]),
            ("P", &[("Init", true), ("Q", false), ("S", true)]),
            ("Q", &[("Init", true)]),
            ("S", &[("Init", true)]),
        ]);
        let lines = [ImportLine {
            module: Name::dotted("P"),
            public: false,
            meta: false,
            all: false,
        }];
        let imports = header_imports(true, false, &lines);
        assert!(!imports[2].is_exported);
        let order = import_modules(&g, &imports, OLeanLevel::of_header(true));
        // Q is needed neither for data nor for IR: not visited.
        assert_eq!(names(&order), ["Init", "S", "P"]);
        let data: Vec<String> = order.with_data().map(|m| m.module.to_string()).collect();
        assert_eq!(data, ["Init", "S", "P"]);
        // The same file as a non-module file loads everything.
        let imports = header_imports(false, false, &lines);
        let order = import_modules(&g, &imports, OLeanLevel::of_header(false));
        assert_eq!(names(&order), ["Init", "Q", "S", "P"]);
    }

    /// `Lean/Environment.lean:2597-2620`: `goRec` is bound before the flags are merged, so a
    /// module reached again is re-visited with the flags of the new import. `X` is first
    /// imported with `meta` (`X` and `A` comptime), then plainly (runtime): `X` becomes `all`, and
    /// the re-visit with the plain import's flags makes `A` `all` too (with the merged flags it
    /// would stay comptime).
    #[test]
    fn a_bumped_module_revisits_its_closure_with_the_new_flags() {
        let g = graph(&[("X", &[("A", true)]), ("A", &[])]);
        let line = |meta| ImportLine {
            module: Name::dotted("X"),
            public: false,
            meta,
            all: false,
        };
        let imports = header_imports(true, true, &[line(true), line(false)]);
        let order = import_modules(&g, &imports, OLeanLevel::of_header(true));
        assert_eq!(names(&order), ["A", "X"]);
        let phases: Vec<IrPhases> = order.modules().iter().map(|m| m.ir_phases).collect();
        assert_eq!(phases, [IrPhases::All, IrPhases::All]);
    }

    #[test]
    fn prelude_has_no_init_and_missing_modules_are_reported() {
        let g = graph(&[("A", &[("Z", true)])]);
        let lines = [ImportLine {
            module: Name::dotted("A"),
            public: true,
            meta: false,
            all: false,
        }];
        let imports = header_imports(true, true, &lines);
        assert_eq!(imports.len(), 1);
        let order = import_modules(&g, &imports, OLeanLevel::Exported);
        assert_eq!(names(&order), ["Z", "A"]);
        assert!(order.missing().contains(&Name::dotted("Z")));
    }
}
