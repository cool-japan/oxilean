//! **The targets of an `export` as a set against the list** (step S4w,
//! [`super::super::targets`]): with every `export` keeping a set, all readers answer as the list
//! algorithm did, and each set is the list.

use super::*;
use crate::env::decls::AliasTargets;
use crate::env::names::Declarations;

/// Called for every set a tracker with the list beside it keeps: the set has the names of the
/// list and no other, asked and enumerated.
pub(in crate::env::context) fn the_set_is_the_list(targets: &dyn AliasTargets) {
    let mut list = BTreeSet::new();
    let _ = targets.each(&mut |n| {
        list.insert(n);
        ControlFlow::Continue(())
    });
    let set = targets.set();
    let named = set.names_up_to(usize::MAX).unwrap_or_default();
    let missing: Vec<&Name> = list.difference(&named).collect();
    let more: Vec<&Name> = named.difference(&list).collect();
    assert!(
        missing.is_empty() && more.is_empty(),
        "missing {missing:?}, more {more:?}"
    );
    for n in list
        .iter()
        .flat_map(|n| near(n).into_iter().chain([n.clone()]))
    {
        assert_eq!(set.holds(&n), list.contains(&n), "{n}");
    }
}

thread_local! {
    /// How many aliases an importer read as a set, and how many of those the producer walks in
    /// another order than the importer.
    static IMPORTED: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

/// The importer of a module with a set (its summary written and read back) has the aliases, the
/// order of their targets, and the constants an identifier touches of one that was given the
/// list.
pub(in crate::env::context) fn the_importer_reads_the_list(of: &FileDecls) {
    use crate::env::context::targets::followed;
    use crate::frontend::summary::{ModuleSummary, SummaryExport, SummaryExportSet};
    let importer = |limit: usize| {
        let (listed, sets) = of.own.possible_aliases_for_summary(limit);
        let mut s = ModuleSummary::new(Name::dotted("Text"), false);
        let pair = |(alias, target)| SummaryExport { alias, target };
        s.possible_exports = listed.into_iter().map(pair).collect();
        let set = |(alias, targets)| SummaryExportSet { alias, targets };
        s.possible_export_sets = sets.into_iter().map(set).collect();
        let s = ModuleSummary::from_json(&s.to_json().expect("written")).expect("read");
        let mut index = ModuleDecls::new();
        let m = index.intern(&s.module);
        for (alias, target) in of.own.alias_pairs() {
            index.add_alias(m, alias.clone(), target.clone());
        }
        for e in s.possible_exports {
            index.add_possible_alias(m, e.alias, e.target);
        }
        for e in s.possible_export_sets {
            index.add_possible_alias_set(m, e.alias, e.targets);
        }
        FileDecls {
            imported: crate::env::decls::ImportedDecls::new(Arc::new(index), &|_| ModuleView::All),
            main_module: Name::dotted("Importer"),
            ..FileDecls::default()
        }
    };
    let (list, set) = (importer(usize::MAX), importer(0));
    let keys: BTreeSet<&Name> = list.alias_keys().collect();
    assert_eq!(keys, set.alias_keys().collect::<BTreeSet<_>>());
    for alias in keys {
        let expected = list.lean_view(false).aliases(alias, false);
        assert_eq!(set.lean_view(false).aliases(alias, false), expected);
        let (mut seen, mut order) = (IMPORTED.get(), Vec::new());
        if !set.possible_alias_sets(alias).is_empty() {
            seen.0 += 1;
            let _ = of.lean_view(false).each_alias(alias, &mut |t| {
                order.push(t);
                ControlFlow::Continue(())
            });
            seen.1 += usize::from(order != expected);
            IMPORTED.set(seen);
        }
        let touched = |d: &FileDecls| {
            let (mut names, sets) = followed(d, false, vec![alias.clone()], false, &|_| false);
            for s in sets {
                names.extend(s.names_up_to(usize::MAX).unwrap_or_default());
            }
            // The caller touches the name it starts from itself (`note_touched_constants`); an
            // alias can stand for its own name.
            names.push(alias.clone());
            names.into_iter().collect::<BTreeSet<Name>>()
        };
        assert_eq!(touched(&set), touched(&list), "touched through {alias}");
    }
}

/// Says which sequence a panic inside a command belongs to.
struct Seed(u64);

impl Drop for Seed {
    fn drop(&mut self) {
        if std::thread::panicking() {
            println!("in the sequence of seed {}", self.0);
        }
    }
}

/// `words` with an `export` in place of some other commands, every one kept as a set.
/// `least`: how many exports are met at least.
pub(super) fn kept_as_sets(
    words: &Words,
    seeds: std::ops::RangeInclusive<u64>,
    prepare: &dyn Fn(ContextTracker) -> ContextTracker,
    least: usize,
) {
    let mut met = Met::default();
    let count = usize::try_from(seeds.end() - seeds.start()).expect("a count");
    for seed in seeds {
        let _seed = Seed(seed);
        let set = |t: ContextTracker| {
            let mut t = prepare(t);
            t.possible_opens.listed = Some(0);
            t
        };
        let began = std::time::Instant::now();
        sequence(seed, words, &set, &mut met);
        if began.elapsed().as_secs() > 1 {
            println!("seed {seed}: {} ms", began.elapsed().as_millis());
        }
    }
    let (imported, reordered) = IMPORTED.take();
    println!("{met:?}, imported {imported}, in another order {reordered}");
    // The order an importer needs is not the producer's: the comparison above sees it.
    assert!(
        least == 0 || (imported >= count / 5 && reordered >= count / 20),
        "{imported} {reordered}"
    );
    assert!(met.exports >= least, "{met:?}");
}

#[test]
fn every_reader_answers_as_the_list_did_with_export_sets() {
    kept_as_sets(&WORDS, 1..=40, &|t| t, 100);
}

#[test]
fn every_reader_answers_as_the_list_did_with_export_sets_and_numbers() {
    kept_as_sets(&NUMBERS, 1..=40, &|t| t, 100);
}

#[test]
fn every_reader_answers_as_the_list_did_with_export_sets_below_doubtful_names() {
    kept_as_sets(&CONES, 1..=40, &with_kinds, 100);
}

#[test]
#[ignore = "long: run in release"]
fn every_reader_answers_as_the_list_did_with_export_sets_long() {
    kept_as_sets(&WORDS, 1..=200, &|t| t, 100);
    kept_as_sets(&NUMBERS, 1..=200, &|t| t, 100);
    kept_as_sets(&CONES, 1..=200, &with_kinds, 100);
}

/// An `export` whose namespace has the name an open declaration hides (`resolveOpenDecls`
/// compares the whole name `S ++ N ++ x`, which the random sequences never write): the hidden
/// name is no target through that entry, with the list beside it.
fn exported_after_hiding(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    for hidden in ["W.N1.x", "W.N3.N1.x", "N1.x"] {
        let mut t = prepare(opened(0, true));
        t.possible_opens.listed = Some(0);
        t.elaborate(&open(&format!(
            "(Lean.Parser.Command.openHiding N2 \"hiding\" [{hidden}])"
        )));
        t.elaborate(&open(&simple("N3")));
        // Compared with the list as it is kept (`the_set_is_the_list`).
        t.elaborate(&command("export", "\"export\" N1 \"(\" [x] \")\""));
        let sets = t.decls.possible_alias_sets(&name("x"));
        assert_eq!(sets.len(), 1);
        let through = |o: &str, d: &str| sets[0].holds(&name(&format!("{o}.{d}")));
        for d in ["W.N1.x", "W.N3.N1.x"] {
            assert_eq!(through("W.N2", d), d != hidden, "{d}, {hidden} hidden");
            assert!(through("W.N3", d), "{d}, {hidden} hidden");
        }
    }
}

#[test]
fn a_hidden_name_is_no_target() {
    exported_after_hiding(&|t| t);
}

/// The work of an `export` after 25 opened namespaces: the walk stops at the limit and the set
/// has a few states per step (before step S4w 2^25 namespaces times 2^25 open declarations).
#[test]
fn an_export_does_not_double() {
    let states = |k: usize| {
        let mut t = opened(k, false);
        t.elaborate(&command("export", "\"export\" N1 \"(\" [x] \")\""));
        // The first set of a file is tried behind twelve times the limit (first_attempt).
        assert!(
            t.possible_opens_report().largest_export <= 12 * 4_096,
            "{k}"
        );
        let alias = t.curr_namespace().append(&name("x"));
        let sets = t.decls.possible_alias_sets(&alias);
        assert_eq!(sets.len(), 1, "{k} opens");
        assert!(sets[0].names_up_to(4_096).is_none());
        let json = serde_json::to_string(sets[0]).expect("JSON");
        json.len()
    };
    let (small, large) = (states(12), states(25));
    println!("{small} and {large} bytes");
    assert!(large < 4 * small, "{small} and {large} bytes");
}

/// The possible targets of `alias` in the file of `t`, listed and in sets.
fn possible_targets(t: &ContextTracker, alias: &Name) -> BTreeSet<Name> {
    let own = &t.decls.own;
    let listed = own.possible_alias_pairs().filter(|(a, _)| *a == alias);
    let mut out: BTreeSet<Name> = listed.map(|(_, target)| target.clone()).collect();
    for s in t.decls.possible_alias_sets(alias) {
        out.extend(s.names_up_to(usize::MAX).unwrap_or_default());
    }
    out
}

/// An `export` that goes through an alias another module wrote as a set asks its names again:
/// what put them in doubt in that module can be hidden from this one (a private import), for all
/// of them, for some or for none. Each time it finds what it finds with the same alias listed.
#[test]
fn the_set_of_another_module_is_asked_again() {
    let mut producer = opened(4, false);
    producer.possible_opens.listed = Some(0);
    producer.elaborate(&command("export", "\"export\" N1 \"(\" [x] \")\""));
    let (_, sets) = producer.decls.own.possible_aliases_for_summary(0);
    let [(alias, set)] = sets.as_slice() else {
        panic!("one set: {sets:?}");
    };
    assert_eq!(*alias, name("x"));
    let whole = set.names_up_to(usize::MAX).expect("all names");
    let written: Vec<String> = whole.iter().map(ToString::to_string).collect();
    let listed: Vec<(&str, &str)> = written.iter().map(|t| ("N2.q", t.as_str())).collect();
    let mut found = Vec::new();
    for rewritten in [&["W"][..], &["W.N3"], &["W.N3.N1.x"], &["N1.x"], &[]] {
        let importer = |as_set: bool| {
            let mut t = tracker(&World {
                tool_namespaces: &SPACES,
                tool_constants: &["N1.x"],
                rewritten,
                possible_aliases: if as_set { &[] } else { &listed },
                ..World::default()
            });
            if as_set {
                let mut index = ModuleDecls::new();
                let (tool, text) = (Name::dotted("Tool"), Name::dotted("Text"));
                let (a, b) = (index.intern(&tool), index.intern(&text));
                let flags = DeclFlags {
                    protected: false,
                    exported: true,
                };
                index.add_const(a, name("N1.x"), flags);
                index.add_possible_alias_set(b, name("N2.q"), set.clone());
                t.decls.imported =
                    crate::env::decls::ImportedDecls::new(Arc::new(index), &|_| ModuleView::All);
            }
            t.possible_opens.listed = Some(0);
            t.elaborate(&command("export", "\"export\" N2 \"(\" [q] \")\""));
            assert_eq!(
                t.decls.possible_alias_sets(&name("N2.q")).len(),
                usize::from(as_set)
            );
            possible_targets(&t, &name("q"))
        };
        let (with_list, with_set) = (importer(false), importer(true));
        assert_eq!(with_set, with_list, "{rewritten:?} known here");
        found.push(with_set.intersection(&whole).count());
    }
    println!("{found:?} of {}", whole.len());
    // All names of the set are in doubt here, some, or none (a definition is not in doubt itself).
    assert!(found[0] == whole.len() && 0 < found[1] && found[1] < found[0] && found[4] == 0);
}

/// Every kept moment of an `export` holds those before it: they are taken down one by one.
#[test]
fn many_export_sets_one_after_the_other() {
    let mut t = opened(1, false);
    t.possible_opens.listed = Some(0);
    for i in 0..3_000 {
        t.elaborate(&command(
            "export",
            &format!("\"export\" N1 \"(\" [x{i}] \")\""),
        ));
    }
    assert!(t.possible_opens_report().sets >= 3_000);
    drop(t);
}

#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_faults_of_the_sets_are_seen() {
    let red = |fault: TrackerFault| {
        (1..=40).any(|seed| {
            std::panic::catch_unwind(|| {
                let set = |t: ContextTracker| {
                    let mut t = t.with_fault(fault);
                    t.possible_opens.listed = Some(0);
                    t
                };
                sequence(seed, &WORDS, &set, &mut Met::default());
            })
            .is_err()
        })
    };
    assert!(!red(TrackerFault::None));
    let hiding = |fault: TrackerFault| {
        std::panic::catch_unwind(|| exported_after_hiding(&|t| t.with_fault(fault))).is_err()
    };
    assert!(!hiding(TrackerFault::None));
    assert!(hiding(TrackerFault::TargetsHidingIgnored));
    assert!(red(TrackerFault::TargetsPrivateDropped));
}
