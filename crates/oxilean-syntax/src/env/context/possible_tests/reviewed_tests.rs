//! **The findings of the two reviews of step S4w, part A** ([`super::super::targets`],
//! [`super::super::record`]): sequences whose words meet, which the random words of the
//! first differential tests never made, and the inputs of each finding by themselves.

use super::targets_tests::kept_as_sets;
use super::*;
use crate::env::context::targets::{GivenUpWork, GIVEN_UP_WORK};
use crate::env::generated::TargetSet;
use crate::env::names::Declarations;

/// `P.Q.foo` with `foo_iff`, `eq_1` and `congr_simp`: a reserved shape below a name that is only
/// in doubt (rule (e) above rule (d), and above itself).
const RESERVED: Words = Words {
    ids: &["P", "Q", "foo_iff", "eq_1", "foo", "Q.foo_iff"],
    consts: &["congr_simp", "eq_1", "x", "eq_def.congr_simp"],
    rewritten: [
        &["Q"],
        &["Q", "foo_iff"],
        &["foo_iff"],
        &["Q"],
        &["Q", "eq_1"],
        &["Q.foo_iff"],
    ],
    tool_namespaces: &["P"],
    text_namespaces: &["Q"],
    text_constants: &["P.Q.foo", "P.foo"],
    aliases: &[],
    possible_aliases: &[],
    spaces: &["P", "Q"],
    defs: &["x", "P.Q.bar"],
    later: &["Q"],
    alias: &["P.x"],
    target: &["P.Q.foo"],
    structures: &["x"],
    unusual: &[""],
    event: None,
};

/// The words of an importer that opens the steps of another module's touched pattern again.
const TOUCHED: Words = Words {
    ids: &["W", "Q", "low", "Q.low", "N"],
    consts: &["x", "N", "N.x", "low"],
    rewritten: [
        &["Q"],
        &["low"],
        &["Q", "low"],
        &["Q.low"],
        &["Q", "N"],
        &[],
    ],
    tool_namespaces: &["W", "N"],
    text_namespaces: &["Q", "low"],
    text_constants: &["x"],
    aliases: &[],
    possible_aliases: &[],
    spaces: &["W", "Q"],
    defs: &["x", "low.y"],
    later: &["Q"],
    alias: &["W.x"],
    target: &["x"],
    structures: &["x"],
    unusual: &[""],
    event: None,
};

/// `hiding` lists that hold whole names `S ++ N ++ x`.
const HIDDEN: Words = Words {
    ids: &["W", "N1", "N2", "W Nope", "N2 Nope"],
    consts: &["x", "W.N1.x", "N2.N1.x", "W.N2.N1.x", "W.N2.x", "N1.x"],
    rewritten: [&["W"], &["W"], &["W", "N2"], &["W"], &["N1"], &["W"]],
    tool_namespaces: &["N1", "N2"],
    text_namespaces: &["W"],
    text_constants: &["x"],
    aliases: &[],
    possible_aliases: &[],
    spaces: &["N1", "W"],
    defs: &["x", "N1.x"],
    later: &["N2"],
    alias: &["W.x"],
    target: &["x"],
    structures: &["x"],
    unusual: &[""],
    event: None,
};

/// The pattern `attribute [ext] id` leaves below `root`, with `steps` opened after it.
fn pattern(root: &str, steps: &[&str], id: &str) -> TouchedPattern {
    let mut set = AbsorbedSet::default();
    set.push_root(&name(root), 1, &[]);
    for (at, s) in steps.iter().enumerate() {
        set.push_step(&name(s), 2 + at as u32, &[]);
    }
    TouchedPattern {
        id: name(id),
        privates: vec![Name::dotted("Text")],
        set,
        targets: None,
    }
}

/// `t` in a file that imports `patterns` and not what put their roots in doubt.
fn with_patterns(mut t: ContextTracker, patterns: Vec<TouchedPattern>) -> ContextTracker {
    let json = serde_json::to_string(&patterns).expect("JSON");
    let patterns = serde_json::from_str(&json).expect("read");
    if let Some(g) = t.decls.generated.as_mut() {
        *g = g.with_imported_touched_patterns(patterns);
    }
    t
}

fn export(n: &str, x: &str) -> Syntax {
    command("export", &format!("\"export\" {n} \"(\" [{x}] \")\""))
}

fn open_all(t: &mut ContextTracker, ids: &[&str]) {
    for i in ids {
        t.elaborate(&open(&simple(i)));
    }
}

/// `export n (x)` and `attribute [ext] x` after `ids`, at the limit as it is shipped, with the
/// list algorithm and without: the same targets, and the same names in doubt below each of
/// them and among `also`.
fn as_shipped(world: &dyn Fn() -> ContextTracker, ids: &[&str], n: &str, x: &str, also: &[&str]) {
    let run = |limit: Option<usize>| {
        let mut t = world();
        t.shadow = None;
        t.possible_opens.listed = limit;
        // Not the first set of the file (that one is tried behind a longer list).
        t.possible_opens.note_set(&TargetSet::default(), 0);
        open_all(&mut t, ids);
        t.elaborate(&export(n, x));
        t.elaborate(&attribute(x));
        t
    };
    let (list, set) = (run(Some(usize::MAX)), run(None));
    let sets = set.decls.possible_alias_sets(&name(x));
    assert_eq!(sets.len(), 1, "more targets than are listed");
    let all: BTreeSet<Name> = list
        .decls
        .lean_view(false)
        .aliases(&name(x), false)
        .into_iter()
        .collect();
    let missing: Vec<&Name> = all.iter().filter(|n| !sets[0].holds(n)).collect();
    assert!(missing.is_empty(), "{} missing: {missing:?}", missing.len());
    assert_eq!(sets[0].names_up_to(usize::MAX), Some(all.clone()));
    let below = all.iter().map(|n| n.append(&name("mk")));
    for n in below.chain(also.iter().map(|n| name(n))) {
        assert_eq!(
            set.decls.resolution_in_doubt(&n),
            list.decls.resolution_in_doubt(&n),
            "{n}"
        );
    }
}

/// The tracker keeps every `export` as a set and compares it with the list.
fn compared(mut t: ContextTracker) -> ContextTracker {
    t.possible_opens.listed = Some(0);
    t
}

/// Finding A1, the smallest inputs: a reserved shape (`eq_1`, rule (e)) of a name that is in
/// doubt only as the sibling of a constant (`P.foo_iff`, rule (d)), and of a certain constant.
#[test]
fn a_reserved_shape_below_a_name_in_doubt() {
    let mut t = compared(tracker(&World {
        tool_namespaces: &["P"],
        text_namespaces: &["foo_iff"],
        text_constants: &["P.foo"],
        rewritten: &["foo_iff"],
        ..World::default()
    }));
    open_all(&mut t, &["P", "foo_iff Nope"]);
    t.elaborate(&export("eq_1", "congr_simp"));
    let n = name("P.foo_iff.eq_1.congr_simp");
    assert!(t.decls.resolution_in_doubt(&n));
    assert!(t.decls.possible_alias_sets(&name("congr_simp"))[0].holds(&n));
}

#[test]
fn a_reserved_shape_of_a_reserved_shape() {
    let mut t = compared(tracker(&World {
        tool_namespaces: &["P"],
        tool_constants: &["P.A.foo"],
        text_namespaces: &["A"],
        rewritten: &["A"],
        ..World::default()
    }));
    open_all(&mut t, &["P", "A", "foo.eq_1 Nope"]);
    t.elaborate(&export("eq_def", "congr_simp"));
    let n = name("P.A.foo.eq_1.eq_def.congr_simp");
    assert!(t.decls.resolution_in_doubt(&n));
    assert!(t.decls.possible_alias_sets(&name("congr_simp"))[0].holds(&n));
}

#[test]
fn a_reserved_shape_below_a_name_in_doubt_at_the_shipped_limit() {
    let world = || {
        tracker(&World {
            tool_namespaces: &["P", "N1", "N2", "N3", "N4", "N5", "N6"],
            text_namespaces: &["Q", "foo_iff"],
            text_constants: &["P.Q.foo"],
            rewritten: &["Q"],
            ..World::default()
        })
    };
    let ids = ["P", "Q", "foo_iff", "N1", "N2", "N3", "N4", "N5", "N6"];
    as_shipped(&world, &ids, "eq_1", "congr_simp", &[]);
}

/// Finding A2: a pattern of another module, whose root is not in doubt here, touches names the
/// importer's own steps give.
#[test]
fn a_pattern_of_another_module_whose_root_is_certain_here() {
    for steps in [&["Q", "low"][..], &["Q.low"], &["low", "Q", "low"], &[]] {
        for opens in [
            &["W", "Q", "low"][..],
            &["W", "Q.low"],
            &["W", "Q", "low Nope"],
            &["Q", "low"],
        ] {
            for rewritten in [&["Q"][..], &["low"], &["Q.low"], &["Q", "low"]] {
                for id in ["N", "N.x", "_root_.N", "Q.low.N"] {
                    let t = tracker(&World {
                        tool_namespaces: &["W"],
                        text_namespaces: &["Q", "low"],
                        rewritten,
                        ..World::default()
                    });
                    let mut t = compared(with_patterns(t, vec![pattern("W", steps, id)]));
                    open_all(&mut t, opens);
                    t.elaborate(&export("N", "x"));
                }
            }
        }
    }
}

/// The part of finding A2 the reviewer named by reading: a pattern stands for the user names of
/// its private entries as well.
#[test]
fn a_pattern_with_a_private_root() {
    for (root, steps, opens) in [
        (
            "_private.Text.0.W",
            &["Q", "low"][..],
            &["W", "Q", "low"][..],
        ),
        ("_private.Other.0.W.Q", &["low"], &["W", "Q", "low"]),
        ("_private.Other.0.W.Q", &["low"], &["W", "Q.low"]),
    ] {
        let t = tracker(&World {
            tool_namespaces: &["W"],
            text_namespaces: &["Q", "low"],
            rewritten: &["Q"],
            ..World::default()
        });
        let p = pattern(root, steps, "N");
        assert!(p.holds(&name("W.Q.low.N")));
        let mut t = compared(with_patterns(t, vec![p]));
        open_all(&mut t, opens);
        t.elaborate(&export("N", "x"));
        let n = name("W.Q.low.N.x");
        assert!(t.decls.resolution_in_doubt(&n));
        assert!(
            t.decls.possible_alias_sets(&name("x"))[0].holds(&n),
            "{root}"
        );
    }
}

/// The same of the file's own pattern: what puts its root in doubt does not do so under the
/// user name.
#[test]
fn an_own_pattern_with_a_private_root() {
    let mut t = compared(tracker(&World {
        tool_namespaces: &["W", "N"],
        text_namespaces: &["low", "Q", "_private.Text.0.W.low"],
        text_constants: &["_private.Text.0.W"],
        rewritten: &["low"],
        ..World::default()
    }));
    open_all(&mut t, &["W", "_private.Text.0.W.low", "low Nope", "Q"]);
    t.elaborate(&attribute("N"));
    let g = t.decls.generated.as_ref().expect("mode N");
    assert!(g.is_touched(&name("W.low.Q.N")));
    t.elaborate(&export("N", "x"));
    let n = name("W.low.Q.N.x");
    assert!(t.decls.resolution_in_doubt(&n));
    assert!(t.decls.possible_alias_sets(&name("x"))[0].holds(&n));
}

/// A pattern of targets another module wrote: its names, and the user names of the private ones.
#[test]
fn a_pattern_of_targets_of_another_module() {
    let mut producer = opened(3, false);
    producer.possible_opens.listed = Some(0);
    producer.elaborate(&export("N1", "x"));
    let (_, sets) = producer.decls.own.possible_aliases_for_summary(0);
    let whole: &TargetSet = &sets[0].1;
    let user = |n: &Name| crate::command::names::private_to_user_name(n);
    let private = |n: &Name| crate::command::names::is_private_name(n);
    assert!(whole
        .names_up_to(usize::MAX)
        .is_some_and(|all| all.iter().any(|n| private(n) && whole.begins(&user(n)))));
    for begins in ["W.N2", "W.N2.N1.x", "W"] {
        assert!(
            TouchedPattern::of_targets(whole).begins(&name(begins)),
            "{begins}"
        );
    }
    for opens in [
        &["W", "N2", "N1"][..],
        &["W", "N2.N1"],
        &["W", "N3", "N1 Nope"],
    ] {
        let t = tracker(&World {
            tool_namespaces: &["W"],
            text_namespaces: &["N1", "N2", "N3"],
            rewritten: &["N2", "N3"],
            ..World::default()
        });
        let mut t = compared(with_patterns(t, vec![TouchedPattern::of_targets(whole)]));
        open_all(&mut t, opens);
        t.elaborate(&export("N1", "x"));
        t.elaborate(&export("x", "y"));
    }
}

#[test]
fn a_pattern_of_another_module_at_the_shipped_limit() {
    let ids = ["W", "Q", "low", "N1", "N2", "N3", "N4", "N5", "N6"];
    let world = |aliases: &'static [(&'static str, &'static str)]| {
        move || {
            let t = tracker(&World {
                tool_namespaces: &["W", "N1", "N2", "N3", "N4", "N5", "N6"],
                text_namespaces: &["Q", "low"],
                rewritten: &["Q"],
                aliases,
                ..World::default()
            });
            with_patterns(t, vec![pattern("W", &["Q", "low"], "N")])
        }
    };
    as_shipped(&world(&[]), &ids, "N", "x", &[]);
    // What a later command concludes about the target of an alias only such a name reaches.
    let aliases = &[("W.Q.low.N.x", "Tgt.a")];
    as_shipped(&world(aliases), &ids, "N", "x", &["Tgt.a.mk"]);
}

/// The first component a name has once `_root_` is removed: `_root_.A` opened below nothing.
#[test]
fn a_root_that_begins_with_the_root_word() {
    for rewritten in [&["_root_.A"][..], &["_root_", "B"], &["_root_.A", "B"]] {
        let mut t = compared(tracker(&World {
            tool_namespaces: &["A", "B"],
            text_namespaces: &["_root_.A", "_root_", "_root_.A.B"],
            text_constants: &["A.B.foo", "A.foo", "B.foo"],
            rewritten,
            ..World::default()
        }));
        open_all(
            &mut t,
            &["_root_.A Nope", "_root_ Nope", "B Nope", "foo_iff Nope"],
        );
        t.elaborate(&export("eq_1", "congr_simp"));
        t.elaborate(&export("B", "foo_iff"));
        t.elaborate(&export("foo", "eq_1"));
    }
}

/// Random sequences whose words meet (findings A1, A2 and A5).
#[test]
fn every_reader_answers_as_the_list_did_with_reserved_shapes() {
    kept_as_sets(&RESERVED, 1..=100, &|t| t, 0);
}

#[test]
fn every_reader_answers_as_the_list_did_with_patterns_of_another_module() {
    let one = |t| with_patterns(t, vec![pattern("W", &["Q", "low"], "N")]);
    let two = |t| {
        let private = pattern("_private.Other.0.W", &["low", "Q"], "N.x");
        with_patterns(t, vec![pattern("W.low", &["Q"], "x"), private])
    };
    kept_as_sets(&TOUCHED, 1..=40, &one, 0);
    kept_as_sets(&TOUCHED, 1..=40, &two, 0);
}

#[test]
fn every_reader_answers_as_the_list_did_with_whole_names_hidden() {
    kept_as_sets(&HIDDEN, 1..=60, &|t| t, 0);
}

/// Finding A3: the `hiding` list of the last STEP, behind an entry the port does not have open.
fn hidden_behind_a_step(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    let mut t = compared(prepare(tracker(&World {
        tool_namespaces: &["N1", "N2"],
        text_namespaces: &["W"],
        rewritten: &["W"],
        ..World::default()
    })));
    t.elaborate(&open(&simple("W Nope")));
    t.elaborate(&open(
        "(Lean.Parser.Command.openHiding N2 \"hiding\" [W.N1.x])",
    ));
    t.elaborate(&export("N1", "x"));
    let sets = t.decls.possible_alias_sets(&name("x"));
    assert!(!sets[0].holds(&name("W.N2.W.N1.x")));
    assert!(sets[0].holds(&name("W.N2.N1.x")));
}

#[test]
fn a_whole_name_hidden_behind_a_step() {
    hidden_behind_a_step(&|t| t);
}

#[cfg(feature = "instrument-faults")]
#[test]
fn the_hiding_list_of_a_step_is_read() {
    let red = |fault: TrackerFault| {
        std::panic::catch_unwind(|| hidden_behind_a_step(&|t| t.with_fault(fault))).is_err()
    };
    assert!(!red(TrackerFault::None));
    assert!(red(TrackerFault::TargetsStepHidingIgnored));
}

/// Finding A4: a set no writer can have made is refused in a touched pattern too.
#[test]
fn a_malformed_set_in_a_pattern_is_refused() {
    use crate::frontend::summary::ModuleSummary;
    let mut t = opened(2, false);
    t.possible_opens.listed = Some(0);
    t.elaborate(&export("N1", "x"));
    let mut s = ModuleSummary::new(Name::dotted("Text"), false);
    let (_, sets) = t.decls.own.possible_aliases_for_summary(0);
    s.touched_patterns = vec![TouchedPattern::of_targets(&sets[0].1)];
    let json = s.to_json().expect("written");
    assert_eq!(ModuleSummary::from_json(&json), Ok(s));
    let mut v: serde_json::Value = serde_json::from_str(&json).expect("JSON");
    let states = &mut v["touched_patterns"][0]["targets"]["states"];
    let states = states.as_array_mut().expect("states");
    let edge = states.iter_mut().find_map(|s| s.get_mut("next"));
    edge.expect("a state that reads a component")[0][1] = serde_json::json!(99_999);
    let read = ModuleSummary::from_json(&v.to_string());
    assert!(read.is_err(), "accepted");
}

/// Finding B1: a set of targets is one pattern however many commands touch it, and each
/// keeps the text of the first.
#[test]
fn a_set_touched_again_is_one_pattern() {
    let counts = |n: usize| {
        let mut t = opened(3, true);
        t.possible_opens.listed = Some(0);
        for _ in 0..n {
            t.elaborate(&open("(Lean.Parser.Command.openOnly N1 \"(\" [x] \")\")"));
            t.elaborate(&attribute("x"));
        }
        compare_touched(&mut t, "x", &mut Met::default(), "touched again and again");
        let g = t.decls.generated.as_ref().expect("mode N");
        let (_, patterns) = g.touched_for_summary(0);
        patterns.iter().filter(|p| p.targets.is_some()).count()
    };
    assert_eq!((counts(1), counts(12)), (1, 1));
}

/// What finding A2's repair costs: the importer that opens the steps of the pattern again follows
/// the names one by one, twice as many with every step they share. The list doubled there too
/// (counted: `largest_followed`).
#[test]
fn shared_steps_are_followed_one_by_one_and_counted() {
    let followed = |k: usize| {
        let steps = &SPACES[..k];
        let t = tracker(&World {
            tool_namespaces: &["W"],
            text_namespaces: &["Q"],
            rewritten: &["N1"],
            ..World::default()
        });
        let mut t = compared(with_patterns(t, vec![pattern("W", steps, "N")]));
        open_all(&mut t, &["W"]);
        open_all(&mut t, steps);
        let entries = shadow(&t).len();
        t.elaborate(&export("N", "x"));
        let r = t.possible_opens_report();
        println!("{k} steps, {entries} entries: {r:?}");
        r.largest_followed
    };
    assert_eq!([followed(2), followed(4), followed(6)], [4, 16, 64]);
}

/// Finding B2: an importer that does not see what put the names of an imported set in doubt reads
/// them one by one, for a structure's parent, for an `export` and for an `open N (x)` with a
/// reader; the outcome is that of the same alias listed, and the names read are counted.
#[test]
fn an_imported_set_without_its_cause_is_read_whole_and_counted() {
    let mut read = Vec::new();
    for k in [2, 3, 4] {
        let mut producer = opened(k, false);
        producer.possible_opens.listed = Some(0);
        producer.elaborate(&export("N1", "x"));
        let (_, sets) = producer.decls.own.possible_aliases_for_summary(0);
        let set = &sets[0].1;
        let whole = set.names_up_to(usize::MAX).expect("all names");
        let importer = |as_set: bool| {
            let mut t = tracker(&World {
                tool_namespaces: &SPACES,
                ..World::default()
            });
            let mut index = ModuleDecls::new();
            let b = index.intern(&Name::dotted("Text"));
            if as_set {
                index.add_possible_alias_set(b, name("E.x"), set.clone());
            } else {
                for n in &whole {
                    index.add_possible_alias(b, name("E.x"), n.clone());
                }
            }
            t.decls.imported =
                crate::env::decls::ImportedDecls::new(Arc::new(index), &|_| ModuleView::All);
            t
        };
        let (mut listed, mut t) = (importer(false), importer(true));
        assert_eq!(t.possible_opens_report().largest_walked, 0);
        let (curr, head) = (Name::anonymous(), name("E.x"));
        assert_eq!(
            t.other_parent_candidate(&curr, &head, &head),
            listed.other_parent_candidate(&curr, &head, &head)
        );
        let r = t.possible_opens_report();
        assert_eq!(r.largest_walked, whole.len());
        read.push(r.largest_walked);
        for t in [&mut listed, &mut t] {
            t.elaborate(&export("E", "x"));
            t.elaborate(&open("(Lean.Parser.Command.openOnly E \"(\" [x] \")\")"));
            t.elaborate(&attribute("x"));
        }
        let touched = |t: &ContextTracker| {
            let g = t.decls.generated.as_ref().expect("mode N");
            whole.iter().filter(|n| g.is_touched(n)).count()
        };
        assert_eq!(touched(&t), touched(&listed));
        assert_eq!(listed.possible_opens_report().largest_walked, 0);
    }
    println!("{read:?}");
    assert!(read[1] >= 3 * read[0] && read[2] >= 3 * read[1], "{read:?}");
}

/// Finding A5: an importer of the pairs the landed writer writes, and one of the sets, have the same
/// aliases in the same order and touch the same names through them.
#[test]
fn importers_of_the_landed_pairs_and_of_the_sets_agree() {
    use crate::env::context::targets::followed;
    use crate::frontend::summary::{ModuleSummary, SummaryExport, SummaryExportSet};
    let mut sets_read = 0;
    for (words, seed) in [&WORDS, &CONES, &NUMBERS, &RESERVED]
        .into_iter()
        .flat_map(|w| (1..=40).map(move |seed| (w, seed)))
    {
        let run = |limit: usize| {
            let mut r = Random(u64::wrapping_mul(seed, 0x9E37_79B9_7F4A_7C15) | 1);
            let mut t = with_kinds(tracker(&World {
                tool_namespaces: words.tool_namespaces,
                text_namespaces: words.text_namespaces,
                text_constants: words.text_constants,
                rewritten: words.rewritten[r.next(6)],
                aliases: words.aliases,
                possible_aliases: words.possible_aliases,
                ..World::default()
            }));
            t.shadow = None;
            t.possible_opens.listed = Some(limit);
            for _ in 0..2 + r.next(3) {
                let (n, x) = (r.pick(words.ids), r.pick(words.consts));
                t.elaborate(&open(&if r.next(4) == 0 {
                    format!("(Lean.Parser.Command.openHiding {n} \"hiding\" [{x}])")
                } else {
                    simple(n)
                }));
            }
            for _ in 0..2 {
                t.elaborate(&export(r.pick(words.ids), r.pick(words.consts)));
            }
            t.decls.own.clone()
        };
        let importer = |own: &crate::env::decls::OwnDecls, limit: Option<usize>| {
            let (mut listed, sets) = limit.map_or_else(
                // The landed writer: every pair as it is kept.
                || {
                    let pairs = own.possible_alias_pairs();
                    (
                        pairs.map(|(a, t)| (a.clone(), t.clone())).collect(),
                        Vec::new(),
                    )
                },
                |limit| own.possible_aliases_for_summary(limit),
            );
            listed.sort();
            let mut s = ModuleSummary::new(Name::dotted("Text"), false);
            let pair = |(alias, target)| SummaryExport { alias, target };
            s.possible_exports = listed.into_iter().map(pair).collect();
            let set = |(alias, targets)| SummaryExportSet { alias, targets };
            s.possible_export_sets = sets.into_iter().map(set).collect();
            let s = ModuleSummary::from_json(&s.to_json().expect("written")).expect("read");
            let mut index = ModuleDecls::new();
            let m = index.intern(&s.module);
            for (alias, target) in own.alias_pairs() {
                index.add_alias(m, alias.clone(), target.clone());
            }
            for e in s.possible_exports {
                index.add_possible_alias(m, e.alias, e.target);
            }
            for e in s.possible_export_sets {
                index.add_possible_alias_set(m, e.alias, e.targets);
            }
            FileDecls {
                imported: crate::env::decls::ImportedDecls::new(Arc::new(index), &|_| {
                    ModuleView::All
                }),
                main_module: Name::dotted("Importer"),
                ..FileDecls::default()
            }
        };
        let (a, b) = (importer(&run(usize::MAX), None), importer(&run(0), Some(0)));
        for k in a
            .alias_keys()
            .chain(b.alias_keys())
            .collect::<BTreeSet<_>>()
        {
            sets_read += b.possible_alias_sets(k).len();
            let aliases = |d: &FileDecls| d.lean_view(false).aliases(k, false);
            assert_eq!(aliases(&b), aliases(&a), "seed {seed}, the alias {k}");
            let touched = |d: &FileDecls| {
                let (mut names, sets) = followed(d, false, vec![k.clone()], false, &|_| false);
                for s in sets {
                    names.extend(s.names_up_to(usize::MAX).unwrap_or_default());
                }
                names.push(k.clone());
                names.into_iter().collect::<BTreeSet<Name>>()
            };
            assert_eq!(touched(&b), touched(&a), "seed {seed}, touched through {k}");
        }
    }
    println!("{sets_read} sets");
    assert!(sets_read >= 100, "{sets_read}");
}

/// Names below a structure with parents.
const EXTENDING: Words = Words {
    ids: &["U", "V", "W", "Q", "N", "U.W", "U Nope"],
    consts: &["x", "U.x", "eq_1", "Q.x"],
    rewritten: [&["W"], &["W", "Q"], &["Q"], &["W"], &["V.W"], &["W"]],
    tool_namespaces: &["V"],
    text_namespaces: &["U", "W", "Q"],
    text_constants: &["U", "V.W.x"],
    aliases: &[],
    possible_aliases: &[],
    spaces: &["U", "V"],
    defs: &["x", "U.W.x", "U.W"],
    later: &["Q"],
    alias: &["U.x"],
    target: &["x"],
    structures: &["x"],
    unusual: &[""],
    event: None,
};

/// `t` in a file that imports the structure `U`, which has parents.
fn with_parents(mut t: ContextTracker) -> ContextTracker {
    if let Some(g) = t.decls.generated.as_mut() {
        *g = g.with_imported_extending(Some([name("U")].into()));
    }
    t
}

/// `t` in a file that imports a module which does not record the structures with parents: every
/// uppercase component below a constant of it can be an inherited field.
fn with_unrecorded_parents(mut t: ContextTracker) -> ContextTracker {
    if let Some(g) = t.decls.generated.as_mut() {
        *g = g.with_imported_extending(None);
    }
    t
}

/// `t` in a file that imports the structure `U` with its record: it inherits the field `W` and no
/// other.
fn with_recorded_parents(mut t: ContextTracker) -> ContextTracker {
    use crate::env::generated::DeclKind;
    use crate::env::structures::{StructureParent, StructureRecord};
    let record = StructureRecord {
        flattened: vec!["W".to_string()],
        parents: vec![StructureParent {
            structure: name("Base"),
            subobject: true,
            proj: "toBase".to_string(),
        }],
        ..StructureRecord::default()
    };
    if let Some(g) = t.decls.generated.as_mut() {
        *g = g
            .with_imported_extending(Some([name("U")].into()))
            .with_imported_kinds(Some([(name("U"), DeclKind::Structure)].into()))
            .with_imported_structs(Some([(name("U"), record)].into()));
    }
    t
}

/// The three forms of the clause that puts a NAME below a structure in doubt and no namespace.
const PARENTS: [fn(ContextTracker) -> ContextTracker; 3] =
    [with_parents, with_unrecorded_parents, with_recorded_parents];

/// The other two forms, in the random sequences, for both readers.
#[test]
fn every_reader_answers_as_the_list_did_below_other_forms_of_parents() {
    for parents in &PARENTS[1..] {
        kept_as_sets(&EXTENDING, 1..=40, parents, 0);
        super::deferred_tests::random(&EXTENDING, parents, 40);
    }
}

/// The gate of the costs found it (the text of `Spectrum` with one more `export`): below a
/// structure with parents every component can be an inherited field, so every name is in doubt
/// and no namespace is. The set had none of them, and following them doubles.
#[test]
fn every_name_below_a_structure_with_parents_is_in_doubt() {
    for ids in [&["V", "U", "W", "Q", "R"][..], &["U", "V", "W", "Q", "R"]] {
        let mut t = compared(with_parents(tracker(&World {
            tool_namespaces: &["U", "V"],
            text_namespaces: &["W", "Q", "R"],
            text_constants: &["U"],
            rewritten: &["W"],
            ..World::default()
        })));
        open_all(&mut t, ids);
        t.elaborate(&export("N", "x"));
        for n in ["U.W.N.x", "U.W.Q.N.x", "U.W.Q.R.N.x"] {
            assert!(t.decls.resolution_in_doubt(&name(n)));
            assert!(
                t.decls.possible_alias_sets(&name("x"))[0].holds(&name(n)),
                "{n}"
            );
        }
        assert!(!t.decls.possible_alias_sets(&name("x"))[0].holds(&name("V.W.Q.N.x")));
    }
    let followed = |k: usize| {
        let ids: Vec<String> = (0..k).map(|i| format!("N{i}")).collect();
        let mut t = with_parents(tracker(&World {
            tool_namespaces: &["U", "V"],
            text_namespaces: &["W", "N0", "N1", "N2", "N3", "N4", "N5", "N6", "N7"],
            text_constants: &["U"],
            rewritten: &["W"],
            ..World::default()
        }));
        t.shadow = None;
        t.possible_opens.listed = Some(0);
        open_all(&mut t, &["V", "U", "W"]);
        open_all(&mut t, &ids.iter().map(String::as_str).collect::<Vec<_>>());
        t.elaborate(&export("N", "x"));
        t.possible_opens_report().largest_followed
    };
    // Four for each identifier.
    assert_eq!((followed(4), followed(8)), (34, 50));
}

#[test]
fn every_reader_answers_as_the_list_did_below_a_structure_with_parents() {
    kept_as_sets(&EXTENDING, 1..=100, &with_parents, 0);
}

/// The same for the reader of an earlier `open N (x)`.
#[test]
fn every_reader_answers_as_the_list_did_with_opened_sets_below_a_structure_with_parents() {
    super::deferred_tests::random(&EXTENDING, &with_parents, 100);
}

/// Commands that end the doubt about the names below `U.W`, `U` a structure with parents, once a
/// set of targets has them: the inherited field `W` has no name below it once `U.W` is held.
/// `deferred`: a set of an `open N (x)`, else one of an alias.
fn behind_a_set(
    deferred: bool,
    prepare: &dyn Fn(ContextTracker) -> ContextTracker,
    event: &dyn Fn(&mut ContextTracker),
    after: bool,
) {
    let mut t = prepare(tracker(&World {
        tool_namespaces: &["U", "V", "E"],
        // `x`: a later `export x (y)` reads the opened `x` where `x` itself is a namespace.
        text_namespaces: &["W", "Q", "R", "x"],
        text_constants: &["U"],
        rewritten: &["W"],
        ..World::default()
    }));
    open_all(&mut t, &["V", "U", "W", "Q", "R"]);
    let (from, id, asked) = if deferred {
        t.elaborate(&open("(Lean.Parser.Command.openOnly N \"(\" [x] \")\")"));
        // This reader makes the set now. (An attribute would touch the names of the set, and what is
        // below them would be in doubt by that.)
        t.elaborate(&export("x", "z"));
        ("x", "y", "U.W.Q.N.x.y")
    } else {
        t.elaborate(&namespace("E"));
        t.elaborate(&export("N", "x"));
        t.elaborate(&end(Some("E")));
        ("E", "x", "U.W.Q.N.x")
    };
    let asked = name(asked);
    assert!(t.decls.resolution_in_doubt(&asked), "{asked}");
    event(&mut t);
    assert_eq!(t.decls.resolution_in_doubt(&asked), after, "{asked}");
    // Compared with the list as it is kept (`the_set_is_the_list`).
    t.elaborate(&export(from, id));
    let sets = t.decls.possible_alias_sets(&name(id));
    assert_eq!(sets[0].holds(&asked), after, "{asked}, deferred {deferred}");
}

/// The events of [`behind_a_set`]: none, a declaration elsewhere, and the one that ends the doubt.
/// `ends`: the declaration of `U.W` ends it. Where an import does not record its structures with
/// parents it does not: `U.W` is then a constant below which every uppercase component is in doubt.
fn events_behind_a_set(
    deferred: bool,
    prepare: &dyn Fn(ContextTracker) -> ContextTracker,
    ends: bool,
) {
    let declare = |of: &'static str| {
        move |t: &mut ContextTracker| {
            t.elaborate(&def(of));
        }
    };
    behind_a_set(deferred, prepare, &|_| (), true);
    behind_a_set(deferred, prepare, &declare("Other"), true);
    behind_a_set(deferred, prepare, &declare("U.W"), !ends);
}

#[test]
fn what_ends_the_doubt_below_a_structure_with_parents_is_seen_behind_a_set() {
    for (parents, ends) in PARENTS.into_iter().zip([true, false, true]) {
        for deferred in [false, true] {
            events_behind_a_set(deferred, &|t| compared(parents(t)), ends);
        }
    }
}

/// The cost that asking again has: behind `def U.W` an earlier set is followed name by name, some
/// for every choice of the later identifiers, and what was followed is counted
/// (`largest_followed`); behind another declaration it is taken whole. Compared with the list up to
/// four identifiers.
#[test]
fn a_set_that_rests_on_what_ended_is_followed_one_by_one_and_counted() {
    let followed = |k: usize, declare: bool| {
        let ids: Vec<String> = (0..k).map(|i| format!("N{i}")).collect();
        let mut t = compared(with_parents(tracker(&World {
            tool_namespaces: &["U", "V", "E"],
            text_namespaces: &["W", "N0", "N1", "N2", "N3", "N4", "N5"],
            text_constants: &["U"],
            rewritten: &["W"],
            ..World::default()
        })));
        if k > 4 {
            t.shadow = None;
        }
        open_all(&mut t, &["V", "U", "W"]);
        open_all(&mut t, &ids.iter().map(String::as_str).collect::<Vec<_>>());
        t.elaborate(&namespace("E"));
        t.elaborate(&export("N", "x"));
        t.elaborate(&end(Some("E")));
        let made = t.possible_opens_report().largest_followed;
        t.elaborate(&def(if declare { "U.W" } else { "Other" }));
        t.elaborate(&export("E", "x"));
        (made, t.possible_opens_report().largest_followed)
    };
    assert_eq!(
        [2, 3, 4].map(|k| followed(k, false)),
        [(30, 30), (34, 34), (38, 38)]
    );
    // `8 * 2^k` of them are the choices of the later identifiers.
    assert_eq!(
        [2, 3, 4, 6].map(|k| followed(k, true).1),
        [79, 122, 197, 603]
    );
}

#[cfg(feature = "instrument-faults")]
#[test]
fn what_a_set_rests_on_is_asked_again() {
    let red = |deferred: bool, fault: TrackerFault| {
        let prepare = |t: ContextTracker| compared(with_parents(t)).with_fault(fault);
        std::panic::catch_unwind(|| events_behind_a_set(deferred, &prepare, true)).is_err()
    };
    for deferred in [false, true] {
        assert!(!red(deferred, TrackerFault::None), "deferred {deferred}");
        assert!(
            red(deferred, TrackerFault::TargetsRestNotAsked),
            "deferred {deferred}"
        );
    }
}

/// The final check of step S4w, part A, F1: an `export` repeated keeps its set once, and the names
/// come in the order in which the first one gives them; another set of the same alias is kept
/// behind it.
#[test]
fn an_equal_set_of_an_alias_is_kept_once() {
    let mut t = opened(3, false);
    t.shadow = None;
    t.possible_opens.listed = Some(0);
    let kept = |t: &ContextTracker| t.decls.possible_alias_sets(&name("x")).len();
    let order = |t: &ContextTracker| t.decls.lean_view(false).aliases(&name("x"), false);
    t.elaborate(&export("N1", "x"));
    let first = order(&t);
    assert_eq!(kept(&t), 1);
    for i in 0..5 {
        t.elaborate(&def(&format!("c{i}")));
        t.elaborate(&export("N1", "x"));
    }
    assert_eq!((kept(&t), order(&t)), (1, first.clone()));
    t.elaborate(&export("N2", "x"));
    t.elaborate(&export("N1", "x"));
    assert_eq!(kept(&t), 2);
    assert_eq!(order(&t)[..first.len()], first[..]);
}

/// The third fix of step S4w, part A, the growth: an `export` whose alias is among the names it
/// asks (`namespace N1` / `export N1 (x)`) takes in the sets the alias has. Their states are
/// shared, and the second such `export` makes the set of the first: the alias keeps what it had,
/// the summary's set does not grow, and the names come in the same order. (Written with the states
/// as they were made, the alias kept one more set each time, twice as large as the last.)
fn among_its_own_targets(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    let mut t = prepare(opened(3, false));
    t.possible_opens.listed = Some(0);
    let alias = name("N2.x");
    let kept = |t: &ContextTracker| -> Vec<usize> {
        let sets = t.decls.possible_alias_sets(&alias);
        sets.iter().map(|s| s.states()).collect()
    };
    let written = |t: &ContextTracker| -> Vec<usize> {
        let (_, sets) = t.decls.own.possible_aliases_for_summary(0);
        sets.iter().map(|(_, s)| s.states()).collect()
    };
    let order = |t: &ContextTracker| t.decls.lean_view(false).aliases(&alias, false);
    // `N2.x` is no constant, so the alias `N2.x` is a name `export N2 (x)` asks in `N2`.
    t.elaborate(&namespace("N2"));
    t.elaborate(&export("N2", "x"));
    t.elaborate(&export("N3", "x"));
    assert_eq!(kept(&t).len(), 2, "{:?}", kept(&t));
    // The first one that takes in the sets of its alias: one set more, of both.
    t.elaborate(&export("N2", "x"));
    let (first, summary, names) = (kept(&t), written(&t), order(&t));
    assert_eq!(first.len(), 3, "{first:?}");
    assert_eq!(summary.len(), 1, "{summary:?}");
    for _ in 0..6 {
        t.elaborate(&export("N3", "x"));
        t.elaborate(&export("N2", "x"));
    }
    assert_eq!(kept(&t), first);
    assert_eq!(written(&t), summary);
    assert_eq!(order(&t), names);
    // No state of the two parts is written twice.
    assert!(
        summary[0] <= first[0] + first[1] + 1,
        "{summary:?} {first:?}"
    );
}

#[test]
fn a_set_among_its_own_targets_does_not_double() {
    among_its_own_targets(&|t| t);
}

/// The third fix of step S4w, part A, the level: a target the alias lists already does not count
/// against the length behind which a set is tried, so an `export` that would add nothing to the
/// list leaves it as it is and makes no set; one with new targets beyond that length makes one.
fn a_list_that_does_not_grow(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    let mut t = prepare(opened(3, false));
    t.possible_opens.listed = Some(100_000);
    let alias = name("x");
    let order = |t: &ContextTracker| t.decls.lean_view(false).aliases(&alias, false);
    t.elaborate(&export("N1", "x"));
    t.elaborate(&export("N2", "x"));
    let listed = t.decls.own.listed_alias_targets(&alias).count();
    let names = order(&t);
    assert!(listed > 8, "{listed}");
    assert!(t.decls.possible_alias_sets(&alias).is_empty());
    t.possible_opens.listed = Some(2);
    t.elaborate(&export("N1", "x"));
    t.elaborate(&export("N2", "x"));
    let sets = t.decls.possible_alias_sets(&alias).len();
    assert_eq!((sets, t.possible_opens_report().sets), (0, 0));
    assert_eq!(t.decls.own.listed_alias_targets(&alias).count(), listed);
    assert_eq!(order(&t), names);
    t.elaborate(&export("N3", "x"));
    assert_eq!(t.decls.possible_alias_sets(&alias).len(), 1);
    assert_eq!(order(&t)[..names.len()], names[..]);
}

#[test]
fn a_list_that_does_not_grow_is_not_left_for_a_set() {
    a_list_that_does_not_grow(&|t| t);
}

#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_faults_of_the_third_fix_are_seen() {
    type Check = fn(&dyn Fn(ContextTracker) -> ContextTracker);
    let red = |fault: TrackerFault, check: Check| {
        std::panic::catch_unwind(|| check(&|t| t.with_fault(fault))).is_err()
    };
    for check in [among_its_own_targets as Check, a_list_that_does_not_grow] {
        assert!(!red(TrackerFault::None, check));
    }
    assert!(red(TrackerFault::TargetsCopiesKept, among_its_own_targets));
    assert!(!red(
        TrackerFault::TargetsCopiesKept,
        a_list_that_does_not_grow
    ));
    assert!(red(
        TrackerFault::ListedTargetsCounted,
        a_list_that_does_not_grow
    ));
    assert!(!red(
        TrackerFault::ListedTargetsCounted,
        among_its_own_targets
    ));
}

/// The third fix of step S4w, part A, point (b): a set that is given up, because it would follow
/// more entries one by one than the list so far allows, reads nothing more and is not finished, and
/// the list goes on as if no set had been tried: the same targets in the same order as where none
/// is tried, and no set is kept. Answers the count of work around the sets that were given up.
fn given_up(prepare: &dyn Fn(ContextTracker) -> ContextTracker) -> GivenUpWork {
    let run = |most: Option<usize>| {
        let mut t = prepare(with_parents(tracker(&World {
            tool_namespaces: &["U", "V", "E"],
            text_namespaces: &["W", "N0", "N1", "N2"],
            text_constants: &["U"],
            rewritten: &["W"],
            ..World::default()
        })));
        // With a bound a set is tried behind two different targets, and behind four times as many
        // as were listed when one was given up; without one no set is tried at all.
        t.possible_opens.listed = Some(if most.is_some() { 2 } else { usize::MAX });
        t.possible_opens.follow_at_most = most;
        open_all(&mut t, &["V", "U", "W", "N0", "N1", "N2"]);
        t.elaborate(&namespace("E"));
        GIVEN_UP_WORK.with(|work| work.set(GivenUpWork::default()));
        t.elaborate(&export("N", "x"));
        let work = GIVEN_UP_WORK.with(|work| work.get());
        let targets = t.decls.lean_view(false).aliases(&name("E.x"), false);
        (t.possible_opens_report().sets, targets, work)
    };
    let (none, list, untried) = run(None);
    let (sets, targets, work) = run(Some(5));
    assert_eq!(untried, GivenUpWork::default());
    assert_eq!((none, sets), (0, 0));
    assert!(targets.len() > 8, "{}", targets.len());
    assert_eq!(targets, list);
    work
}

#[test]
fn a_set_that_is_given_up_reads_nothing_more() {
    let work = given_up(&|t| t);
    // Three attempts (behind 3, 13 and 53 different targets), each given up at its sixth entry.
    assert_eq!((work.attempts, work.read_behind, work.finished), (3, 0, 0));
}

/// The planted fault of the count above: the set is read to the end of its part and finished, as
/// before the third fix; the targets are the same.
#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_fault_of_the_given_up_set_is_seen() {
    let plain = given_up(&|t| t);
    let fault = given_up(&|t| t.with_fault(TrackerFault::GivenUpSetReadOn));
    assert_eq!(fault.attempts, plain.attempts);
    assert_eq!((fault.read_behind, fault.finished), (141, 3));
}

/// `U` is a structure of an import with parents AND a record by which `W` is no inherited field: the
/// pass over the declared constants calls `U.W` free. An attribute of an import touched `U`: on the
/// pass over the touched constants no record is read, and the clause for a structure with parents
/// holds every uppercase component below `U` in doubt as a NAME.
fn touched_with_a_record(mut t: ContextTracker) -> ContextTracker {
    use crate::env::generated::DeclKind;
    use crate::env::structures::{StructureParent, StructureRecord};
    let record = StructureRecord {
        flattened: vec!["zz".to_string()],
        parents: vec![StructureParent {
            structure: name("Base"),
            subobject: true,
            proj: "toBase".to_string(),
        }],
        ..StructureRecord::default()
    };
    if let Some(g) = t.decls.generated.as_mut() {
        *g = g
            .with_imported_extending(Some([name("U")].into()))
            .with_imported_kinds(Some([(name("U"), DeclKind::Structure)].into()))
            .with_imported_structs(Some([(name("U"), record)].into()))
            .with_imported_touched(Some([name("U")].into()));
    }
    t
}

/// The same world without the attribute: the control (nothing below `U.W` is in doubt).
fn untouched_with_a_record(t: ContextTracker) -> ContextTracker {
    let mut t = touched_with_a_record(t);
    if let Some(g) = t.decls.generated.as_mut() {
        *g = g.with_imported_touched(Some(Default::default()));
    }
    t
}

/// The world of the tests of the touched pass: `U` a constant of a text, `W` a rewritten definition.
fn world_of_a_touched_structure() -> ContextTracker {
    tracker(&World {
        tool_namespaces: &["U", "V"],
        text_namespaces: &["W", "Q", "R"],
        text_constants: &["U"],
        rewritten: &["W"],
        ..World::default()
    })
}

/// Rule (f) with the extending clause (the pass over the touched constants): below a touched
/// structure with parents the names are in doubt by that pass alone and no namespace is; the set of
/// an `export`, compared with the list by the tracker's shadow, holds them.
#[test]
fn the_parents_clause_on_the_touched_pass_gives_names_to_the_set() {
    // The control: without the attribute the names are free, and the set lacks them.
    let mut c = compared(untouched_with_a_record(world_of_a_touched_structure()));
    open_all(&mut c, &["V", "U", "W", "Q", "R"]);
    c.elaborate(&export("N", "x"));
    for n in ["U.W.N.x", "U.W.Q.N.x", "U.W.Q.R.N.x"] {
        assert!(!c.decls.resolution_in_doubt(&name(n)), "control {n}");
        assert!(
            !c.decls.possible_alias_sets(&name("x"))[0].holds(&name(n)),
            "control {n}"
        );
    }
    for ids in [&["V", "U", "W", "Q", "R"][..], &["U", "V", "W", "Q", "R"]] {
        let mut t = compared(touched_with_a_record(world_of_a_touched_structure()));
        open_all(&mut t, ids);
        t.elaborate(&export("N", "x"));
        assert!(!t.decls.namespace_in_doubt(&name("U.W")));
        assert!(!t.decls.namespace_in_doubt(&name("U.W.Q")));
        for n in ["U.W.N.x", "U.W.Q.N.x", "U.W.Q.R.N.x"] {
            assert!(t.decls.resolution_in_doubt(&name(n)), "{n}");
            assert!(
                t.decls.possible_alias_sets(&name("x"))[0].holds(&name(n)),
                "{n}"
            );
        }
        assert!(!t.decls.possible_alias_sets(&name("x"))[0].holds(&name("V.W.Q.N.x")));
    }
}

/// The same below a touched CONSTANT OF THE TOOLCHAIN (certain, declared by no text), where an
/// import does not record its structures with parents: only the touched pass can answer.
#[test]
fn the_parents_clause_below_a_touched_constant_of_the_toolchain() {
    let world = |touched: bool| {
        let mut t = tracker(&World {
            tool_namespaces: &["U", "V"],
            text_namespaces: &["W", "Q", "R"],
            tool_constants: &["U"],
            rewritten: &["W"],
            ..World::default()
        });
        if let Some(g) = t.decls.generated.as_mut() {
            let touched = if touched {
                [name("U")].into()
            } else {
                Default::default()
            };
            *g = g
                .with_imported_extending(None)
                .with_imported_touched(Some(touched));
        }
        compared(t)
    };
    let mut c = world(false);
    open_all(&mut c, &["V", "U", "W", "Q", "R"]);
    c.elaborate(&export("N", "x"));
    assert!(!c.decls.resolution_in_doubt(&name("U.W.Q.N.x")), "control");
    assert!(!c.decls.possible_alias_sets(&name("x"))[0].holds(&name("U.W.Q.N.x")));
    for ids in [&["V", "U", "W", "Q", "R"][..], &["U", "V", "W", "Q", "R"]] {
        let mut t = world(true);
        open_all(&mut t, ids);
        t.elaborate(&export("N", "x"));
        assert!(!t.decls.namespace_in_doubt(&name("U.W")));
        for n in ["U.W.N.x", "U.W.Q.N.x", "U.W.Q.R.N.x"] {
            assert!(t.decls.resolution_in_doubt(&name(n)), "{n}");
            assert!(
                t.decls.possible_alias_sets(&name("x"))[0].holds(&name(n)),
                "{n}"
            );
        }
    }
}

/// The random sequences, for both readers, in the world of the touched pass: the sets answer as
/// the list does.
#[test]
fn every_reader_answers_as_the_list_did_on_the_touched_pass() {
    kept_as_sets(&EXTENDING, 1..=60, &touched_with_a_record, 0);
    super::deferred_tests::random(&EXTENDING, &touched_with_a_record, 60);
}

/// What ends the doubt of the touched pass (a later `def U.W`) is seen by a reader of an earlier
/// set, which keeps the names it rests on and asks them again.
#[test]
fn what_ends_the_doubt_on_the_touched_pass_is_seen_behind_a_set() {
    for deferred in [false, true] {
        events_behind_a_set(deferred, &|t| compared(touched_with_a_record(t)), true);
    }
}
