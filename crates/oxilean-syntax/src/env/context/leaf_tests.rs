//! Unit tests of what travels with a leaf and of the order of the parts of one command (step
//! S4w, part B): the tracker of the leaf's moment ([`LeafMoment::at`], rule G2-1), and the
//! tracker and the observer going in step (part 3b): what a leaf's handlers declared
//! ([`ScopeObserver::handler_constants`]) enters the tracker, with the namespaces of its
//! prefixes, before the next part is elaborated; the elements of a `mutual` block are the
//! exception; the flag of the driver's landed guard is the command's, not the last leaf's
//! (part 3c); the doubt about a generated name is asked between the elements of a block (part
//! 3d); a name the pair copy holds and the members (part 3e, rule R-3e-2), the headers of a
//! block of definitions (part 3f, rule R-3f-2). Rule R-3f-1 (a name that CERTAINLY stands) has
//! no unit test: the frame has no constant of the toolchain; its rows hold it. Trees in the
//! canonical text of the gold dump.

use super::*;
use crate::canon::read_tree;
use crate::env::generated::GeneratedDoubt;
use std::collections::HashSet;

fn tree(text: &str) -> Syntax {
    read_tree(text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .syntax
}

fn def(name: &str) -> String {
    format!(
        "(Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [] [] [] [] [] [] []) (Lean.Parser.Command.definition \"def\" (Lean.Parser.Command.declId {name} []) [] []))"
    )
}

fn in_(first: &str, second: &str) -> String {
    format!("(Lean.Parser.Command.in {first} \"in\" {second})")
}

fn mutual(elements: &[String]) -> String {
    format!(
        "(Lean.Parser.Command.mutual \"mutual\" [{}] \"end\")",
        elements.join(" ")
    )
}

/// A tracker of a file `Main` whose imports have the namespaces `namespaces`; with the
/// predicate set of mode N (`doubt`), without which no handler constant enters.
fn tracker(namespaces: &[&str], doubt: bool) -> ContextTracker {
    let set: HashSet<Name> = namespaces.iter().map(|n| Name::dotted(n)).collect();
    let decls = FileDecls {
        main_module: Name::dotted("Main"),
        generated: doubt.then(|| GeneratedDoubt::new(Vec::new(), Some(Default::default()))),
        ..FileDecls::default()
    };
    ContextTracker::new(
        Options::new(),
        NamespaceSet::from_imported(set),
        Arc::new(LeanRegistration),
        decls,
    )
}

/// What the observer was handed at one leaf, for the names it asks about (in the order of
/// [`Leaves::names`]).
#[derive(Debug, PartialEq, Eq)]
struct Seen {
    /// Per name: the tracker of the moment holds it as a constant of the file.
    at: Vec<bool>,
    /// Per name: the tracker of the moment has it as a namespace.
    spaces: Vec<bool>,
}

/// An observer whose "handler" declares, at the leaf that declares `x`, the constant
/// `Hx.quot` (a name the text does not carry, with the prefix `Hx`); for a name of
/// `text_only` it hands `x` itself (a name the text carries, as a declaration's handler does).
struct Leaves {
    names: Vec<Name>,
    text_only: Vec<String>,
    seen: Vec<Seen>,
    /// What the handler of the leaf played last declared, until the tracker asks.
    made: Vec<HandlerMade>,
    /// The calls, in their order.
    calls: Vec<String>,
}

impl Leaves {
    fn new(names: &[&str]) -> Leaves {
        Leaves {
            names: names.iter().map(|n| Name::dotted(n)).collect(),
            text_only: Vec::new(),
            seen: Vec::new(),
            made: Vec::new(),
            calls: Vec::new(),
        }
    }
}

impl ScopeObserver for Leaves {
    fn push_scope(&mut self) {
        self.calls.push("push".to_owned());
    }
    fn pop_scope(&mut self) {
        self.calls.push("pop".to_owned());
    }
    fn activate(&mut self, ns: &Name) {
        self.calls.push(format!("activate {ns}"));
    }
    fn set_delimits_local(&mut self, _depth: usize) {}
    fn leaf(&mut self, stx: &Syntax, _scope: &CommandScope, moment: &LeafMoment<'_>) {
        let at = moment.at.declarations();
        self.seen.push(Seen {
            at: self.names.iter().map(|n| at.is_own(n)).collect(),
            spaces: self
                .names
                .iter()
                .map(|n| moment.at.namespaces().contains(n))
                .collect(),
        });
        let declared: Vec<String> = declared_names(stx)
            .iter()
            .map(|d| d.name.to_string())
            .collect();
        self.calls.push(format!("leaf {}", declared.join(" ")));
        for name in declared {
            let constant = if self.text_only.contains(&name) {
                Name::dotted(&name)
            } else {
                Name::dotted(&format!("H{name}.quot"))
            };
            self.made.push(HandlerMade {
                kind: stx.get_kind(),
                constants: vec![constant],
            });
        }
    }
    fn handler_constants(&mut self) -> Vec<HandlerMade> {
        self.calls.push("asked".to_owned());
        std::mem::take(&mut self.made)
    }
}

/// An expander without a macro (mode N's driver always gives the tracker one: a `mutual` block
/// is then the block one elaborator takes).
struct Never;

impl CommandExpander for Never {
    fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
        None
    }
}

fn run(t: &mut ContextTracker, names: &[&str], command: &str) -> Leaves {
    let mut observer = Leaves::new(names);
    t.elaborate_expanding(&tree(command), &mut observer, Arc::new(Never));
    observer
}

fn seen(at: &[bool], spaces: &[bool]) -> Seen {
    Seen {
        at: at.to_vec(),
        spaces: spaces.to_vec(),
    }
}

/// `def a in def b`: the second leaf's moment holds `a` (the first part's text) and not `b`
/// (its own declaration is registered after the moment).
#[test]
fn the_second_part_sees_the_first_parts_declaration() {
    let got = run(
        &mut tracker(&[], true),
        &["a", "b"],
        &in_(&def("a"), &def("b")),
    );
    assert_eq!(
        got.seen,
        vec![
            seen(&[false, false], &[false, false]),
            seen(&[true, false], &[false, false]),
        ]
    );
}

/// Part 3b, the order: the handler of the first leaf declares `Ha.quot`. The first leaf's own
/// moment does not hold it (it comes OUT of that handler); the second leaf's moment holds it
/// with the namespace `Ha` of its prefix; behind the command the tracker holds both leaves'.
/// The tracker asks right behind every leaf, before the next one is played.
#[test]
fn a_handlers_constant_stands_before_the_next_part() {
    let mut t = tracker(&[], true);
    let got = run(
        &mut t,
        &["Ha.quot", "Ha", "Hb.quot", "Hb"],
        &in_(&def("a"), &def("b")),
    );
    assert_eq!(
        got.seen,
        vec![
            seen(&[false; 4], &[false; 4]),
            seen(&[true, false, false, false], &[false, true, false, false]),
        ]
    );
    assert_eq!(
        got.calls,
        ["push", "leaf a", "asked", "leaf b", "asked", "pop"]
    );
    for constant in ["Ha.quot", "Hb.quot"] {
        assert!(t.declarations().is_own(&Name::dotted(constant)));
    }
    for ns in ["Ha", "Hb"] {
        assert!(t.namespaces().contains(&Name::dotted(ns)));
    }
    assert!(t.handler_constant_entered());
    // The flag is the command's: the same command again, whose handlers' constants the
    // tracker holds already, enters nothing new.
    run(&mut t, &[], &in_(&def("a"), &def("b")));
    assert!(!t.handler_constant_entered());
}

/// Part 3c (checker A's finding 2): the flag the driver's landed guard reads is the COMMAND's.
/// `def a in def b`: the handler of the first leaf declares `Ha.quot` (it enters), the handler
/// of the second hands `b` alone, a name the text carries (nothing enters): the flag stays
/// set. A flag decided by the last leaf that handed constants is unset here (the planted
/// fault `GuardFlagLastLeaf`, shown red by this test in the faults build).
#[test]
fn the_guards_flag_is_the_commands_not_the_last_leafs() {
    let command = tree(&in_(&def("a"), &def("b")));
    let run_with = |t: &mut ContextTracker| {
        let mut observer = Leaves::new(&[]);
        observer.text_only = vec!["b".to_owned()];
        t.elaborate_expanding(&command, &mut observer, Arc::new(Never));
        observer
    };
    let mut t = tracker(&[], true);
    let got = run_with(&mut t);
    assert_eq!(
        got.calls,
        ["push", "leaf a", "asked", "leaf b", "asked", "pop"]
    );
    assert!(t.declarations().is_own(&Name::dotted("Ha.quot")));
    assert!(!t.declarations().is_own(&Name::dotted("Hb.quot")));
    assert!(t.handler_constant_entered());
    // The other order: the entering leaf is the last one.
    let mut t = tracker(&[], true);
    let mut observer = Leaves::new(&[]);
    observer.text_only = vec!["a".to_owned()];
    t.elaborate_expanding(&command, &mut observer, Arc::new(Never));
    assert!(t.handler_constant_entered());
    // The planted fault decides by the last leaf: unset in the first order.
    #[cfg(feature = "instrument-faults")]
    {
        let mut wrong = tracker(&[], true).with_fault(TrackerFault::GuardFlagLastLeaf);
        run_with(&mut wrong);
        assert!(wrong.declarations().is_own(&Name::dotted("Ha.quot")));
        assert!(!wrong.handler_constant_entered());
    }
}

/// Part 3c (rule R-3c): what the pass recorded is played BEFORE the expander is asked about
/// the next node. `def A.a in def b`: the first part is `namespace A  def a  end A`, and its
/// `end` stands behind the last leaf; at the question about the second part the observer has
/// been played that `pop` (its rules of the moment are behind every earlier part, a scope
/// that one closed included). The order and the kind of the operations are unchanged.
#[test]
fn the_expander_is_asked_behind_the_earlier_parts() {
    use std::sync::Mutex;
    type Calls = Arc<Mutex<Vec<String>>>;
    fn joined(calls: &Calls) -> String {
        calls.lock().map(|c| c.join(" ")).unwrap_or_default()
    }
    /// An expander that notes, per question, what its observer was played so far.
    struct Asked {
        played: Calls,
        at: Mutex<Vec<(String, String)>>,
    }
    impl CommandExpander for Asked {
        fn expand(&self, _stx: &Syntax, _scope: &CommandScope) -> Option<Syntax> {
            None
        }
        fn expand_first(
            &self,
            stx: &Syntax,
            _scope: &CommandScope,
            _active: &std::collections::BTreeSet<Name>,
        ) -> Option<Syntax> {
            let note = (stx.get_kind().to_string(), joined(&self.played));
            if let Ok(mut at) = self.at.lock() {
                at.push(note);
            }
            None
        }
    }
    /// An observer that writes its operations into the expander's cell.
    struct Noting(Calls);
    impl Noting {
        fn note(&self, call: &str) {
            if let Ok(mut calls) = self.0.lock() {
                calls.push(call.to_owned());
            }
        }
    }
    impl ScopeObserver for Noting {
        fn push_scope(&mut self) {
            self.note("push");
        }
        fn pop_scope(&mut self) {
            self.note("pop");
        }
        fn activate(&mut self, _ns: &Name) {}
        fn set_delimits_local(&mut self, _depth: usize) {}
        fn leaf(&mut self, _stx: &Syntax, _scope: &CommandScope, _moment: &LeafMoment<'_>) {
            self.note("leaf");
        }
        fn handler_constants(&mut self) -> Vec<HandlerMade> {
            Vec::new()
        }
    }
    let ask = |t: &mut ContextTracker| {
        let played: Calls = Arc::new(Mutex::new(Vec::new()));
        let expander = Arc::new(Asked {
            played: played.clone(),
            at: Mutex::new(Vec::new()),
        });
        let command = tree(&in_(&def("A.a"), &def("b")));
        t.elaborate_expanding(&command, &mut Noting(played.clone()), expander.clone());
        let at = expander.at.lock().map(|a| a.clone()).unwrap_or_default();
        (at, joined(&played))
    };
    // Since fix turn 2 of package 9 (finding N-3) the steps a toolchain macro makes are
    // questions too (`section`, `namespace`, `end_local_scope`, `end`): the question about
    // the second part is the last one about a `declaration`.
    let on_decl = |at: &[(String, String)]| {
        let last = at.iter().rev().find(|(k, _)| k.ends_with(".declaration"));
        last.cloned().unwrap_or_default()
    };
    let (at, all) = ask(&mut tracker(&[], true));
    let last = on_decl(&at);
    let kinds: Vec<&str> = at
        .iter()
        .map(|(k, _)| k.rsplit('.').next().unwrap_or_default())
        .collect();
    assert_eq!(
        kinds,
        [
            "in",
            "section",
            "declaration",
            "namespace",
            "end_local_scope",
            "declaration",
            "end",
            "end_local_scope",
            "declaration",
            "end"
        ]
    );
    // The whole pass: `in` = one scope, the namespaced declaration one more.
    assert_eq!(all, "push push leaf pop leaf pop");
    // The question about `def b`: behind the first part's `pop`.
    assert_eq!(
        last,
        (
            "Lean.Parser.Command.declaration".to_owned(),
            "push push leaf pop".to_owned()
        ),
        "{at:?}"
    );
    // The planted fault asks before it plays: the first part's scope is still open for the
    // observer at that question. The pass as a whole is the same.
    #[cfg(feature = "instrument-faults")]
    {
        let (at, all) =
            ask(&mut tracker(&[], true).with_fault(TrackerFault::ExpanderBeforePendingScopes));
        assert_eq!(all, "push push leaf pop leaf pop");
        assert_eq!(
            on_decl(&at),
            (
                "Lean.Parser.Command.declaration".to_owned(),
                "push push leaf".to_owned()
            ),
            "{at:?}"
        );
    }
}

/// The elements of a `mutual` block that one elaborator takes all read the tracker as it is
/// before the FIRST element (Lean adds the block's constants together): the moment of neither
/// holds `a`, `b` or what an element's handler declared. What the handlers declared enters
/// behind the block: a part after the block sees all of it.
#[test]
fn the_elements_of_a_mutual_block_share_the_moment_before_the_block() {
    let block = mutual(&[def("a"), def("b")]);
    let names = ["a", "b", "Ha.quot", "Hb.quot"];
    let got = run(&mut tracker(&[], true), &names, &block);
    assert_eq!(
        got.seen,
        vec![
            seen(&[false; 4], &[false; 4]),
            seen(&[false; 4], &[false; 4])
        ]
    );
    let got = run(&mut tracker(&[], true), &names, &in_(&block, &def("c")));
    assert_eq!(
        got.seen,
        vec![
            seen(&[false; 4], &[false; 4]),
            seen(&[false; 4], &[false; 4]),
            seen(&[true; 4], &[false; 4]),
        ]
    );
    // Without an expander (the tracker of mode G, which reads gold's deltas and runs no
    // handler) the elements are walked one by one, each a command of its own.
    let mut observer = Leaves::new(&names);
    tracker(&[], true).elaborate_with(&tree(&block), &mut observer);
    assert_eq!(
        observer.seen,
        vec![
            seen(&[false; 4], &[false; 4]),
            seen(&[true, false, true, false], &[false; 4]),
        ]
    );
}

/// Part 3d (rule R-3d, entry S4w-42): the doubt about a generated name is asked between the
/// elements of a block, in BOTH directions. `mutual def a  def a.match_1 end` and the other
/// order: the name `a.match_1` is one Lean generates below the definition `a` while it
/// elaborates the block, so the question about it holds with `a` standing and the hit is
/// recorded; a block whose names are not below one another records nothing. Where it holds,
/// no element's handler constant is entered. The planted faults: `MutualDoubtNotAsked` hears
/// neither order (and enters the handlers' constants), `MutualDoubtEarlierOnly` only the first.
#[test]
fn the_doubt_is_asked_between_the_elements_of_a_block_in_both_directions() {
    let hits = |t: &mut ContextTracker, elements: &[String]| -> Vec<String> {
        run(t, &[], &mutual(elements));
        let taken = t.declarations().generated.as_ref().map(|g| g.take_hits());
        taken
            .unwrap_or_default()
            .into_iter()
            .map(|h| h.name.to_string())
            .collect()
    };
    let forward = [def("a"), def("a.match_1")];
    let backward = [def("a.match_1"), def("a")];
    let apart = [def("a"), def("b")];
    assert_eq!(hits(&mut tracker(&[], true), &forward), ["a.match_1"]);
    assert_eq!(hits(&mut tracker(&[], true), &backward), ["a.match_1"]);
    assert!(hits(&mut tracker(&[], true), &apart).is_empty());
    // The shared moment itself is unchanged: neither element's handler sees the other.
    let got = run(
        &mut tracker(&[], true),
        &["a", "a.match_1"],
        &mutual(&forward),
    );
    assert_eq!(
        got.seen,
        vec![
            seen(&[false; 2], &[false; 2]),
            seen(&[false; 2], &[false; 2])
        ]
    );
    // No element's handler constant is entered as known where the question holds: the part
    // behind the block sees the two declarations of the text, not what their handlers made.
    let names = ["a", "a.match_1", "Ha.quot", "Ha.match_1.quot"];
    let behind = in_(&mutual(&forward), &def("c"));
    let got = run(&mut tracker(&[], true), &names, &behind);
    assert_eq!(got.seen[2].at[2..], [false, false]);
    #[cfg(feature = "instrument-faults")]
    {
        let wrong = |f: TrackerFault| tracker(&[], true).with_fault(f);
        let mut unasked = wrong(TrackerFault::MutualDoubtNotAsked);
        let got = run(&mut unasked, &names, &behind);
        assert_eq!(got.seen[2].at[2..], [true, true]);
        assert!(hits(&mut wrong(TrackerFault::MutualDoubtNotAsked), &forward).is_empty());
        assert!(hits(&mut wrong(TrackerFault::MutualDoubtNotAsked), &backward).is_empty());
        let mut earlier = wrong(TrackerFault::MutualDoubtEarlierOnly);
        assert_eq!(hits(&mut earlier, &forward), ["a.match_1"]);
        assert!(hits(&mut wrong(TrackerFault::MutualDoubtEarlierOnly), &backward).is_empty());
    }
}

/// The operations reach the observer in the order and of the kinds the tracker records them
/// (the gate of the observer, G-OBS, rests on that): `open X in <leaf>` and a namespaced
/// declaration, with the question after each leaf and nothing else new.
#[test]
fn the_operations_keep_their_order() {
    let command = format!(
        "(Lean.Parser.Command.in (Lean.Parser.Command.open \"open\" (Lean.Parser.Command.openSimple [X])) \"in\" {})",
        def("c")
    );
    let got = run(&mut tracker(&["X"], true), &["c"], &command);
    assert_eq!(got.calls, ["push", "activate X", "leaf c", "asked", "pop"]);
    assert_eq!(got.seen, vec![seen(&[false], &[false])]);
    // `def A.B.c`: `namespace A.B def c end A.B`.
    let got = run(&mut tracker(&[], true), &["A.B.c"], &def("A.B.c"));
    assert_eq!(
        got.calls,
        [
            "push",
            "activate A",
            "push",
            "activate A.B",
            "leaf c",
            "asked",
            "pop",
            "pop"
        ]
    );
}

/// Without the predicate set (mode G: no handler runs, nothing is concluded from absence)
/// nothing enters, and an observer that answers nothing leaves the tracker as its text alone
/// makes it.
#[test]
fn nothing_enters_without_the_predicate_set() {
    let mut t = tracker(&[], false);
    let got = run(&mut t, &["Ha.quot"], &in_(&def("a"), &def("b")));
    assert_eq!(
        got.seen,
        vec![seen(&[false], &[false]), seen(&[false], &[false])]
    );
    assert!(!t.declarations().is_own(&Name::dotted("Ha.quot")));
    assert!(!t.handler_constant_entered());
    // The tracker alone (`elaborate`): the same declarations of the text.
    let mut alone = tracker(&[], true);
    alone.elaborate(&tree(&in_(&def("a"), &def("b"))));
    for name in ["a", "b"] {
        assert!(alone.declarations().is_own(&Name::dotted(name)));
    }
    assert!(!alone.declarations().is_own(&Name::dotted("Ha.quot")));
}

/// A definition-like declaration with the modifier tokens `modifiers` (of `noncomputable`,
/// `meta`, `unsafe`, `partial`, `nonrec`), the keyword (`def`, `theorem`, `example`) and the
/// universe names written behind its name.
fn headed(modifiers: &[&str], keyword: &str, name: &str, levels: &[&str]) -> String {
    let slot = |words: &[&str]| -> String {
        words
            .iter()
            .find(|w| modifiers.contains(w))
            .map_or("[]".to_owned(), |w| {
                format!("[(Lean.Parser.Command.{w} \"{w}\")]")
            })
    };
    let compute = slot(&["noncomputable", "meta"]);
    let unsafe_token = slot(&["unsafe"]);
    let rec = slot(&["partial", "nonrec"]);
    let levels = if levels.is_empty() {
        "[]".to_owned()
    } else {
        format!("[\".{{\" [{}] \"}}\"]", levels.join(" \",\" "))
    };
    let body = match keyword {
        "example" => "(Lean.Parser.Command.example \"example\" [] [])".to_owned(),
        "theorem" => format!(
            "(Lean.Parser.Command.theorem \"theorem\" (Lean.Parser.Command.declId {name} {levels}) [] [])"
        ),
        _ => format!(
            "(Lean.Parser.Command.definition \"def\" (Lean.Parser.Command.declId {name} {levels}) [] [])"
        ),
    };
    format!(
        "(Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [] [] [] [] {compute} {unsafe_token} {rec}) {body})"
    )
}

/// An inductive type with the constructors `ctors`.
fn inductive(name: &str, ctors: &[&str]) -> String {
    let ctors: Vec<String> = ctors
        .iter()
        .map(|c| {
            format!(
                "(Lean.Parser.Command.ctor [] \"|\" (Lean.Parser.Command.declModifiers [] [] [] [] [] [] []) {c} (Lean.Parser.Command.optDeclSig [] []))"
            )
        })
        .collect();
    format!(
        "(Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [] [] [] [] [] [] []) (Lean.Parser.Command.inductive \"inductive\" (Lean.Parser.Command.declId {name} []) (Lean.Parser.Command.optDeclSig [] []) [] [{}] [] (Lean.Parser.Command.optDeriving [])))",
        ctors.join(" ")
    )
}

/// The doubts a command records, in their order: the name, the rule and the sentence.
fn doubts(
    t: &mut ContextTracker,
    command: &str,
) -> Vec<(String, crate::env::generated::DoubtRule, String)> {
    run(t, &[], command);
    let taken = t.declarations().generated.as_ref().map(|g| g.take_hits());
    taken
        .unwrap_or_default()
        .into_iter()
        .map(|h| (h.name.to_string(), h.rule, h.generator))
        .collect()
}

/// Part 3f (rule R-3f-2, entry S4w-50): the headers of a block of definitions are compared by
/// their text as `check`, `checkModifiers` and `checkKinds` compare them
/// (`Lean/Elab/MutualDef.lean:75-113`): each element against the first, and the conditions of
/// one header. Where they do not agree the block records its doubt, nothing of it is
/// registered and no element reaches the observer. The planted fault
/// `MutualHeaderMixNotAsked` and a tracker without the predicate elaborate the elements.
#[test]
fn the_headers_of_a_block_of_definitions_are_compared_by_their_text() {
    let refused = |elements: &[String]| -> Option<&'static str> {
        let block = tree(&mutual(elements));
        super::decls::mutual_headers_refused(block.get_arg(1).get_args())
    };
    let d = |m: &[&str], name: &str| headed(m, "def", name, &[]);
    let t = |m: &[&str], name: &str| headed(m, "theorem", name, &[]);
    let theorems = Some("cannot mix theorems and definitions");
    let universes = Some("universe parameters mismatch");
    // Blocks Lean's checks accept.
    assert_eq!(refused(&[d(&[], "a"), d(&[], "b")]), None);
    assert_eq!(refused(&[t(&[], "a"), t(&[], "b")]), None);
    assert_eq!(refused(&[d(&["partial"], "a"), d(&["partial"], "b")]), None);
    assert_eq!(refused(&[d(&["unsafe"], "a"), d(&["unsafe"], "b")]), None);
    // `meta` is no `noncomputable` (`Modifiers.isNoncomputable`).
    assert_eq!(refused(&[d(&["meta"], "a"), d(&[], "b")]), None);
    // `checkKinds`, in both orders and for a third element against the first.
    assert_eq!(refused(&[t(&[], "a"), d(&[], "b")]), theorems);
    assert_eq!(refused(&[d(&[], "a"), t(&[], "b")]), theorems);
    assert_eq!(refused(&[d(&[], "a"), d(&[], "b"), t(&[], "c")]), theorems);
    assert_eq!(
        refused(&[headed(&[], "example", "", &[]), d(&[], "b")]),
        Some("cannot mix examples and definitions")
    );
    // `checkModifiers`.
    assert_eq!(
        refused(&[d(&["partial"], "a"), d(&[], "b")]),
        Some("cannot mix partial and non-partial definitions")
    );
    assert_eq!(
        refused(&[d(&["unsafe"], "a"), d(&[], "b")]),
        Some("cannot mix unsafe and safe definitions")
    );
    assert_eq!(
        refused(&[d(&[], "a"), d(&["noncomputable"], "b")]),
        Some("cannot mix computable and non-computable definitions")
    );
    // The universe names as written, in their order.
    let leveled = |name: &str, levels: &[&str]| headed(&[], "def", name, levels);
    assert_eq!(refused(&[leveled("a", &["u"]), d(&[], "b")]), universes);
    assert_eq!(
        refused(&[leveled("a", &["u", "v"]), leveled("b", &["u", "v"])]),
        None
    );
    assert_eq!(
        refused(&[leveled("a", &["u", "v"]), leveled("b", &["v", "u"])]),
        universes
    );
    // The conditions of ONE header, in a block of one too.
    assert_eq!(
        refused(&[t(&["unsafe"], "a")]),
        Some("'unsafe' theorems are not allowed")
    );
    assert_eq!(
        refused(&[t(&["partial"], "a")]),
        Some("'partial' theorems are not allowed")
    );
    assert_eq!(
        refused(&[t(&["meta"], "a")]),
        Some("'meta' theorems are not allowed")
    );
    assert_eq!(
        refused(&[t(&["noncomputable"], "a")]),
        Some("'theorem' subsumes 'noncomputable'")
    );
    assert_eq!(
        refused(&[d(&["noncomputable", "partial"], "a")]),
        Some("'noncomputable partial' is not allowed")
    );
    assert_eq!(
        refused(&[d(&["unsafe", "partial"], "a")]),
        Some("'unsafe' subsumes 'partial'")
    );
    // A block of types is not asked.
    assert_eq!(
        refused(&[inductive("A", &["b"]), inductive("B", &["c"])]),
        None
    );
    // Through the tracker: one doubt with the sentence of the rule, nothing registered, no
    // element handed to the observer (the part behind the block is the only leaf).
    let mix = [t(&[], "a"), d(&[], "b")];
    let got = doubts(&mut tracker(&[], true), &mutual(&mix));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "a");
    assert!(
        got[0]
            .2
            .contains("do not agree (cannot mix theorems and definitions)"),
        "{got:?}"
    );
    let behind = in_(&mutual(&mix), &def("c"));
    let mut followed = tracker(&[], true);
    let got = run(&mut followed, &["a", "b"], &behind);
    assert_eq!(got.seen, vec![seen(&[false; 2], &[false; 2])]);
    assert!(!followed.declarations().is_own(&Name::dotted("a")));
    assert!(!followed.declarations().is_own(&Name::dotted("b")));
    // Without the predicate the gap cannot be named: the landed form.
    assert!(doubts(&mut tracker(&[], false), &mutual(&mix)).is_empty());
    assert_eq!(
        run(&mut tracker(&[], false), &["a", "b"], &behind)
            .seen
            .len(),
        3
    );
    #[cfg(feature = "instrument-faults")]
    {
        let mut unasked = tracker(&[], true).with_fault(TrackerFault::MutualHeaderMixNotAsked);
        assert!(doubts(&mut unasked, &mutual(&mix)).is_empty());
        let mut unasked = tracker(&[], true).with_fault(TrackerFault::MutualHeaderMixNotAsked);
        assert_eq!(run(&mut unasked, &["a", "b"], &behind).seen.len(), 3);
    }
}

/// Part 3g (rule R-3g-1): `nonrec` in a block of two or more definitions is the doubt of the
/// block, asked before any name (`Lean/Elab/MutualDef.lean:1535-1536`); a block of one, a
/// block of types and a block without the token are not. The planted fault
/// `MutualNonrecNotAsked` and a tracker without the predicate elaborate the elements.
#[test]
fn nonrec_in_a_block_of_definitions_is_the_doubt_of_the_block() {
    let refused = |elements: &[String]| -> bool {
        let block = tree(&mutual(elements));
        super::decls::mutual_nonrec_refused(block.get_arg(1).get_args())
    };
    let d = |m: &[&str], name: &str| headed(m, "def", name, &[]);
    let t = |m: &[&str], name: &str| headed(m, "theorem", name, &[]);
    assert!(refused(&[d(&["nonrec"], "a"), d(&[], "b")]));
    assert!(refused(&[d(&[], "a"), d(&[], "b"), t(&["nonrec"], "c")]));
    // `ds.size > 1`: a block of one is not refused.
    assert!(!refused(&[d(&["nonrec"], "a")]));
    assert!(!refused(&[d(&[], "a"), d(&[], "b")]));
    assert!(!refused(&[d(&["partial"], "a"), d(&["partial"], "b")]));
    assert!(!refused(&[inductive("A", &["b"]), inductive("B", &["c"])]));
    // Through the tracker: one doubt with the sentence of the rule, nothing registered, no
    // element handed to the observer.
    let block = [d(&["nonrec"], "a"), d(&[], "b")];
    let got = doubts(&mut tracker(&[], true), &mutual(&block));
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(got[0].0, "a");
    assert!(got[0].2.contains("is written `nonrec`"), "{got:?}");
    let behind = in_(&mutual(&block), &def("c"));
    let mut followed = tracker(&[], true);
    let got = run(&mut followed, &["a", "b"], &behind);
    assert_eq!(got.seen, vec![seen(&[false; 2], &[false; 2])]);
    assert!(!followed.declarations().is_own(&Name::dotted("a")));
    assert!(!followed.declarations().is_own(&Name::dotted("b")));
    // The rule stands before the comparison of the headers (rule R-3f-2): a `nonrec`
    // theorem beside a definition is this rule's doubt.
    let both = [t(&["nonrec"], "a"), d(&[], "b")];
    let got = doubts(&mut tracker(&[], true), &mutual(&both));
    assert_eq!(got.len(), 1, "{got:?}");
    assert!(got[0].2.contains("is written `nonrec`"), "{got:?}");
    // A block of one: no doubt.
    assert!(doubts(&mut tracker(&[], true), &mutual(&[d(&["nonrec"], "a")])).is_empty());
    // Without the predicate the gap cannot be named: the landed form.
    assert!(doubts(&mut tracker(&[], false), &mutual(&block)).is_empty());
    #[cfg(feature = "instrument-faults")]
    {
        let mut unasked = tracker(&[], true).with_fault(TrackerFault::MutualNonrecNotAsked);
        assert!(doubts(&mut unasked, &mutual(&block)).is_empty());
        let mut unasked = tracker(&[], true).with_fault(TrackerFault::MutualNonrecNotAsked);
        assert_eq!(run(&mut unasked, &["a", "b"], &behind).seen.len(), 3);
    }
}

/// Part 3e (rule R-3e-2, entry S4w-47), held by unit tests in part 3f: between the elements
/// of a block a name the PAIR COPY holds (the other element standing) is the doubt
/// `Redeclared` of that exact name, in both orders; the members of an element are asked; and
/// where the copy holds a name no handler constant of the block is entered.
#[test]
fn a_name_the_pair_copy_holds_is_the_doubt_of_the_block() {
    use crate::env::generated::DoubtRule;
    let first = |t: &mut ContextTracker, command: &str| -> Option<(String, DoubtRule)> {
        doubts(t, command)
            .into_iter()
            .next()
            .map(|(name, rule, _)| (name, rule))
    };
    let held = |name: &str| Some((name.to_owned(), DoubtRule::Redeclared));
    // The constant of one element is the constructor of the other: the tracker of the shared
    // moment holds neither, only the copy with the other element standing does.
    let forward = mutual(&[inductive("A", &["b"]), inductive("A.b", &["c"])]);
    let backward = mutual(&[inductive("A.b", &["c"]), inductive("A", &["b"])]);
    assert_eq!(first(&mut tracker(&[], true), &forward), held("A.b"));
    assert_eq!(first(&mut tracker(&[], true), &backward), held("A.b"));
    // The same name twice, and no doubt between names that are apart.
    let same = mutual(&[def("a"), def("a")]);
    assert_eq!(first(&mut tracker(&[], true), &same), held("a"));
    let apart = mutual(&[inductive("A", &["b"]), inductive("B", &["c"])]);
    assert_eq!(first(&mut tracker(&[], true), &apart), None);
    // A MEMBER that stands from an earlier part: only the member's side sees it.
    let member = in_(&def("A.b"), &apart);
    assert_eq!(first(&mut tracker(&[], true), &member), held("A.b"));
    // The names asked are those the registration makes: the private name of a `private`
    // element, and of the members of a `private` type (the main module is `Main`).
    let private = |decl: String| {
        decl.replacen(
            "declModifiers [] [] []",
            "declModifiers [] [] [(Lean.Parser.Command.private \"private\")]",
            1,
        )
    };
    let hidden = mutual(&[def("b"), private(def("b"))]);
    assert_eq!(
        first(&mut tracker(&[], true), &hidden),
        held("_private.Main.0.b")
    );
    let hidden = mutual(&[inductive("A.b", &[]), private(inductive("A", &["b"]))]);
    assert_eq!(
        first(&mut tracker(&[], true), &hidden),
        held("_private.Main.0.A.b")
    );
    // Where the copy holds a name, the handlers' constants of the block are not entered:
    // the part behind the block does not see `Ha.quot`.
    let behind = in_(&same, &def("c"));
    let got = run(&mut tracker(&[], true), &["Ha.quot"], &behind);
    assert_eq!(got.seen[2].at, [false]);
    #[cfg(feature = "instrument-faults")]
    {
        let wrong = |f: TrackerFault| tracker(&[], true).with_fault(f);
        // The members are not asked: the member that stands is not heard.
        assert_eq!(
            first(&mut wrong(TrackerFault::MutualDoubtConstantsOnly), &member),
            None
        );
        // The pair question is not asked: the handlers' constants enter.
        let got = run(
            &mut wrong(TrackerFault::MutualDoubtNotAsked),
            &["Ha.quot"],
            &behind,
        );
        assert_eq!(got.seen[2].at, [true]);
    }
}
