//! **The class table of the toolchain** (wave W11, step S4p): what Lean's environment records
//! about the type classes and instances of `import Lean, Lake`, and the two sets the
//! harmless-instance rule of [`super::instances`] derives from it (the argument is in that
//! module's documentation).
//!
//! The data is `data/core.classes.jsonl` ([`crate::grammar::embedded::CORE_CLASSES`],
//! `grammardump classes --import Lean,Lake`, the format in `tools/lean-grammar-dump/
//! GD/Classes.lean`): raw facts only, read from Lean's environment (`isClass`,
//! `getOutParamPositions?`, the `semiOutParam` binder types, every entry of `instanceExtension`
//! with its stored `synthOrder`, `defaultInstanceExtension`); every decision is made here.
//!
//! **Open positions.** Lean's instance search makes a fresh, assignable metavariable at an
//! argument position of a goal in two ways only: `preprocessOutParam` replaces the
//! out-parameters of the query (`Lean/Meta/SynthInstance.lean:804-846`; semi-out-parameters are
//! not replaced), and the subgoal of an instance's premise holds, at an argument, a binder of the
//! instance that is not assigned yet when the premise is asked (`computeSynthOrder`,
//! `Lean/Meta/Instances.lean:230-312`: the binders of the conclusion's arguments at positions
//! that are no (semi-)out-parameters count as assigned, `assignMVarsIn` follows binder types,
//! and each premise, in the stored order, then assigns every binder of its type). Two sets,
//! least fixpoints over every instance of the table (global and scoped: a scoped instance may
//! be in force):
//! - [`ClassTable::deep_open`]: the out- and semi-out-parameters, and every premise argument
//!   holding (anywhere) a binder not assigned at that point, where a binder of the conclusion
//!   counts as assigned only at a position that is not deep-open (a goal's argument at such a
//!   position holds no assignable metavariable at all);
//! - [`ClassTable::top_open`]: the out- and semi-out-parameters, and every premise argument
//!   whose head is such a binder or may still reduce to one (`h` = `v`, or `d` with binders):
//!   a goal's argument at any other position never has an assignable metavariable as head.
//!
//! **Harmless classes** ([`ClassTable::user_head_harmless_in`]): the classes at which an
//! instance with a user type as the head of its argument never changes the outcome of a search
//! (the argument is in [`super::instances`]), decided for the set `S` of toolchain modules whose
//! instances are certainly in force in the deciding file (step S4q, finding C1 of the check of
//! S4o and S4p: [`exported_closure`]): one parameter, that position not top-open, and a
//! **witness** in `S`: an unscoped toolchain instance of the class whose module is in `S` and
//! whose priority is above that of every toolchain instance of the class whose head there is a
//! binder or may still reduce (over the whole table, scoped ones too). With a witness in force,
//! the toolchain instances in force are not empty, and every one of them at their highest
//! priority is rigid there (that priority is at least the witness's, above every
//! variable-headed instance of the table): the two tests the argument needs, in the file's own
//! environment, whatever scoped instances are open. A file can erase a toolchain instance or
//! give one another priority only by an `attribute` command (`attribute [-instance]`,
//! `attribute [instance p]`, global, `local` or `scoped`), and [`super::instances`] shows
//! neither harmless: the wide side. Without a witness in force the class is not narrowed: in
//! `closure(Init)` no toolchain module declares an instance of `AndThen`, `Union`, `TypeName`
//! and 56 more classes narrowed over the whole table, so Lean answers a goal of them with no
//! candidate `.none` at once, while a user instance makes the read-only goal stuck (`.undef`,
//! `Lean/Meta/SynthInstance.lean:1413-1416`: postponed): a different outcome (fixture
//! `pl_inst_closure`). The open sets may stay computed over the whole table: both are least
//! fixpoints of operators that only grow with the instances (an instance adds premises; more
//! open positions assign fewer binders, which opens more), so a position open in some
//! file's environment is open over the whole table, and "not top-open over the whole table"
//! holds in every file. The witness test is monotone in `S` too: a larger set keeps every
//! witness, so a decision made with a module's set holds in every importer whose set contains
//! it ([`exported_closure`] says why every importer's does).

use crate::grammar::embedded::CORE_CLASSES;
use crate::name::Name;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

/// One record of `core.classes.jsonl`.
#[derive(Debug, Deserialize)]
#[serde(tag = "type")]
enum Record {
    #[serde(rename = "class")]
    Class {
        name: String,
        params: Vec<String>,
        out: Vec<usize>,
        semi_out: Vec<usize>,
    },
    #[serde(rename = "instance")]
    Instance {
        name: String,
        class: String,
        prio: u64,
        scoped: Option<String>,
        binders: Vec<Vec<usize>>,
        concl: Vec<Arg>,
        premises: Vec<Premise>,
    },
    #[serde(rename = "default_instance")]
    DefaultInstance {
        class: String,
        instance: String,
        prio: u64,
    },
    #[serde(rename = "reducible_type")]
    ReducibleType {
        name: String,
        head: String,
        #[serde(default)]
        class: Option<String>,
    },
}

/// An argument of a conclusion or premise: the head kind (`v` a binder, `r` rigid, `d` may
/// still reduce) and the binders occurring in it (the head constant `c` of the record is not
/// read: no rule needs it).
#[derive(Debug, Deserialize)]
struct Arg {
    h: String,
    v: Vec<usize>,
}

/// What [`walk_premises`] calls for every premise argument: (class, position, argument, the
/// binders assigned at that point).
type PremiseVisit<'a> = dyn FnMut(&str, usize, &Arg, &HashSet<usize>) + 'a;

impl Arg {
    /// Whether the head is a binder or may still reduce to one (a `d` head over binders).
    fn variable_headed(&self) -> bool {
        self.h == "v" || (self.h == "d" && !self.v.is_empty())
    }
}

/// A premise in the stored synthesis order.
#[derive(Debug, Deserialize)]
struct Premise {
    binder: usize,
    class: Option<String>,
    args: Vec<Arg>,
}

/// A class of the table.
#[derive(Debug)]
struct ClassInfo {
    params: usize,
    out: Vec<usize>,
    semi_out: Vec<usize>,
}

/// An instance of the table.
#[derive(Debug)]
struct InstanceInfo {
    /// The instance's name as the table writes it (the witnesses name them).
    name: String,
    class: String,
    prio: u64,
    /// The namespace of a scoped instance (in force only where it is open).
    scoped: Option<String>,
    binders: Vec<Vec<usize>>,
    concl: Vec<Arg>,
    premises: Vec<Premise>,
}

/// What a definition `isClassExpensive?` may unfold or reduce leads to (a `reducible_type`
/// record of the table).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReducibleHead {
    /// An application of this class.
    Class(String),
    /// A variable, or a head that may still reduce once the arguments are known (`var` and
    /// `stuck` records): the answer depends on the arguments.
    Variable,
}

/// The toolchain's class table with its derived sets.
#[derive(Debug)]
pub(crate) struct ClassTable {
    classes: HashMap<String, ClassInfo>,
    /// Read by the unit tests (counts, the variable-headed instances of a class).
    #[cfg_attr(not(test), allow(dead_code))]
    instances: Vec<InstanceInfo>,
    /// Read by the unit tests; no rule of the port applies a default instance (a default
    /// instance from outside the toolchain is always foreign, [`super::instances`]).
    #[cfg_attr(not(test), allow(dead_code))]
    defaults: Vec<(String, String, u64)>,
    /// The definitions `isClassExpensive?` may unfold or reduce to a class, a variable or a
    /// head that may still reduce (the section-variable rule of step S4p, entry 2).
    reducible_types: HashMap<String, ReducibleHead>,
    /// Read by the unit tests (the top-open set is derived from it).
    #[cfg_attr(not(test), allow(dead_code))]
    deep_open: HashSet<(String, usize)>,
    /// Read by the unit tests (the harmless classes are derived from it).
    #[cfg_attr(not(test), allow(dead_code))]
    top_open: HashSet<(String, usize)>,
    /// The witnesses of every class with one parameter that is not top-open (module doc): the
    /// unscoped toolchain instances above every variable-headed one. A class without a
    /// witness has no entry.
    witnesses: HashMap<String, Vec<String>>,
}

/// The binders assigned after `seed`: `assignMVarsIn` follows the binders of each binder's type
/// (`Lean/Meta/Instances.lean:252-256`).
fn close(assigned: &mut HashSet<usize>, binders: &[Vec<usize>]) {
    let mut todo: Vec<usize> = assigned.iter().copied().collect();
    while let Some(k) = todo.pop() {
        if let Some(ts) = binders.get(k) {
            for t in ts {
                if assigned.insert(*t) {
                    todo.push(*t);
                }
            }
        }
    }
}

/// Walks the premises of `inst` in its stored order, as `computeSynthOrder` assigns binders:
/// the conclusion's binders at positions not in `deep` first, then each premise after it is
/// asked. `visit(class, position, argument, assigned)` sees every premise argument.
fn walk_premises(
    inst: &InstanceInfo,
    deep: &HashSet<(String, usize)>,
    visit: &mut PremiseVisit<'_>,
) {
    let mut assigned: HashSet<usize> = HashSet::new();
    for (i, a) in inst.concl.iter().enumerate() {
        if !deep.contains(&(inst.class.clone(), i)) {
            assigned.extend(a.v.iter().copied());
        }
    }
    close(&mut assigned, &inst.binders);
    for p in &inst.premises {
        if let Some(c) = &p.class {
            for (k, a) in p.args.iter().enumerate() {
                visit(c, k, a, &assigned);
            }
        }
        for a in &p.args {
            assigned.extend(a.v.iter().copied());
        }
        assigned.insert(p.binder);
        close(&mut assigned, &inst.binders);
    }
}

impl ClassTable {
    /// Parses the table and derives its sets.
    fn parse(text: &str) -> Result<ClassTable, String> {
        let mut classes = HashMap::new();
        let mut instances = Vec::new();
        let mut defaults = Vec::new();
        let mut reducible_types = HashMap::new();
        for (n, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let rec: Record = serde_json::from_str(line)
                .map_err(|e| format!("core.classes.jsonl line {}: {e}", n + 1))?;
            match rec {
                Record::Class {
                    name,
                    params,
                    out,
                    semi_out,
                } => {
                    classes.insert(
                        name,
                        ClassInfo {
                            params: params.len(),
                            out,
                            semi_out,
                        },
                    );
                }
                Record::Instance {
                    name,
                    class,
                    prio,
                    scoped,
                    binders,
                    concl,
                    premises,
                } => instances.push(InstanceInfo {
                    name,
                    class,
                    prio,
                    scoped,
                    binders,
                    concl,
                    premises,
                }),
                Record::DefaultInstance {
                    class,
                    instance,
                    prio,
                } => defaults.push((class, instance, prio)),
                Record::ReducibleType { name, head, class } => {
                    let h = match (head.as_str(), class) {
                        ("class", Some(c)) => ReducibleHead::Class(c),
                        _ => ReducibleHead::Variable,
                    };
                    reducible_types.insert(name, h);
                }
            }
        }
        let mut base: HashSet<(String, usize)> = HashSet::new();
        for (c, info) in &classes {
            for i in info.out.iter().chain(info.semi_out.iter()) {
                base.insert((c.clone(), *i));
            }
        }
        // `deep_open`: the least fixpoint (more open positions assign fewer binders).
        let mut deep = base.clone();
        loop {
            let before = deep.len();
            let mut add: Vec<(String, usize)> = Vec::new();
            for inst in &instances {
                walk_premises(inst, &deep, &mut |c, k, a, assigned| {
                    if a.v.iter().any(|x| !assigned.contains(x)) {
                        add.push((c.to_owned(), k));
                    }
                });
            }
            deep.extend(add);
            if deep.len() == before {
                break;
            }
        }
        // `top_open`: a premise argument headed by an unassigned binder (or a head that may
        // still reduce over one).
        let mut top = base;
        for inst in &instances {
            walk_premises(inst, &deep, &mut |c, k, a, assigned| {
                if a.variable_headed() && a.v.iter().any(|x| !assigned.contains(x)) {
                    top.insert((c.to_owned(), k));
                }
            });
        }
        let mut by_class: HashMap<&str, Vec<&InstanceInfo>> = HashMap::new();
        for inst in &instances {
            by_class.entry(inst.class.as_str()).or_default().push(inst);
        }
        let mut witnesses: HashMap<String, Vec<String>> = HashMap::new();
        for (c, info) in &classes {
            if info.params != 1 || top.contains(&(c.clone(), 0)) {
                continue;
            }
            let Some(insts) = by_class.get(c.as_str()) else {
                continue;
            };
            // The highest priority of a variable-headed instance (scoped ones too: one may be
            // open); a witness must be above it.
            let variable_top = insts
                .iter()
                .filter(|i| i.concl.first().is_none_or(Arg::variable_headed))
                .map(|i| i.prio)
                .max();
            let found: Vec<String> = insts
                .iter()
                .filter(|i| i.scoped.is_none())
                .filter(|i| variable_top.is_none_or(|v| i.prio > v))
                .map(|i| i.name.clone())
                .collect();
            if !found.is_empty() {
                witnesses.insert(c.clone(), found);
            }
        }
        Ok(ClassTable {
            classes,
            instances,
            defaults,
            reducible_types,
            deep_open: deep,
            top_open: top,
            witnesses,
        })
    }

    /// Whether the constant is a class of the toolchain (`isClass`).
    pub(crate) fn is_class(&self, name: &Name) -> bool {
        self.classes.contains_key(&name.to_string())
    }

    /// What a definition of the toolchain that `isClassExpensive?` may unfold or reduce leads
    /// to; `None`: it is no such definition, or what it leads to has a rigid head that is no
    /// class (`GD/Classes.lean`, `reducibleTypeRecord`).
    #[cfg(test)]
    pub(crate) fn reducible_type(&self, name: &Name) -> Option<&ReducibleHead> {
        self.reducible_types.get(&name.to_string())
    }

    /// **Entry 2 of step S4p**: whether an application headed by the toolchain constant `name`
    /// is no class, whatever its arguments, by `isClass?` (`Lean/Meta/Basic.lean:1602-1632`,
    /// `:1762-1794`): `name` is no class of the table, and no definition that
    /// `isClassExpensive?` (`withReducible`, `whnf`) may unfold or reduce to a class, a variable
    /// or a head that may still reduce. Every other constant gives no class: `isClassQuickConst?`
    /// answers `none` for a constant that is no definition, and `isClassExpensive?` does not
    /// unfold a definition that is not reducible, no matcher and no projection. The caller shows
    /// that `name` is a constant of the toolchain and that no `attribute [class]` given by hand
    /// may name it.
    pub(crate) fn application_is_no_class(&self, name: &Name) -> bool {
        let text = name.to_string();
        !self.classes.contains_key(&text) && !self.reducible_types.contains_key(&text)
    }

    /// Whether position `i` of class `class` is deep-open (module doc).
    #[cfg(test)]
    pub(crate) fn deep_open(&self, class: &str, i: usize) -> bool {
        self.deep_open.contains(&(class.to_owned(), i))
    }

    /// Whether position `i` of class `class` is top-open (module doc).
    #[cfg(test)]
    pub(crate) fn top_open(&self, class: &str, i: usize) -> bool {
        self.top_open.contains(&(class.to_owned(), i))
    }

    /// Whether an instance of the toolchain class `class` whose argument has a user type as head
    /// is harmless in a file where `in_force` holds for the toolchain instances (by name, as the
    /// table writes them) whose module is in the file's set (module doc; the argument in
    /// [`super::instances`]): a witness of the class is in force.
    pub(crate) fn user_head_harmless_in(
        &self,
        class: &Name,
        in_force: &dyn Fn(&str) -> bool,
    ) -> bool {
        self.witnesses
            .get(&class.to_string())
            .is_some_and(|w| w.iter().any(|i| in_force(i)))
    }

    /// [`ClassTable::user_head_harmless_in`] with every module of the table in the set (the
    /// rule of step S4p before the closure; the unit tests and the counts).
    #[cfg(test)]
    pub(crate) fn user_head_harmless(&self, class: &Name) -> bool {
        self.user_head_harmless_in(class, &|_| true)
    }

    /// The witnesses of a class (module doc), by name.
    #[cfg(test)]
    pub(crate) fn witnesses(&self, class: &str) -> &[String] {
        self.witnesses.get(class).map(Vec::as_slice).unwrap_or(&[])
    }

    /// The number of parameters of a toolchain class.
    #[cfg(test)]
    pub(crate) fn params(&self, class: &Name) -> Option<usize> {
        self.classes.get(&class.to_string()).map(|c| c.params)
    }

    /// The default instances of the table: (class, instance, priority).
    #[cfg(test)]
    pub(crate) fn default_instances(&self) -> &[(String, String, u64)] {
        &self.defaults
    }

    /// The counts of the table: classes, instances, scoped instances, harmless classes.
    #[cfg(test)]
    pub(crate) fn counts(&self) -> (usize, usize, usize, usize) {
        let scoped = self.instances.iter().filter(|i| i.scoped.is_some()).count();
        (
            self.classes.len(),
            self.instances.len(),
            scoped,
            self.witnesses.len(),
        )
    }

    /// The toolchain instances of `class` at the position `i` whose head is a binder or may
    /// still reduce to one, by name (for messages and tests).
    #[cfg(test)]
    pub(crate) fn variable_headed(&self, class: &str, i: usize) -> Vec<(&str, u64)> {
        self.instances
            .iter()
            .filter(|x| x.class == class)
            .filter(|x| x.concl.get(i).is_some_and(Arg::variable_headed))
            .map(|x| (x.name.as_str(), x.prio))
            .collect()
    }
}

/// **The modules whose instances are certainly in force** (step S4q, finding C1): the modules
/// reached from the header's imports `imports` through exported imports only (an import of a
/// file that is not a `module`, or a `public import`; `Init` is one), along the edges of
/// `graph` that are exported.
///
/// Why this set is contained in the modules whose data Lean loads, in the file itself and in
/// every importer in which the file's instances are in force (the port of `importModulesCore`,
/// [`crate::module::order`], `Lean/Environment.lean`): the top call passes `needsData` (and
/// `importAll`), so every import of the header has data; below it an import keeps `needsData`
/// when it is exported (or `import all`). In an importer `F`, the file `M`'s instances are in
/// force only when `M` has data there, and then every exported import of `M` has data too, and
/// so on along exported edges. Left out (the wide side): the file's own private imports and
/// what `import all` adds, which an importer that is a `module` does not load. So a narrowing
/// decided with this set holds in the file and in every importer
/// ([`ClassTable::user_head_harmless_in`] is monotone in the set): the summary's
/// `foreign_instances`, written with the writer's set, stays true at every reader, and no
/// record of the summaries changes.
pub(crate) fn exported_closure(
    imports: &[crate::module::Import],
    graph: &dyn crate::module::ImportGraph,
) -> HashSet<Name> {
    let mut seen: HashSet<Name> = HashSet::new();
    let mut todo: Vec<Name> = imports
        .iter()
        .filter(|i| i.is_exported)
        .map(|i| i.module.clone())
        .collect();
    while let Some(m) = todo.pop() {
        if seen.contains(&m) {
            continue;
        }
        if let Some(next) = graph.imports_of(&m) {
            todo.extend(
                next.iter()
                    .filter(|i| i.is_exported && !seen.contains(&i.module))
                    .map(|i| i.module.clone()),
            );
        }
        seen.insert(m);
    }
    seen
}

/// The toolchain's table, parsed once; `None` when the shipped data does not parse (a defect
/// the unit tests catch; the callers then narrow nothing: the wide side).
pub(crate) fn toolchain() -> Option<&'static ClassTable> {
    static CELL: OnceLock<Option<ClassTable>> = OnceLock::new();
    CELL.get_or_init(|| ClassTable::parse(CORE_CLASSES).ok())
        .as_ref()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> &'static ClassTable {
        match toolchain() {
            Some(t) => t,
            None => panic!(
                "the shipped class table does not parse: {:?}",
                ClassTable::parse(CORE_CLASSES).err()
            ),
        }
    }

    #[test]
    fn the_shipped_table_parses_with_its_counts() {
        let (classes, instances, scoped, _) = table().counts();
        assert_eq!((classes, instances, scoped), (447, 11_468, 78));
        assert_eq!(table().default_instances().len(), 47);
        assert!(table().is_class(&Name::dotted("Repr")));
        assert!(!table().is_class(&Name::dotted("Nat")));
        assert!(!table().is_class(&Name::dotted("DecidableEq")));
        // `outParam` (`Init/Prelude.lean`): `@[reducible] def outParam (α : Sort u) := α`.
        assert_eq!(
            table().reducible_type(&Name::dotted("outParam")),
            Some(&ReducibleHead::Variable)
        );
    }

    #[test]
    fn open_positions_follow_leans_records() {
        let t = table();
        // `HAndThen`'s third parameter is an out-parameter (`Init/Prelude.lean:1599`).
        assert!(t.top_open("HAndThen", 2));
        // `Coe`'s first parameter is a semi-out-parameter (`Init/Coe.lean:131`); its second
        // is asked with an unassigned binder by `instCoeTCOfCoe` (`[Coe β γ] [CoeTC α β] :
        // CoeTC α γ`, `Init/Coe.lean:147`: β is the answer of the first premise, but γ comes
        // from the conclusion's second position, which the chain opens).
        assert!(t.top_open("Coe", 0));
        assert!(t.top_open("Coe", 1));
        assert!(!t.top_open("Repr", 0));
        assert!(!t.top_open("SizeOf", 0));
        assert!(t.deep_open("Coe", 0));
    }

    #[test]
    fn harmless_classes_are_the_one_parameter_rigid_ones() {
        let t = table();
        for c in [
            "Repr",
            "ToString",
            "SizeOf",
            "Lean.Widget.ToModule",
            "Lean.ToJson",
        ] {
            assert!(t.user_head_harmless(&Name::dotted(c)), "{c}");
        }
        // `Inhabited`: variable-headed toolchain instances at its top priority
        // (`instInhabitedOfMonad`, `Init/Prelude.lean`); `Coe`, `OfNat`, `HAndThen`: several
        // parameters; `BEq`, `Hashable`: top-open.
        for c in [
            "Inhabited",
            "Nonempty",
            "Coe",
            "OfNat",
            "HAndThen",
            "BEq",
            "Hashable",
        ] {
            assert!(!t.user_head_harmless(&Name::dotted(c)), "{c}");
        }
        // `SizeOf`: the only variable-headed instance is `instSizeOfDefault` at priority
        // `low` (`Init/SizeOf.lean:53`), below the rigid ones at the default priority.
        assert_eq!(
            t.variable_headed("SizeOf", 0),
            vec![("instSizeOfDefault", 100)]
        );
        assert_eq!(t.params(&Name::dotted("SizeOf")), Some(1));
    }

    /// Step S4q, finding C1: the narrowing is decided in the file's set of modules. Expected
    /// figures from the independent model `handover/w11-s4q-work/model/closure_rule.py`
    /// (105 classes with a witness over the whole table, the set step S4p narrowed).
    #[test]
    fn witnesses_decide_in_the_files_set() {
        let t = table();
        assert_eq!(t.counts().3, 105);
        // `AndThen` (`Init/Prelude.lean`): its toolchain instances are all outside `Init`
        // (`Lean.Parser.instAndThenParser`, ...): nothing narrows it in `closure(Init)`.
        assert!(t
            .witnesses("AndThen")
            .contains(&"Lean.Parser.instAndThenParser".to_owned()));
        assert!(t.user_head_harmless(&Name::dotted("AndThen")));
        assert!(!t.user_head_harmless_in(&Name::dotted("AndThen"), &|_| false));
        assert!(t.user_head_harmless_in(&Name::dotted("AndThen"), &|i| {
            i == "Lean.Parser.instAndThenParser"
        }));
        // `SizeOf`: the variable-headed `instSizeOfDefault` (priority `low`) is no witness.
        assert!(!t.witnesses("SizeOf").is_empty());
        assert!(!t
            .witnesses("SizeOf")
            .contains(&"instSizeOfDefault".to_owned()));
        // `Lean.Meta.Sym.Arith.MonadRing`: the variable-headed `instMonadRingOfMonadLift` at
        // 1000 in the class's module; only the rigid instance above it (10000, in
        // `Lean.Meta.Sym.Arith.Norm`) is a witness.
        assert_eq!(
            t.witnesses("Lean.Meta.Sym.Arith.MonadRing"),
            &["Lean.Meta.Sym.Arith.instMonadRingNormM".to_owned()][..]
        );
        // The set follows exported edges only.
        let imp = |m: &str, e: bool| crate::module::Import {
            is_exported: e,
            ..crate::module::Import::plain(Name::dotted(m))
        };
        let mut g: HashMap<Name, Vec<crate::module::Import>> = HashMap::new();
        g.insert(Name::dotted("A"), vec![imp("B", true), imp("C", false)]);
        g.insert(Name::dotted("B"), vec![imp("D", true)]);
        g.insert(Name::dotted("C"), vec![imp("E", true)]);
        let s = exported_closure(&[imp("A", true), imp("P", false)], &g);
        let mut got: Vec<String> = s.iter().map(|n| n.to_string()).collect();
        got.sort();
        assert_eq!(got, vec!["A", "B", "D"]);
    }

    /// Entry 2 of step S4p: which toolchain heads the table shows no class whatever their
    /// arguments (real Lean on `handover/w11-s4p-work/probes/entry2/SvLocal.lean`).
    #[test]
    fn application_heads_follow_is_class() {
        let t = table();
        // An inductive type, a structure, a definition that is not reducible (section H), a
        // reducible definition whose unfolding has a rigid head that is no class.
        for c in [
            "Nat",
            "String",
            "List",
            "Lean.TSyntax",
            "Lean.PrefixTree",
            "Lean.Syntax.Ident",
        ] {
            assert!(t.application_is_no_class(&Name::dotted(c)), "{c}");
        }
        // A class; `outParam` (a variable head, section D); a class projection (`stuck`: a
        // concrete instance may reduce it to a class).
        for c in [
            "AndThen",
            "Inhabited",
            "outParam",
            "Inhabited.default",
            "DecidableEq",
        ] {
            assert!(!t.application_is_no_class(&Name::dotted(c)), "{c}");
        }
        assert_eq!(
            t.reducible_type(&Name::dotted("DecidableEq")),
            Some(&ReducibleHead::Class("Decidable".to_owned()))
        );
    }
}
