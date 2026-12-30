//! **The coercions between the types of quoted syntax** (step S4w, part B, entry S4w-90).
//!
//! `quoteSyntax` writes `@TSyntax.raw ks t` for an antiquotation `$t`, `ks` the kinds of the
//! place (`Lean/Elab/Quotation.lean`, lines 137-138), and `t` has a type of its own: a pattern
//! variable `TSyntax k`, `k` the kind its macro argument has ([`super::macro_arg::variable_type`]).
//! Where the two differ Lean looks for a coercion, and where there is none the whole
//! `macro_rules` is refused (real Lean: `p11_type_category`, `p11_type_many`, `p11_type_sep_by`).
//!
//! The instances are data: `data/core.syntax-coercions.tsv`
//! ([`crate::grammar::embedded::CORE_SYNTAX_COERCIONS`], printed by
//! `tools/lean-grammar-dump/syntax_coercions.lean`), one line for each instance between two types
//! of syntax, with what it makes of the syntax: most keep it, `ident` to `declId` puts a node
//! around it; and with the modules of the constants that a macro calls which uses it: a `module`
//! file has to import these for compile time ([`Instance::runs`]). Its other lines name what
//! every coercion passes through ([`chain`]). The instances whose types are variables are the
//! rules of this module (`Init/Meta/Defs.lean`; they call constants of `Init` only, a test of the
//! table):
//!
//! | instance | here |
//! |---|---|
//! | `TSyntax k` to `TSyntax (k :: ks)`, `TSyntax ks` to `TSyntax (k' :: ks)` (lines 463-467) | a kind reaches every list that holds it, a list every list that ends in it ([`coerce`]) |
//! | `TSyntaxArray k` to `TSyntaxArray k'` over `TSyntax k` to `TSyntax k'` | element by element ([`super::macro_types`]) |
//! | `TSepArray k sep` to `TSyntaxArray k` and back | the separators go, and others come: not followed, the caller's gap |
//! | `TSyntax ks` to `Syntax`, `Syntax` to `TSyntax rawStx` | no template has a place of the kind `rawStx`: not followed |
//! | the scoped ones of `Lean.TSyntax.Compat` | any kind to any other, the syntax kept, where the namespace is open ([`InForce::compat`]) |
//!
//! Instances from outside the toolchain are not asked here: a macro in a file where one is in
//! force is a gap of the plain elaboration context already (`frontend::plain`).

use crate::grammar::embedded::CORE_SYNTAX_COERCIONS;
use crate::name::Name;
use crate::syntax::Syntax;
use std::collections::HashMap;
use std::sync::OnceLock;

/// An instance `Coe (TSyntax from) (TSyntax to)`.
#[derive(Clone, Debug)]
struct Coercion {
    to: Vec<Name>,
    /// What it makes of the syntax `x`; `None`: the same syntax.
    tree: Option<Syntax>,
    instance: Instance,
}

/// An instance of the toolchain, as the driver is asked whether it is in force ([`InForce`]).
#[derive(Clone, Debug)]
pub(crate) struct Instance {
    /// The module that declares it.
    pub(crate) module: Name,
    pub(crate) name: Name,
    /// The modules of the constants that a definition calls where the elaborator has put the
    /// coercion. `expandCoe` (`Lean/Meta/Coe.lean`) unfolds the instance, so these are the
    /// constants of its body, and the instance itself is none of them.
    pub(crate) runs: Vec<Name>,
}

/// The shipped table.
#[derive(Debug, Default)]
struct Table {
    /// The instances of the toolchain by the kind they start from.
    by_kind: HashMap<Name, Vec<Coercion>>,
    chain: Vec<Instance>,
}

/// The shipped table; `None` when it does not parse (a defect the unit tests catch: then no kind
/// coerces to another, the wide side).
fn toolchain() -> Option<&'static Table> {
    static CELL: OnceLock<Option<Table>> = OnceLock::new();
    CELL.get_or_init(|| parse(CORE_SYNTAX_COERCIONS)).as_ref()
}

/// What `expandCoe` (`Lean/Meta/Coe.lean`) unfolds beside the instance between the two types, each
/// with its module: the constants tagged `coe_decl` (the function of each class), the instances that
/// make a chain (`Init/Coe.lean`), and those whose types of syntax are variables. One that stays
/// folded keeps the instances in its arguments folded.
pub(crate) fn chain() -> &'static [Instance] {
    toolchain().map_or(&[], |t| &t.chain)
}

/// Whether `expandCoe` has to unfold `constant` for some coercion between types of syntax.
pub(crate) fn unfolds(constant: &Name) -> bool {
    let between = toolchain().into_iter().flat_map(|t| t.by_kind.values());
    let mut between = between.flatten().map(|c| &c.instance);
    between.any(|i| i.name == *constant) || chain().iter().any(|i| i.name == *constant)
}

/// The first column of the table: a class of coercions, or the tag of their functions.
const CLASSES: [&str; 11] = [
    "Coe", "CoeOut", "CoeTail", "CoeHead", "CoeDep", "CoeT", "CoeTC", "CoeOTC", "CoeHTC",
    "CoeHTCT", "coe_decl",
];

/// The lines with two lists of written kinds, and those with a variable; the others are the rules
/// of the module. A line of another form is refused.
fn parse(text: &str) -> Option<Table> {
    let mut table = Table::default();
    for line in text.lines() {
        let [class, from, to, tree, module, name, runs] = line.split('\t').collect::<Vec<_>>()[..]
        else {
            return None;
        };
        let syntax = |ty: &str| ty == "*" || ty.contains("Syntax") || ty.contains("SepArray");
        if !CLASSES.contains(&class) || !syntax(from) || !syntax(to) {
            return None;
        }
        let instance = Instance {
            module: Name::from_lean_string(module).ok()?,
            name: Name::from_lean_string(name).ok()?,
            runs: runs
                .split(' ')
                .filter(|m| *m != "-")
                .map(|m| Name::from_lean_string(m).ok())
                .collect::<Option<_>>()?,
        };
        let tree = match tree {
            "-" => {
                if from.contains('*') || to.contains('*') {
                    table.chain.push(instance);
                }
                continue;
            }
            "=" => None,
            tree => Some(crate::canon::read_tree_strict(tree).ok()?),
        };
        let kinds = |ty: &str| -> Option<Vec<Name>> {
            let kinds = ty.strip_prefix("TSyntax ")?.split(' ');
            kinds.map(|k| Name::from_lean_string(k).ok()).collect()
        };
        let [from] = &kinds(from)?[..] else {
            return None;
        };
        table
            .by_kind
            .entry(from.clone())
            .or_default()
            .push(Coercion {
                to: kinds(to)?,
                tree,
                instance,
            });
    }
    Some(table)
}

/// Which instances the elaborator of a file may find.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Force {
    /// Certainly in force.
    Yes,
    /// It may be: no answer rests on it, and one it could change is none.
    Maybe,
    /// Not in force: its module is not imported.
    No,
}

/// What is in force where a macro is defined.
pub(crate) struct InForce<'a> {
    /// Whether a macro defined there may use this instance.
    pub(crate) instance: &'a dyn Fn(&Instance) -> Force,
    /// The scoped instances of `Lean.TSyntax.Compat`.
    pub(crate) compat: bool,
}

/// What a coercion makes of the syntax.
#[derive(Clone, Debug)]
pub(crate) enum Coerced {
    /// The same syntax.
    Same,
    /// This tree, the syntax in the place of the identifier `x` ([`fill`]).
    Tree(Syntax),
}

/// **`TSyntax from` (`None`: `Syntax`) to `TSyntax to`** as Lean's instance search does it (`CoeT`: a chain of
/// instances of `Coe`, any length): `None` where the port cannot show that a chain exists and
/// that every one that may exist gives the same syntax. The search follows each chain without a
/// repeated kind: a longer one makes nothing new of the syntax but its own nodes twice, and the
/// table has no cycle (a unit test).
pub(crate) fn coerce(from: Option<&Name>, to: &[Name], force: &InForce<'_>) -> Option<Coerced> {
    // Each result with whether a chain of certain instances gives it.
    let mut results: Vec<(Option<Syntax>, bool)> = Vec::new();
    let mut add = |tree: Option<Syntax>, certain: bool| {
        let same = |r: &Option<Syntax>| match (r, &tree) {
            (None, None) => true,
            (Some(a), Some(b)) => super::cmd_macro::same_tree(a, b),
            _ => false,
        };
        match results.iter_mut().find(|(r, _)| same(r)) {
            Some((_, c)) => *c |= certain,
            None => results.push((tree, certain)),
        }
    };
    if force.compat {
        add(None, true);
    }
    let table = toolchain();
    let start = from.map(|k| (k.clone(), None, true, Vec::new()));
    let mut todo: Vec<(Name, Option<Syntax>, bool, Vec<Name>)> = start.into_iter().collect();
    while let Some((kind, tree, certain, before)) = todo.pop() {
        if to.contains(&kind) {
            add(tree.clone(), certain);
        }
        for c in table
            .and_then(|t| t.by_kind.get(&kind))
            .into_iter()
            .flatten()
        {
            let certain = match (force.instance)(&c.instance) {
                Force::Yes => certain,
                Force::Maybe => false,
                Force::No => continue,
            };
            let made = match (&c.tree, &tree) {
                (None, _) => tree.clone(),
                (Some(outer), None) => Some(outer.clone()),
                (Some(outer), Some(inner)) => Some(fill(outer, inner)),
            };
            match &c.to[..] {
                [next] if *next != kind && !before.contains(next) => {
                    let mut before = before.clone();
                    before.push(kind.clone());
                    todo.push((next.clone(), made, certain, before));
                }
                [_] => {}
                list if to.ends_with(list) => add(made, certain),
                _ => {}
            }
        }
    }
    match <[_; 1]>::try_from(results) {
        Ok([(None, true)]) => Some(Coerced::Same),
        Ok([(Some(tree), true)]) => Some(Coerced::Tree(tree)),
        _ => None,
    }
}

/// `tree` with `value` in the place of the identifier `x`, the only identifier the table's trees
/// have.
pub(crate) fn fill(tree: &Syntax, value: &Syntax) -> Syntax {
    match tree {
        Syntax::Ident(_) => value.clone(),
        Syntax::Node(node) => {
            let args = node.args.iter().map(|a| fill(a, value)).collect();
            Syntax::mk_node(node.kind.clone(), args)
        }
        Syntax::Atom(_) | Syntax::Missing => tree.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn n(s: &str) -> Name {
        Name::dotted(s)
    }

    fn ask(from: &str, to: &[&str], force: &InForce<'_>) -> Option<String> {
        let to: Vec<Name> = to.iter().map(|k| n(k)).collect();
        coerce(Some(&n(from)), &to, force).map(|c| match c {
            Coerced::Same => "=".to_owned(),
            Coerced::Tree(t) => crate::canon::print(&t),
        })
    }

    /// The table parses, its general instances are the ones the module's rules stand for, and no
    /// chain comes back to its kind.
    #[test]
    fn the_table_is_the_one_the_rules_are_written_for() {
        let table = &toolchain().expect("the shipped table").by_kind;
        assert_eq!(table.values().map(Vec::len).sum::<usize>(), 61);
        let general: Vec<String> = CORE_SYNTAX_COERCIONS
            .lines()
            .map(|l| l.split('\t').collect::<Vec<_>>())
            .filter(|c| c[3] == "-" && c[1] != "*")
            .map(|c| c[..3].join(" | "))
            .collect();
        assert_eq!(
            general,
            [
                "Coe | Syntax | TSyntax rawStx",
                "Coe | TSyntax * | TSyntax * *..",
                "Coe | TSyntax *.. | TSyntax * *..",
                "Coe | TSyntax Lean.Doc.Parser.document | TSyntaxArray Lean.Doc.Parser.block",
                "Coe | TSyntaxArray *.. | TSepArray *..",
                "Coe | TSyntaxArray *.. | TSyntaxArray *..",
                "CoeDep | TSyntax term | TSyntax ident",
                "CoeOut | TSepArray *.. | SepArray",
                "CoeOut | TSepArray *.. | TSyntaxArray *..",
                "CoeOut | TSyntax *.. | Syntax",
                "CoeOut | TSyntaxArray *.. | Array Syntax",
            ]
        );
        // What a coercion calls outside `Init`: the four of `rcases` patterns and Lake's private one.
        let outside: Vec<&Name> = table
            .values()
            .flatten()
            .flat_map(|c| &c.instance.runs)
            .filter(|m| !m.to_string().starts_with("Init."))
            .collect();
        assert_eq!(outside, [&n("Lean.Hygiene"); 5]);
        for start in table.keys() {
            let mut todo = vec![start];
            let mut steps = 0;
            while let Some(k) = todo.pop() {
                steps += 1;
                assert!(steps < 1000, "a cycle from {start}");
                let next = table.get(k).into_iter().flatten();
                todo.extend(next.filter_map(|c| c.to.first().filter(|_| c.to.len() == 1)));
            }
        }
    }

    /// What every coercion passes through: the function of each class, the instances between two
    /// variables, and the general ones between types of syntax; a line of another form is refused.
    #[test]
    fn the_table_names_what_every_coercion_unfolds() {
        let count = |module: &str| chain().iter().filter(|i| i.module == n(module)).count();
        assert_eq!(count("Init.Coe"), 31);
        assert_eq!(count("Init.Meta.Defs") + count("Init.Notation"), 8);
        assert_eq!(chain().len(), 39);
        for name in ["CoeT.coe", "instCoeTOfCoeHTCT", "Lake.instCoeHoleTerm"] {
            assert!(unfolds(&n(name)), "{name}");
        }
        assert!(!unfolds(&n("Lean.Macro")));
        let line = "Coe\tTSyntax ident\tTSyntax term\t=\tInit.Meta.Defs\ti\t-";
        assert!(parse(line).is_some());
        for (old, new) in [
            ("Coe\t", "CoeX\t"),
            ("\t-", ""),
            ("TSyntax ident", "Nat"),
            ("=", "("),
        ] {
            assert!(parse(&line.replacen(old, new, 1)).is_none(), "{new}");
        }
    }

    #[test]
    fn a_chain_is_followed_and_what_it_makes_is_the_syntax() {
        let init = |i: &Instance| {
            if i.module == n("Init.Meta.Defs") {
                Force::Yes
            } else {
                Force::No
            }
        };
        let all = |_: &Instance| Force::Yes;
        let (init, all) = (
            InForce {
                instance: &init,
                compat: false,
            },
            InForce {
                instance: &all,
                compat: false,
            },
        );
        let same = Some("=".to_owned());
        assert_eq!(ask("ident", &["ident"], &init), same);
        assert_eq!(ask("ident", &["term"], &init), same);
        assert_eq!(ask("ident", &["hole", "ident"], &init), same);
        assert_eq!(ask("str", &["Lean.Parser.Term.funBinder"], &init), same);
        assert_eq!(ask("term", &["ident"], &all), None);
        assert_eq!(ask("term", &["str"], &all), None);
        let decl_id = Some("(Lean.Parser.Command.declId x [])".to_owned());
        assert_eq!(
            ask("ident", &["Lean.Parser.Command.declId"], &init),
            decl_id
        );
        // Two steps, each with a node of its own.
        assert_eq!(
            ask("ident", &["Lean.Parser.Tactic.rcasesPatMed"], &all),
            Some("(Lean.Parser.Tactic.rcasesPatMed [(Lean.Parser.Tactic.rcasesPat.one x)])".into())
        );
        assert_eq!(
            ask("ident", &["Lean.Parser.Tactic.rcasesPatMed"], &init),
            None
        );
        // An instance whose target is a list.
        let binder = [
            "ident",
            "Lean.Parser.Term.hole",
            "Lean.Parser.Term.bracketedBinder",
        ];
        assert_eq!(ask("Lake.binder", &binder, &all), same);
        assert_eq!(ask("Lake.binder", &binder[..2], &all), None);
    }

    /// An instance that may be in force shows nothing, and two chains that differ show nothing.
    #[test]
    fn what_may_be_in_force_decides_nothing() {
        let maybe = |i: &Instance| {
            if i.module == n("Init.Meta.Defs") {
                Force::Maybe
            } else {
                Force::No
            }
        };
        let maybe = InForce {
            instance: &maybe,
            compat: false,
        };
        assert_eq!(ask("ident", &["term"], &maybe), None);
        assert_eq!(ask("ident", &["ident"], &maybe), Some("=".to_owned()));
        let all = |_: &Instance| Force::Yes;
        let compat = InForce {
            instance: &all,
            compat: true,
        };
        assert_eq!(ask("term", &["ident"], &compat), Some("=".to_owned()));
        assert_eq!(ask("ident", &["Lean.Parser.Command.declId"], &compat), None);
    }
}
