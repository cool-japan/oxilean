//! **The moment a deferred `open N (x)` keeps** (step S4w, cost C5): its open declarations are
//! those of the scope before the command, whatever scope closed since the last one kept them, and
//! every copy shares what it has in common with the others.

use super::super::moment::Moment;
use super::super::open::{OpenState, Tables};
use super::super::possible::PossibleOpens;
use super::*;

fn only(ns: &str, ids: &str) -> Syntax {
    open(&format!(
        "(Lean.Parser.Command.openOnly {ns} \"(\" [{ids}] \")\")"
    ))
}

/// Lists that grow, shrink and change at their old end come back as they were.
#[test]
fn kept_open_declarations_are_those_of_the_scope() {
    let decl = |i: usize| {
        let ns = name(SPACES[i % SPACES.len()]);
        if i.is_multiple_of(3) {
            OpenDecl::Explicit {
                id: name("x"),
                decl_name: ns,
            }
        } else {
            let except = vec![name("y"); i % 2];
            OpenDecl::Simple { ns, except }
        }
    };
    let mut r = Random(11);
    let mut possible = PossibleOpens::default();
    let mut now: Vec<OpenDecl> = Vec::new();
    let mut kept = Vec::new();
    for _ in 0..600 {
        for _ in 0..r.next(4) {
            now.insert(0, decl(r.next(40)));
        }
        if r.next(5) == 0 {
            // A scope ends: the newest ones go, or another scope's stand in their place.
            now.drain(..r.next(now.len() + 1));
        }
        if r.next(50) == 0 {
            now.pop();
        }
        possible.keep_opens(&now);
        let tables = Tables {
            decls: &Default::default(),
            namespaces: &Default::default(),
            possible: &possible,
        };
        let st = OpenState {
            open_decls: now.clone(),
            curr_namespace: name("A"),
        };
        kept.push((Moment::new(&tables, &st), now.clone()));
    }
    for (moment, list) in &kept {
        assert_eq!(&moment.state().open_decls, list);
    }
}

/// The scope of an `open N (x)` is that of its own moment: what a section opened before it is
/// read, what is open when the reader comes is not.
fn the_scope_of_the_moment(prepare: &dyn Fn(ContextTracker) -> ContextTracker) {
    let mut t = prepare(tracker(&World {
        tool_namespaces: &SPACES,
        text_namespaces: &["W"],
        tool_constants: &["N1.x", "N2.N1.x", "N3.N1.x"],
        rewritten: &["W"],
        ..World::default()
    }));
    let commands = [
        open(&simple("W")),
        only("N1", "x"),
        section(),
        open(&simple("N2")),
        only("N1", "x"),
        end(None),
        section(),
        open(&simple("N3")),
        only("N1", "x"),
        end(None),
        only("N1", "x"),
    ];
    for (at, stx) in commands.iter().enumerate() {
        t.elaborate(stx);
        // Nothing is read before the end, so every command answers for its own moment.
        if at + 1 == commands.len() {
            assert_eq!(list(&t, true), shadow(&t));
        }
    }
    assert_eq!(t.possible_opens_report().deferred, 4);
}

#[test]
fn a_deferred_open_reads_the_scope_of_its_moment() {
    the_scope_of_the_moment(&|t| t);
}

/// A constant that enters after the command is none of its results, and a file of many such
/// commands is taken down without a call per command on the stack.
#[test]
fn many_deferred_opens_one_after_the_other() {
    let mut t = opened(3, false);
    for i in 0..6_000 {
        if i % 100 == 0 {
            t.elaborate(&def(&format!("c{i}")));
        }
        t.elaborate(&only("N1", "x"));
    }
    assert_eq!(t.possible_opens_report().deferred, 6_000);
    drop(t);
}

#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_fault_of_the_kept_scope_is_seen() {
    let red = |fault: TrackerFault| {
        let check = || the_scope_of_the_moment(&|t| t.with_fault(fault));
        std::panic::catch_unwind(check).is_err()
    };
    assert!(!red(TrackerFault::None));
    assert!(red(TrackerFault::KeptScopeStale));
}
