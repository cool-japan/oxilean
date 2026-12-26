//! **The readers that need few of the entries against the list** (step S4w, the module `narrowed`
//! of [`super::super::possible`]): the narrower walks take over after the first entry here, not
//! after thousands.

use super::deferred_tests::through_the_opened;
use super::targets_tests::kept_as_sets;
use super::*;

fn narrowed(mut t: ContextTracker) -> ContextTracker {
    t.possible_opens.walked = Some(1);
    t
}

/// Words whose `hiding` lists hold the parents that are asked for, and names with macro scopes
/// below the opened ones.
fn often_hidden(words: &Words) -> Words {
    Words {
        consts: &[
            "x",
            "x",
            "y",
            "A.x",
            "x.y",
            "x._@.Main._hyg.7",
            "B.x._@.Main._hyg.7",
        ],
        defs: &[
            "x",
            "A.x",
            "W.A.x._@.Main._hyg.7",
            "W.A.B.x._@.Main._hyg.7",
            "T.B.x._@.Main._hyg.7",
            "B.x._@.Main._hyg.7",
        ],
        ..*words
    }
}

fn random(
    words: &Words,
    seeds: std::ops::RangeInclusive<u64>,
    prepare: fn(ContextTracker) -> ContextTracker,
) {
    let mut met = Met::default();
    for seed in seeds {
        sequence(seed, words, &|t| narrowed(prepare(t)), &mut met);
    }
    println!("{met:?}");
    assert!(
        met.parents >= 20 && met.scoped >= 20 && met.hidden >= 20,
        "{met:?}"
    );
}

#[test]
fn every_reader_answers_as_the_list_did_with_narrow_walks() {
    random(&WORDS, 1..=60, |t| t);
    random(&often_hidden(&WORDS), 1..=60, |t| t);
    random(&often_hidden(&CONES), 1..=60, with_kinds);
}

/// Everything at once: names in doubt by every rule, sets for every `export` and every deferred
/// `open N (x)`, and narrow walks.
#[test]
fn every_reader_answers_as_the_list_did_with_all_descriptions() {
    kept_as_sets(
        &often_hidden(&CONES),
        1..=40,
        &|t| narrowed(with_kinds(t)),
        0,
    );
    kept_as_sets(
        &through_the_opened(&CONES),
        1..=40,
        &|t| narrowed(with_kinds(t)),
        0,
    );
}

#[test]
#[ignore = "long: run in release"]
fn every_reader_answers_as_the_list_did_with_all_descriptions_long() {
    for words in [&WORDS, &NUMBERS] {
        random(words, 1..=1_000, |t| t);
        random(&often_hidden(words), 1..=1_000, |t| t);
        kept_as_sets(&often_hidden(words), 1..=200, &narrowed, 0);
        kept_as_sets(&through_the_opened(words), 1..=200, &narrowed, 0);
    }
    random(&often_hidden(&CONES), 1..=1_000, with_kinds);
    kept_as_sets(
        &often_hidden(&CONES),
        1..=200,
        &|t| narrowed(with_kinds(t)),
        0,
    );
    kept_as_sets(
        &through_the_opened(&CONES),
        1..=200,
        &|t| narrowed(with_kinds(t)),
        0,
    );
}

fn hiding(n: &str, x: &str) -> Syntax {
    open(&format!(
        "(Lean.Parser.Command.openHiding {n} \"hiding\" [{x}])"
    ))
}

fn parent(t: &ContextTracker, head: &str) -> Option<Name> {
    let (curr, head) = (t.curr_namespace().clone(), name(head));
    let found = t.other_parent_candidate(&curr, &head, &head);
    if let Some(possible) = t.shadow.as_deref() {
        let expected = ListReference { t, possible }.other_parent_candidate(&curr, &head, &head);
        assert_eq!(found, expected, "the parent {head}");
    }
    found
}

/// A file that opens `W` and `k` namespaces, each hiding `Glob`.
fn all_hiding(k: usize, with_list: bool) -> ContextTracker {
    let mut t = tracker(&World {
        tool_namespaces: &SPACES,
        text_namespaces: &["W"],
        text_constants: &["W.N1.N2.q._@.Main._hyg.7"],
        rewritten: &["W"],
        ..World::default()
    });
    if !with_list {
        t.shadow = None;
    }
    for n in std::iter::once(&"W").chain(&SPACES[..k]) {
        t.elaborate(&hiding(n, "Glob"));
    }
    t
}

/// The parent hidden by every `open` but the last: the first entry the last one gives.
#[test]
fn a_parent_found_at_the_last_open() {
    let mut t = narrowed(all_hiding(5, true));
    assert_eq!(parent(&t, "Glob"), None);
    t.elaborate(&open(&simple("N6")));
    let first = name("_private.Main.0.W.N6.Glob");
    assert_eq!(parent(&t, "Glob"), Some(first.clone()));
    // The first hit is the structure itself: the next name.
    let (curr, head) = (Name::anonymous(), name("Glob"));
    let second = t.other_parent_candidate(&curr, &head, &first);
    let reference = ListReference {
        t: &t,
        possible: shadow(&t),
    };
    let expected = reference.other_parent_candidate(&curr, &head, &first);
    assert_eq!(second, expected);
    assert_eq!(expected, Some(name("W.N6.Glob")));
    assert!(t.possible_opens_report().narrowed > 0);
}

/// A parent with macro scopes is found only where a constant is held.
fn found_with_macro_scopes(prepare: fn(ContextTracker) -> ContextTracker) {
    let mut t = prepare(narrowed(all_hiding(5, true)));
    let held = name("W.N1.N2.q._@.Main._hyg.7");
    assert_eq!(parent(&t, "q._@.Main._hyg.7"), Some(held.clone()));
    assert_eq!(parent(&t, "r._@.Main._hyg.7"), None);
    // The same constant through an `export` whose identifier has the scopes, and through one
    // of its own alias.
    t.elaborate(&command(
        "export",
        "\"export\" N2 \"(\" [q._@.Main._hyg.7] \")\"",
    ));
    t.elaborate(&command(
        "export",
        "\"export\" N1 \"(\" [N2.q._@.Main._hyg.7] \")\"",
    ));
    let pairs: Vec<&Name> = t
        .decls
        .own
        .possible_alias_pairs()
        .map(|(_, to)| to)
        .collect();
    assert!(pairs.contains(&&held), "{pairs:?}");
    parent(&t, "q._@.Main._hyg.7");
    parent(&t, "N2.q._@.Main._hyg.7");
}

#[test]
fn a_parent_with_macro_scopes() {
    found_with_macro_scopes(|t| t);
}

/// The work after 25 opened namespaces, with the limits as they are: a parent hidden by every
/// `open`, one found at the last, one with macro scopes, and an `export` and an `open` of an
/// identifier with macro scopes. Each made 2^25 entries before step S4w.
#[test]
fn a_late_hit_does_not_make_the_list() {
    let mut t = all_hiding(24, false);
    assert_eq!(parent(&t, "Glob"), None);
    let held = name("W.N1.N2.q._@.Main._hyg.7");
    assert_eq!(parent(&t, "q._@.Main._hyg.7"), Some(held.clone()));
    assert_eq!(parent(&t, "r._@.Main._hyg.7"), None);
    t.elaborate(&command(
        "export",
        "\"export\" N2 \"(\" [q._@.Main._hyg.7] \")\"",
    ));
    let pairs: Vec<&Name> = t
        .decls
        .own
        .possible_alias_pairs()
        .map(|(_, to)| to)
        .collect();
    assert_eq!(pairs, [&held]);
    t.elaborate(&open(
        "(Lean.Parser.Command.openOnly N2 \"(\" [q._@.Main._hyg.7] \")\")",
    ));
    parent(&t, "q._@.Main._hyg.7");
    t.elaborate(&open(&simple("N25")));
    assert_eq!(parent(&t, "Glob"), Some(name("_private.Main.0.W.N25.Glob")));
    let r = t.possible_opens_report();
    assert!(
        r.largest_parent <= 20_000 && r.largest_export <= 20_000,
        "{r:?}"
    );
    assert!(r.narrowed >= 4, "{r:?}");
}

#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_faults_of_the_narrow_walks_are_seen() {
    type Check = fn(fn(ContextTracker) -> ContextTracker);
    let red = |check: Check, prepare: fn(ContextTracker) -> ContextTracker| {
        std::panic::catch_unwind(|| check(prepare)).is_err()
    };
    let late = |fault: TrackerFault| {
        (1..=60).any(|seed| {
            std::panic::catch_unwind(|| {
                let prepare = |t: ContextTracker| narrowed(t.with_fault(fault));
                sequence(seed, &often_hidden(&WORDS), &prepare, &mut Met::default());
            })
            .is_err()
        })
    };
    let scoped = |t: ContextTracker| {
        let mut t = t.with_fault(TrackerFault::ScopedHeldForgotten);
        t.possible_opens.fault = TrackerFault::ScopedHeldForgotten;
        t
    };
    assert!(!late(TrackerFault::None));
    assert!(late(TrackerFault::LateShownForgotten));
    assert!(!red(found_with_macro_scopes, |t| t));
    assert!(red(found_with_macro_scopes, scoped));
}
