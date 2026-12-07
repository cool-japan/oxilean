//! Lean's header processing: a file header's imports and the import closure
//! Lean computes from them (gatekeeper GK-6 (1)).
//!
//! * [`Header`] is a file header: whether the file is a `module`, its
//!   imports with their `public`, `meta` and `all` flags, and whether it is
//!   elaborated in the language server. [`Header::parse`] reads a header text
//!   as Lean's `HeaderSyntax.imports` turns it into imports
//!   (`src/Lean/Elab/Import.lean:29-43`): without `prelude` the file imports
//!   `Init` and `meta import Init` first, and outside `module` every import
//!   is public.
//! * [`GlobalLevel`] is the level `processHeaderCore` imports at
//!   (`src/Lean/Elab/Import.lean:150-157`): `.exported` for a `module` file,
//!   `.server` for one in the language server, `.private` otherwise.
//! * [`import_closure`] is a port of `importModulesCore`
//!   (`src/Lean/Environment.lean:2508-2645`, its local `go`): which modules
//!   are loaded, in which order (`moduleNames`, the order
//!   `resolveImportedEntry` sees the modules in), and each module's effective
//!   flags (`importAll`, `isExported`, `hasData`, `needsIRTrans`, `irPhases`),
//!   from which [`EffectiveModule::level`] names Lean's lattice element
//!   (all, public, privateAll, private) and [`EffectiveModule::data_part`]
//!   the `.olean` part `ImportedModule.mainModule?` reads
//!   (`src/Lean/Environment.lean:2416-2438`).
//!
//! The loader ([`crate::loader`]) builds the constants and tables of the
//! closure from these parts; `gates::header_gate` compares the module list,
//! order and flags with real Lean's (`libraryprobe header`).

use std::collections::HashMap;

use crate::cache::module::{CComp, CImport};
use crate::error::{LibraryError, LibraryResult};

/// Lean's `OLeanLevel` as the global import level (`exported < server <
/// private`, the order of its constructors, `src/Lean/Environment.lean`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum GlobalLevel {
    /// `.exported`: a `module` file.
    Exported,
    /// `.server`: a `module` file in the language server.
    Server,
    /// `.private`: a file outside the module system.
    Private,
}

impl GlobalLevel {
    /// `private` / `exported` / `server`.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            GlobalLevel::Private => "private",
            GlobalLevel::Exported => "exported",
            GlobalLevel::Server => "server",
        }
    }
}

/// One import of a header (Lean's `Import`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct HeaderImport {
    /// The imported module.
    pub module: Vec<CComp>,
    /// `isExported` (`public import`; every import of a non-`module` file).
    pub public: bool,
    /// `isMeta` (`meta import`).
    pub meta: bool,
    /// `importAll` (`import all`).
    pub all: bool,
}

impl HeaderImport {
    /// The import as the index stores it.
    #[must_use]
    pub fn of_cimport(i: &CImport) -> Self {
        Self {
            module: i.module.clone(),
            public: i.public,
            meta: i.meta,
            all: i.all,
        }
    }

    /// The import's text (`public meta import all M`).
    #[must_use]
    pub fn text(&self) -> String {
        format!(
            "{}{}import {}{}",
            if self.public { "public " } else { "" },
            if self.meta { "meta " } else { "" },
            if self.all { "all " } else { "" },
            ident_text(&self.module)
        )
    }
}

/// A module name as an identifier, a component that is not an identifier
/// part quoted (`A.«b c»`).
fn ident_text(module: &[CComp]) -> String {
    module
        .iter()
        .map(|c| match c {
            CComp::Str(s)
                if !s.is_empty()
                    && s.chars().all(|ch| {
                        ch.is_alphanumeric() || ch == '_' || ch == '\'' || ch == '!' || ch == '?'
                    })
                    && !s.starts_with(|ch: char| ch.is_ascii_digit()) =>
            {
                s.clone()
            }
            CComp::Str(s) => format!("«{s}»"),
            CComp::Num(n) => n.to_string(),
        })
        .collect::<Vec<_>>()
        .join(".")
}

/// A file header: what Lean's header processing starts from.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Header {
    /// A `module` file (`HeaderSyntax.isModule`).
    pub is_module: bool,
    /// Elaborated in the language server (`Elab.inServer`): a `module` file
    /// then imports at `.server`.
    pub in_server: bool,
    /// The imports, as `HeaderSyntax.imports` makes them (the implicit
    /// imports of `Init` included).
    pub imports: Vec<HeaderImport>,
}

/// The kind of a module's `.olean` data a loaded module contributes
/// (`ImportedModule.mainModule?` / `getData?`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataPart {
    /// The `.olean.private` part (`importAll`).
    Private,
    /// The `.olean` part: the exported level.
    Exported,
    /// The one `.olean` of a non-`module` file: everything it declares.
    Whole,
    /// No `.olean` data: the module is loaded for its IR only (`hasData`
    /// false); it contributes no constants.
    IrOnly,
}

/// The element of Lean's lattice a module is imported at (the comment
/// before `go`, `src/Lean/Environment.lean:2521-2580`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModuleLevel {
    /// `isExported && importAll`.
    All,
    /// `isExported && !importAll`.
    Public,
    /// `!isExported && importAll`.
    PrivateAll,
    /// `!isExported && !importAll`.
    Private,
}

/// Lean's `IRPhases`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum IrPhases {
    /// `runtime`.
    Runtime,
    /// `comptime`.
    Comptime,
    /// `all`.
    All,
}

impl IrPhases {
    /// The constructor's name.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            IrPhases::Runtime => "runtime",
            IrPhases::Comptime => "comptime",
            IrPhases::All => "all",
        }
    }
}

/// A module of the closure with its effective flags (Lean's
/// `ImportedModule`, which extends `EffectiveImport`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct EffectiveModule {
    /// The module's slot in the library index.
    pub slot: usize,
    /// `importAll`.
    pub import_all: bool,
    /// `isExported`.
    pub is_exported: bool,
    /// `isMeta` of the import that discovered the module.
    pub is_meta: bool,
    /// `hasData`: the `.olean` parts are loaded.
    pub has_data: bool,
    /// `needsIRTrans`.
    pub needs_ir_trans: bool,
    /// `irPhases`.
    pub ir_phases: IrPhases,
    /// The module is a `module` file (`ModuleData.isModule`).
    pub is_module: bool,
}

impl EffectiveModule {
    /// The lattice element.
    #[must_use]
    pub fn level(&self) -> ModuleLevel {
        match (self.is_exported, self.import_all) {
            (true, true) => ModuleLevel::All,
            (true, false) => ModuleLevel::Public,
            (false, true) => ModuleLevel::PrivateAll,
            (false, false) => ModuleLevel::Private,
        }
    }

    /// The part `mainModule?` reads: the private part under `importAll`, else
    /// the exported one; a non-`module` file has one part
    /// (`getData?`, `src/Lean/Environment.lean:2424-2427`).
    #[must_use]
    pub fn data_part(&self) -> DataPart {
        if !self.has_data {
            DataPart::IrOnly
        } else if !self.is_module {
            DataPart::Whole
        } else if self.import_all {
            DataPart::Private
        } else {
            DataPart::Exported
        }
    }
}

/// A fault planted into the closure (the planted-fault tests of the loader
/// gate): what a wrong port of `importModulesCore` would compute.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClosurePlant {
    /// No fault.
    #[default]
    None,
    /// The `public` flag is ignored: private imports are followed for data
    /// as public ones (`needsData` without `i.isExported`).
    FollowPrivateImports,
}

/// What [`import_closure`] needs of a library: each module's imports and
/// whether it is a `module` file.
pub trait ModuleGraph {
    /// The slot of a module.
    fn slot(&self, module: &[CComp]) -> Option<usize>;
    /// The imports of a slot, in `.olean` order.
    fn imports(&self, slot: usize) -> &[CImport];
    /// Whether the slot is a `module` file.
    fn is_module(&self, slot: usize) -> bool;
}

/// One module's entry of `ImportState.moduleNameMap`.
#[derive(Debug, Clone, Copy)]
struct ModState {
    import_all: bool,
    is_exported: bool,
    is_meta: bool,
    has_data: bool,
    needs_ir_trans: bool,
    ir_phases: IrPhases,
}

struct Walk<'g, G: ModuleGraph> {
    graph: &'g G,
    global: GlobalLevel,
    plant: ClosurePlant,
    map: HashMap<usize, ModState>,
    names: Vec<usize>,
}

impl<G: ModuleGraph> Walk<'_, G> {
    fn slot_of(&self, m: &[CComp]) -> LibraryResult<usize> {
        self.graph.slot(m).ok_or_else(|| {
            LibraryError::NotFound(format!(
                "module {}: the library has no such module",
                crate::loader::module_text(m)
            ))
        })
    }

    /// `go` (`src/Lean/Environment.lean:2581-2632`), with `loadIRSig` false.
    /// Every module of the library has its IR parts (`.ir.sig`, `.ir`), so
    /// `mainModule?` of a visited module is never empty.
    fn go(
        &mut self,
        imports: &[HeaderImport],
        import_all: bool,
        is_exported: bool,
        needs_data: bool,
        needs_ir_trans: bool,
    ) -> LibraryResult<()> {
        for i in imports {
            // `B > none`?
            let public = match self.plant {
                ClosurePlant::None => i.public,
                ClosurePlant::FollowPrivateImports => true,
            };
            let needs_data = needs_data && (public || import_all);
            // `B ≥ privateAll`?
            let import_all_b = self.global == GlobalLevel::Private || (import_all && i.all);
            // `B ≥ public`?
            let is_exported_b = is_exported && i.public;
            let needs_ir_trans_b = needs_ir_trans || (needs_data && i.meta);
            let needs_ir = needs_ir_trans_b || import_all_b || self.global > GlobalLevel::Exported;
            if !needs_data && !needs_ir {
                continue;
            }
            let ir_phases = if import_all_b {
                IrPhases::All
            } else if needs_ir_trans_b {
                IrPhases::Comptime
            } else {
                IrPhases::Runtime
            };
            let slot = self.slot_of(&i.module)?;
            // `goRec`: the edge's flags, the module's imports
            let rec_imports: Vec<HeaderImport> = self
                .graph
                .imports(slot)
                .iter()
                .map(HeaderImport::of_cimport)
                .collect();
            if let Some(m) = self.map.get(&slot).copied() {
                // already imported: bump the flags
                let ia = import_all_b || m.import_all;
                let ie = is_exported_b || m.is_exported;
                let nd = needs_data || m.has_data;
                let nit = needs_ir_trans_b || m.needs_ir_trans;
                let irp = if ir_phases == m.ir_phases {
                    ir_phases
                } else {
                    IrPhases::All
                };
                if ia != m.import_all
                    || ie != m.is_exported
                    || nit != m.needs_ir_trans
                    || nd != m.has_data
                    || irp != m.ir_phases
                {
                    self.map.insert(
                        slot,
                        ModState {
                            import_all: ia,
                            is_exported: ie,
                            is_meta: m.is_meta,
                            has_data: nd,
                            needs_ir_trans: nit,
                            ir_phases: irp,
                        },
                    );
                    // bump the entire closure, with the edge's flags
                    self.go(
                        &rec_imports,
                        import_all_b,
                        is_exported_b,
                        needs_data,
                        needs_ir_trans_b,
                    )?;
                }
                continue;
            }
            // newly discovered: its closure first, then the module itself
            self.go(
                &rec_imports,
                import_all_b,
                is_exported_b,
                needs_data,
                needs_ir_trans_b,
            )?;
            self.map.insert(
                slot,
                ModState {
                    import_all: import_all_b,
                    is_exported: is_exported_b,
                    is_meta: i.meta,
                    has_data: needs_data,
                    needs_ir_trans: needs_ir_trans_b,
                    ir_phases,
                },
            );
            self.names.push(slot);
        }
        Ok(())
    }
}

/// The import closure of a header: the loaded modules in Lean's
/// `moduleNames` order with their effective flags (`importModulesCore`).
///
/// # Errors
/// A module the library lacks; for a `module` importer, a direct import of
/// a non-`module` file (Lean's error `cannot import non-module … from
/// module`, `src/Lean/Environment.lean:2516-2520`).
pub fn import_closure<G: ModuleGraph>(
    graph: &G,
    header: &Header,
    plant: ClosurePlant,
) -> LibraryResult<Vec<EffectiveModule>> {
    let global = header.global_level();
    let mut walk = Walk {
        graph,
        global,
        plant,
        map: HashMap::new(),
        names: Vec::new(),
    };
    // `isExported := globalLevel < .private`; the root is `all`
    walk.go(
        &header.imports,
        true,
        global < GlobalLevel::Private,
        true,
        false,
    )?;
    if global < GlobalLevel::Private {
        for i in &header.imports {
            let slot = walk.slot_of(&i.module)?;
            if walk.map.contains_key(&slot) && !graph.is_module(slot) {
                return Err(LibraryError::Import(format!(
                    "cannot import non-`module` {} from `module`",
                    crate::loader::module_text(&i.module)
                )));
            }
        }
    }
    let mut out = Vec::with_capacity(walk.names.len());
    for &slot in &walk.names {
        let m = walk
            .map
            .get(&slot)
            .ok_or_else(|| LibraryError::Invalid(format!("closure: slot {slot} not recorded")))?;
        out.push(EffectiveModule {
            slot,
            import_all: m.import_all,
            is_exported: m.is_exported,
            is_meta: m.is_meta,
            has_data: m.has_data,
            needs_ir_trans: m.needs_ir_trans,
            ir_phases: m.ir_phases,
            is_module: graph.is_module(slot),
        });
    }
    Ok(out)
}

impl Header {
    /// A non-`module` file importing `modules` (the level `.private`; every
    /// import public, as `HeaderSyntax.imports` makes them), with no implicit
    /// `Init` (`prelude`).
    #[must_use]
    pub fn non_module(modules: &[Vec<CComp>]) -> Self {
        Self {
            is_module: false,
            in_server: false,
            imports: modules
                .iter()
                .map(|m| HeaderImport {
                    module: m.clone(),
                    public: true,
                    meta: false,
                    all: false,
                })
                .collect(),
        }
    }

    /// A `module` file (`prelude`) with the given imports.
    #[must_use]
    pub fn module(imports: Vec<HeaderImport>, in_server: bool) -> Self {
        Self {
            is_module: true,
            in_server,
            imports,
        }
    }

    /// `processHeaderCore`'s level.
    #[must_use]
    pub fn global_level(&self) -> GlobalLevel {
        if !self.is_module {
            GlobalLevel::Private
        } else if self.in_server {
            GlobalLevel::Server
        } else {
            GlobalLevel::Exported
        }
    }

    /// The header text in Lean's syntax (`module`, `prelude`, one import per
    /// line); [`Header::parse`] of it gives the header back.
    #[must_use]
    pub fn text(&self) -> String {
        let mut s = String::new();
        if self.is_module {
            s.push_str("module\n\n");
        }
        s.push_str("prelude\n");
        for i in &self.imports {
            let mut i = i.clone();
            if !self.is_module {
                // outside `module` the keyword is not written: every import is public
                i.public = false;
            }
            s.push_str(&i.text());
            s.push('\n');
        }
        s
    }

    /// Parse a header text (`Lean.Parser.Module.header`: `module`? `prelude`?
    /// then `public`? `meta`? `import` `all`? *ident*, with whitespace and
    /// comments between tokens) and make its imports as
    /// `HeaderSyntax.imports` does (`src/Lean/Elab/Import.lean:29-43`).
    ///
    /// # Errors
    /// Text that is not a header.
    pub fn parse(text: &str, in_server: bool) -> LibraryResult<Self> {
        let toks = header_tokens(text)?;
        let mut k = 0;
        let is_module = toks.first().map(String::as_str) == Some("module");
        if is_module {
            k += 1;
        }
        let prelude = toks.get(k).map(String::as_str) == Some("prelude");
        if prelude {
            k += 1;
        }
        let mut imports = Vec::new();
        if !prelude {
            let init = vec![CComp::Str("Init".to_string())];
            imports.push(HeaderImport {
                module: init.clone(),
                public: true,
                meta: false,
                all: false,
            });
            imports.push(HeaderImport {
                module: init,
                public: true,
                meta: true,
                all: false,
            });
        }
        let bad = |what: &str| LibraryError::Invalid(format!("header: {what}"));
        while k < toks.len() {
            let mut public = false;
            let mut meta = false;
            let mut all = false;
            if toks[k] == "public" {
                public = true;
                k += 1;
            }
            if toks.get(k).map(String::as_str) == Some("meta") {
                meta = true;
                k += 1;
            }
            if toks.get(k).map(String::as_str) != Some("import") {
                return Err(bad(&format!(
                    "expected `import`, found {:?}",
                    toks.get(k).cloned().unwrap_or_default()
                )));
            }
            k += 1;
            if toks.get(k).map(String::as_str) == Some("all") {
                all = true;
                k += 1;
            }
            let ident = toks
                .get(k)
                .ok_or_else(|| bad("an import without a module"))?;
            k += 1;
            imports.push(HeaderImport {
                module: ident_components(ident),
                public: public || !is_module,
                meta,
                all,
            });
        }
        Ok(Self {
            is_module,
            in_server,
            imports,
        })
    }
}

/// The components of an identifier (`A.B.«c d»`).
fn ident_components(ident: &str) -> Vec<CComp> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for ch in ident.chars() {
        match ch {
            '«' => quoted = true,
            '»' => quoted = false,
            '.' if !quoted => out.push(CComp::Str(std::mem::take(&mut cur))),
            c => cur.push(c),
        }
    }
    out.push(CComp::Str(cur));
    out
}

/// The tokens of a header text: words and identifiers, with whitespace,
/// line comments (`--`) and nested block comments (`/- -/`) skipped.
fn header_tokens(text: &str) -> LibraryResult<Vec<String>> {
    let chars: Vec<char> = text.chars().collect();
    let mut toks = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k];
        if c.is_whitespace() {
            k += 1;
        } else if c == '-' && chars.get(k + 1) == Some(&'-') {
            while k < chars.len() && chars[k] != '\n' {
                k += 1;
            }
        } else if c == '/' && chars.get(k + 1) == Some(&'-') {
            let mut depth = 1;
            k += 2;
            while k < chars.len() && depth > 0 {
                if chars[k] == '/' && chars.get(k + 1) == Some(&'-') {
                    depth += 1;
                    k += 2;
                } else if chars[k] == '-' && chars.get(k + 1) == Some(&'/') {
                    depth -= 1;
                    k += 2;
                } else {
                    k += 1;
                }
            }
            if depth > 0 {
                return Err(LibraryError::Invalid(
                    "header: unterminated comment".to_string(),
                ));
            }
        } else {
            let mut tok = String::new();
            let mut quoted = false;
            while k < chars.len() && (quoted || !chars[k].is_whitespace()) {
                match chars[k] {
                    '«' => quoted = true,
                    '»' => quoted = false,
                    _ => {}
                }
                tok.push(chars[k]);
                k += 1;
            }
            toks.push(tok);
        }
    }
    Ok(toks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(t: &str) -> Vec<CComp> {
        t.split('.').map(|s| CComp::Str(s.to_string())).collect()
    }

    fn imp(t: &str, public: bool, meta: bool, all: bool) -> CImport {
        CImport {
            module: m(t),
            public,
            meta,
            all,
        }
    }

    /// A small graph: R imports A publicly and B privately; A imports C
    /// privately; B imports C publicly and D with `all`; C imports D.
    struct G {
        names: Vec<Vec<CComp>>,
        imports: Vec<Vec<CImport>>,
    }

    impl ModuleGraph for G {
        fn slot(&self, module: &[CComp]) -> Option<usize> {
            self.names.iter().position(|n| n.as_slice() == module)
        }
        fn imports(&self, slot: usize) -> &[CImport] {
            &self.imports[slot]
        }
        fn is_module(&self, _slot: usize) -> bool {
            true
        }
    }

    fn graph() -> G {
        G {
            names: vec![m("D"), m("C"), m("A"), m("B")],
            imports: vec![
                vec![],
                vec![imp("D", false, false, false)],
                vec![imp("C", false, false, false)],
                vec![imp("C", true, false, false), imp("D", false, false, true)],
            ],
        }
    }

    fn names(g: &G, out: &[EffectiveModule]) -> Vec<String> {
        out.iter()
            .map(|e| crate::loader::module_text(&g.names[e.slot]))
            .collect()
    }

    #[test]
    fn header_text_is_parsed_as_lean_makes_imports() {
        let h = Header::parse(
            "module -- a comment\n/- block /- nested -/ -/\nprelude\npublic meta import all A.«b c»\nimport B\n",
            false,
        )
        .expect("parse");
        assert!(h.is_module);
        assert_eq!(h.global_level(), GlobalLevel::Exported);
        assert_eq!(h.imports.len(), 2);
        assert_eq!(
            h.imports[0],
            HeaderImport {
                module: vec![CComp::Str("A".into()), CComp::Str("b c".into())],
                public: true,
                meta: true,
                all: true
            }
        );
        assert!(!h.imports[1].public);
        // without `prelude`: Init and `meta import Init` first; outside `module` every import is public
        let p = Header::parse("import B", false).expect("parse");
        assert!(!p.is_module);
        assert_eq!(p.global_level(), GlobalLevel::Private);
        assert_eq!(p.imports.len(), 3);
        assert!(p.imports[1].meta && p.imports.iter().all(|i| i.public));
        let back = Header::parse(&h.text(), false).expect("reparse");
        assert_eq!(back, h);
    }

    /// A module importer follows only public imports of a private-level
    /// module; a non-module importer loads everything with `importAll`.
    #[test]
    fn module_importer_follows_public_imports_only() {
        let g = graph();
        let a = HeaderImport {
            module: m("A"),
            public: false,
            meta: false,
            all: false,
        };
        let out = import_closure(
            &g,
            &Header::module(vec![a.clone()], false),
            ClosurePlant::None,
        )
        .expect("closure");
        // A's import of C is private: C has no data, and at `.exported` no IR either
        assert_eq!(names(&g, &out), vec!["A"]);
        assert_eq!(out[0].level(), ModuleLevel::Private);
        assert_eq!(out[0].data_part(), DataPart::Exported);
        // the planted fault follows the private import
        let bad = import_closure(
            &g,
            &Header::module(vec![a.clone()], false),
            ClosurePlant::FollowPrivateImports,
        )
        .expect("closure");
        assert_eq!(names(&g, &bad), vec!["D", "C", "A"]);
        // in the server (`globalLevel > .exported`) every reached module is
        // visited for its IR: C and D without data
        let srv = import_closure(&g, &Header::module(vec![a], true), ClosurePlant::None)
            .expect("closure");
        assert_eq!(names(&g, &srv), vec!["D", "C", "A"]);
        assert!(!srv[0].has_data && !srv[1].has_data && srv[2].has_data);
        assert_eq!(srv[1].data_part(), DataPart::IrOnly);
        // a non-module importer: post-order, everything `importAll` with data
        let all = import_closure(&g, &Header::non_module(&[m("B")]), ClosurePlant::None)
            .expect("closure");
        assert_eq!(names(&g, &all), vec!["D", "C", "B"]);
        assert!(all
            .iter()
            .all(|e| e.import_all && e.has_data && e.data_part() == DataPart::Private));
    }

    /// `import all` reaches the private part; a later public edge bumps a
    /// module's flags without moving it in the order.
    #[test]
    fn import_all_and_bumps_keep_the_discovery_order() {
        let g = graph();
        let b = HeaderImport {
            module: m("B"),
            public: true,
            meta: false,
            all: false,
        };
        let out =
            import_closure(&g, &Header::module(vec![b], false), ClosurePlant::None).expect("c");
        // B public: C public (B's public import), D: B imports D with `all`, but B is not
        // `importAll`, so D is `private` without data unless reached publicly: C imports D
        // privately, so D is skipped at `.exported`
        assert_eq!(names(&g, &out), vec!["C", "B"]);
        assert_eq!(out[0].level(), ModuleLevel::Public);
        assert_eq!(out[1].level(), ModuleLevel::Public);
        let ab = Header::module(
            vec![
                HeaderImport {
                    module: m("A"),
                    public: false,
                    meta: false,
                    all: true,
                },
                HeaderImport {
                    module: m("B"),
                    public: true,
                    meta: false,
                    all: false,
                },
            ],
            false,
        );
        let out = import_closure(&g, &ab, ClosurePlant::None).expect("c");
        // A `import all`: privateAll, its private import of C gives C data (private level)
        assert_eq!(names(&g, &out), vec!["C", "A", "B"]);
        assert_eq!(out[1].level(), ModuleLevel::PrivateAll);
        assert_eq!(out[1].data_part(), DataPart::Private);
        // C reached privately first, then publicly through B: bumped to public, same place
        assert_eq!(out[0].level(), ModuleLevel::Public);
        assert!(out[0].has_data);
    }

    #[test]
    fn a_meta_import_loads_the_ir_closure() {
        let g = graph();
        let a = HeaderImport {
            module: m("A"),
            public: false,
            meta: true,
            all: false,
        };
        let out =
            import_closure(&g, &Header::module(vec![a], false), ClosurePlant::None).expect("c");
        // A meta: needsIRTrans; C and D are visited for their IR only
        assert_eq!(names(&g, &out), vec!["D", "C", "A"]);
        assert!(out[2].has_data && out[2].needs_ir_trans);
        assert_eq!(out[2].ir_phases, IrPhases::Comptime);
        assert!(!out[0].has_data && !out[1].has_data);
        assert_eq!(out[0].data_part(), DataPart::IrOnly);
    }
}
