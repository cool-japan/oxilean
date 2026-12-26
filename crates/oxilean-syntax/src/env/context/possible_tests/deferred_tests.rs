//! **What a deferred `open N (x)` can open, as a set, against the list** (step S4w,
//! [`super::super::deferred`]): each set is the list (`DeferredOpen::the_sets_are_the_lists`), and
//! every reader answers as the list algorithm did.

use super::targets_tests::kept_as_sets;
use super::*;

thread_local! {
    /// How many sets of deferred commands were compared with the list, and the largest.
    static READ: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

pub(in crate::env::context) fn note_a_set(names: usize) {
    let (count, largest) = READ.get();
    READ.set((count + 1, largest.max(names)));
}

/// The words of a sequence that often opens identifiers of its own namespaces: `open N (N3)`
/// puts every later `N3.x` through the set (here `A` and `B`).
pub(super) fn through_the_opened(words: &Words) -> Words {
    Words {
        consts: &["x", "A", "B", "y", "x.y", "A.B", "W", "A.x", "x.A"],
        ..*words
    }
}

pub(super) fn random(words: &Words, prepare: &dyn Fn(ContextTracker) -> ContextTracker, last: u64) {
    READ.take();
    kept_as_sets(&through_the_opened(words), 1..=last, prepare, 0);
    let (read, largest) = READ.take();
    println!("{read} sets of deferred commands read, the largest {largest}");
    assert!(read >= 20 && largest >= 20, "{read} {largest}");
}

#[test]
fn every_reader_answers_as_the_list_did_with_opened_sets() {
    random(&WORDS, &|t| t, 60);
}

#[test]
fn every_reader_answers_as_the_list_did_with_opened_sets_below_doubtful_names() {
    random(&CONES, &with_kinds, 60);
}

#[test]
#[ignore = "long: run in release"]
fn every_reader_answers_as_the_list_did_with_opened_sets_long() {
    random(&WORDS, &|t| t, 400);
    random(&NUMBERS, &|t| t, 400);
    random(&CONES, &with_kinds, 400);
}

fn only(ns: &str, ids: &str) -> Syntax {
    open(&format!(
        "(Lean.Parser.Command.openOnly {ns} \"(\" [{ids}] \")\")"
    ))
}

fn renaming(ns: &str, items: &[(&str, &str)]) -> Syntax {
    let items: Vec<String> = items
        .iter()
        .map(|(x, y)| format!("(Lean.Parser.Command.openRenamingItem {x} \"→\" {y})"))
        .collect();
    let items = items.join(" \",\" ");
    open(&format!(
        "(Lean.Parser.Command.openRenaming {ns} \"renaming\" [{items}])"
    ))
}

/// After every command of `commands`: the whole list, what the identifiers touch, the first
/// candidate of each as a parent.
fn follow(
    prepare: &dyn Fn(ContextTracker) -> ContextTracker,
    k: usize,
    commands: &[Syntax],
    ids: &[&str],
) -> ContextTracker {
    let mut t = opened(k, true);
    t.possible_opens.listed = Some(0);
    let mut t = prepare(t);
    for (at, stx) in commands.iter().enumerate() {
        t.elaborate(stx);
        assert_eq!(list(&t, true), shadow(&t), "command {at}: the whole list");
        for id in ids {
            let (curr, head) = (t.curr_namespace().clone(), name(id));
            let expected = ListReference {
                t: &t,
                possible: shadow(&t),
            }
            .other_parent_candidate(&curr, &head, &head);
            assert_eq!(
                t.other_parent_candidate(&curr, &head, &head),
                expected,
                "command {at}: the parent {id}"
            );
            let context = format!("command {at}");
            compare_touched(&mut t, id, &mut Met::default(), &context);
        }
    }
    t
}

/// A touched `x.y` below an `x` opened as a set.
fn below_the_identifier(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    let commands = [
        only("N1", "x z"),
        renaming("N2", &[("x", "u"), ("y", "v.w")]),
    ];
    follow(
        prepare,
        3,
        &commands,
        &["x.y", "u.a.b", "v.w", "v.w.a", "z"],
    );
}

#[test]
fn a_name_below_an_identifier_opened_as_a_set() {
    below_the_identifier(&|t| t);
}

/// A later identifier of the same command, and a later command, whose name begins with an
/// identifier opened as a set.
fn through_an_opened_identifier(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    let export = |n: &str, x: &str| command("export", &format!("\"export\" {n} \"(\" [{x}] \")\""));
    // `N1` opened first, then `N1 ++ x` read with it open.
    follow(prepare, 1, &[only("N1", "N1 x")], &["x", "N1"]);
    follow(
        prepare,
        2,
        &[renaming("N1", &[("y", "N1"), ("x", "z")])],
        &["z", "N1"],
    );
    follow(
        prepare,
        1,
        &[only("N2", "N1"), only("N1", "x"), export("N1", "y")],
        &["x", "y"],
    );
    // `N3.x` is no constant of the toolchain, so Lean goes on to what `N3` opened: `W.N3.y.x`,
    // which no other entry gives.
    let items = [("y", "N3"), ("x", "z")];
    follow(prepare, 2, &[renaming("N3", &items)], &["z", "N3"]);
    // The rest behind the opened identifier is a name of two components.
    follow(
        prepare,
        1,
        &[renaming("N2", &[("a", "N1.N3")]), only("N1.N3", "x.z")],
        &["x.z"],
    );
}

#[test]
fn a_name_that_begins_with_an_identifier_opened_as_a_set() {
    through_an_opened_identifier(&|t| t);
}

/// What the port opened itself is no part of the set once its scope is closed.
fn without_what_the_port_opened(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    let commands = [section(), only("N1", "x"), end(None), only("N1", "x y")];
    let t = follow(prepare, 2, &commands, &["x", "x.y"]);
    assert_eq!(t.possible_opens_report().deferred, 2);
}

#[test]
fn what_the_port_opened_itself_is_no_part_of_a_set() {
    without_what_the_port_opened(&|t| t);
}

/// The work of the readers after 25 opened namespaces: the walk stops at the limit and a set
/// has a few states per step (before step S4w 2^25 namespaces times 2^25 open declarations).
#[test]
fn the_reader_of_a_deferred_open_does_not_double() {
    let states = |k: usize| {
        let mut t = opened(k, false);
        t.elaborate(&only("N1", "x N2"));
        t.elaborate(&renaming("N2", &[("x", "z")]));
        assert_eq!(t.possible_opens_report().evaluations, 0);
        t.elaborate(&attribute("x"));
        t.elaborate(&attribute("z.y"));
        let g = t.decls.generated.as_ref().expect("mode N");
        for (n, touched) in [
            ("W.N1.x", true),
            ("W.N3.W.N5.N1.x", true),
            ("W.N5.N3.N1.x", false),
            ("W.N1.N2.x.y", true),
            ("W.N1.N2.y", false),
        ] {
            assert_eq!(g.is_touched(&name(n)), touched, "{n} after {k} opens");
        }
        let curr = Name::anonymous();
        assert!(t.other_parent_candidate(&curr, &name("z"), &curr).is_some());
        let r = t.possible_opens_report();
        assert_eq!(r.evaluations, 2, "{r:?}");
        // The first set of a file is tried behind twelve times the limit (first_attempt).
        assert!(r.largest_deferred <= 12 * 4_096, "{r:?}");
        assert!(r.sets >= 2, "{r:?}");
        r.largest_set
    };
    let (small, large) = (states(12), states(25));
    println!("{small} and {large} states");
    assert!(large < 4 * small, "{small} and {large} states");
}

#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_faults_of_the_opened_sets_are_seen() {
    type Check = fn(&dyn Fn(ContextTracker) -> ContextTracker);
    let red = |fault: TrackerFault, check: Check| {
        std::panic::catch_unwind(|| check(&|t| t.with_fault(fault))).is_err()
    };
    for (fault, check) in [
        (
            TrackerFault::OpenSetRestDropped,
            below_the_identifier as Check,
        ),
        (
            TrackerFault::OpenSetsNotFollowed,
            through_an_opened_identifier,
        ),
        (
            TrackerFault::OpenSetKeepsThePorts,
            without_what_the_port_opened,
        ),
    ] {
        assert!(!red(TrackerFault::None, check));
        assert!(red(fault, check), "{fault:?}");
    }
}
