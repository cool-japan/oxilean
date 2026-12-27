//! **The description of the possible open declarations against the list** (step S4v, ninth
//! run): on generated command sequences every reader's answers, in order, are those of the
//! eighth run's algorithm ([`super::open_reference`]), and the work is counted, never timed.

use super::open_reference::ListReference;
use super::*;
use crate::canon::read_tree;
use crate::env::decls::{DeclFlags, ModuleDecls, ModuleView};
use crate::env::generated::{
    AbsorbedSet, Cone, DeclKind, GeneratedDoubt, StoredTactic, TouchedPattern,
};
use crate::env::names::{ModuleNamespaces, OpenSource};
use std::collections::{BTreeSet, HashSet};
use std::ops::ControlFlow;

pub(super) mod deferred_tests;
mod narrowed_tests;
mod reviewed_tests;
mod snapshots_tests;
pub(super) mod targets_tests;

fn tree(text: &str) -> Syntax {
    read_tree(text)
        .unwrap_or_else(|e| panic!("{text}: {e}"))
        .syntax
}

fn command(kind: &str, rest: &str) -> Syntax {
    tree(&format!("(Lean.Parser.Command.{kind} {rest})"))
}

fn open(form: &str) -> Syntax {
    command("open", &format!("\"open\" {form}"))
}

fn simple(ids: &str) -> String {
    format!("(Lean.Parser.Command.openSimple [{ids}])")
}

fn namespace(n: &str) -> Syntax {
    command("namespace", &format!("\"namespace\" {n}"))
}

fn section() -> Syntax {
    command(
        "section",
        "(Lean.Parser.Command.sectionHeader [] [] [] []) \"section\" []",
    )
}

fn end(n: Option<&str>) -> Syntax {
    match n {
        Some(n) => command("end", &format!("\"end\" [{n} []]")),
        None => command("end", "\"end\" []"),
    }
}

fn def(name: &str) -> Syntax {
    tree(&format!(
        "(Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [] [] [] [] [] [] []) (Lean.Parser.Command.definition \"def\" (Lean.Parser.Command.declId {name} []) [] []))"
    ))
}

fn attribute(id: &str) -> Syntax {
    command(
        "attribute",
        &format!("\"attribute\" \"[\" [(Lean.Parser.Term.attrInstance (Lean.Parser.Term.attrKind []) (Lean.Parser.Attr.simple ext []))] \"]\" [{id}]"),
    )
}

/// What the imports of a test file hold: the module `Tool` is the toolchain's, `Text` was read
/// from its text.
#[derive(Default)]
struct World<'a> {
    tool_namespaces: &'a [&'a str],
    text_namespaces: &'a [&'a str],
    tool_constants: &'a [&'a str],
    text_constants: &'a [&'a str],
    rewritten: &'a [&'a str],
    aliases: &'a [(&'a str, &'a str)],
    possible_aliases: &'a [(&'a str, &'a str)],
    import_all: &'a [&'a str],
}

/// The name `n`, a component of digits as a number; the anonymous one for the empty text.
fn name(n: &str) -> Name {
    if n.is_empty() {
        Name::anonymous()
    } else {
        Name::from_display(n).unwrap_or_else(|e| panic!("{n}: {e:?}"))
    }
}

fn names(list: &[&str]) -> Vec<Name> {
    list.iter().map(|n| name(n)).collect()
}

fn tracker(w: &World<'_>) -> ContextTracker {
    let (tool, text) = (Name::dotted("Tool"), Name::dotted("Text"));
    let mut spaces = ModuleNamespaces::default();
    spaces.add(&tool, names(w.tool_namespaces));
    spaces.add(&text, names(w.text_namespaces));
    let mut index = ModuleDecls::new();
    let (a, b) = (index.intern(&tool), index.intern(&text));
    let flags = DeclFlags {
        protected: false,
        exported: true,
    };
    for (m, list) in [(a, w.tool_constants), (b, w.text_constants)] {
        for c in names(list) {
            index.add_const(m, c, flags);
        }
    }
    for (alias, target) in w.aliases {
        index.add_alias(b, name(alias), name(target));
    }
    for (alias, target) in w.possible_aliases {
        index.add_possible_alias(b, name(alias), name(target));
    }
    let loaded = spaces.loaded_mask(&|_| true);
    let doubt = GeneratedDoubt::new(vec![false, true], Some(Default::default()))
        .with_imported_aux(Some(Default::default()))
        .with_imported_extending(Some(Default::default()))
        .with_imported_touched(Some(Default::default()))
        .with_imported_parentless(Some(Default::default()))
        .with_imported_kinds(Some(Default::default()))
        .with_imported_structs(Some(Default::default()))
        .with_imported_rewritten(Some(names(w.rewritten).into_iter().collect()))
        .with_imported_variable_let_recs(Some(Default::default()))
        .with_imported_stored_tactics(Some(StoredTactic::None));
    let decls = FileDecls {
        imported: crate::env::decls::ImportedDecls::new(Arc::new(index), &|_| ModuleView::All),
        main_module: Name::dotted("Main"),
        import_all: names(w.import_all).into(),
        is_module: !w.import_all.is_empty(),
        generated: Some(doubt),
        ..FileDecls::default()
    };
    let mut t = ContextTracker::new(
        Options::new(),
        NamespaceSet::from_modules(Arc::new(spaces), loaded),
        Arc::new(LeanRegistration),
        decls,
    );
    t.shadow = Some(Vec::new());
    t
}

fn shadow(t: &ContextTracker) -> &[OpenDecl] {
    t.shadow.as_deref().unwrap_or_default()
}

/// The list as the description gives it; the deferred commands left out (`all` false) or
/// computed.
fn list(t: &ContextTracker, all: bool) -> Vec<OpenDecl> {
    let mut walk = t.possible_opens.walk();
    let found = if all {
        walk.everything()
    } else {
        let mut out = Vec::new();
        let _ = walk.each_open(None, &mut |d| {
            out.push(d.clone());
            ControlFlow::Continue(())
        });
        out
    };
    let mut out: Vec<OpenDecl> = Vec::new();
    for d in found {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

fn simples(list: &[OpenDecl]) -> Vec<(Name, Vec<Name>)> {
    list.iter()
        .filter_map(|d| match d {
            OpenDecl::Simple { ns, except } => Some((ns.clone(), except.clone())),
            OpenDecl::Explicit { .. } => None,
        })
        .collect()
}

/// A small generator (xorshift): the sequences are the same in every run.
struct Random(u64);

impl Random {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.next(list.len())]
    }
}

const IDS: [&str; 12] = [
    "A",
    "B",
    "C",
    "W",
    "T",
    "A.B",
    "T.A",
    "_root_.A",
    "W.A",
    "x",
    "A._@.Main._hyg.7",
    "_private.Main.0.W",
];
/// The list algorithm makes a product of an `open N (x)`, an `export N (x)` and a parent's
/// resolution with every entry: above this many entries a sequence leaves them out (one took
/// minutes in the reference; finding A4).
const PRODUCTS: usize = 60;

const CONSTS: [&str; 9] = [
    "x",
    "y",
    "A.x",
    "B.y",
    "T.x",
    "_root_.x",
    "x._@.Main._hyg.7",
    "W.x",
    "x.y",
];

/// The names the random commands are made of.
struct Words {
    ids: &'static [&'static str],
    consts: &'static [&'static str],
    rewritten: [&'static [&'static str]; 6],
    tool_namespaces: &'static [&'static str],
    text_namespaces: &'static [&'static str],
    text_constants: &'static [&'static str],
    aliases: &'static [(&'static str, &'static str)],
    possible_aliases: &'static [(&'static str, &'static str)],
    /// The names of `namespace` and `def` commands.
    spaces: &'static [&'static str],
    defs: &'static [&'static str],
    /// The definitions that become rewritten later.
    later: &'static [&'static str],
    /// The aliases that come later, and their targets.
    alias: &'static [&'static str],
    target: &'static [&'static str],
    structures: &'static [&'static str],
    /// The targets no text writes.
    unusual: &'static [&'static str],
    /// What else can change the predicate between two commands; `None`: only a definition that
    /// becomes rewritten.
    event: Option<Event>,
}

/// Changes the predicate of a tracker and says how.
type Event = fn(&mut ContextTracker, &mut Random) -> String;

const WORDS: Words = Words {
    ids: &IDS,
    consts: &CONSTS,
    rewritten: [
        &["W"],
        &["W", "A"],
        &["T.A", "B"],
        &["W", "_@"],
        &["C"],
        &["W", ""],
    ],
    tool_namespaces: &["A", "B", "T", "T.A"],
    text_namespaces: &[
        "",
        "W",
        "C",
        "A.B",
        "_private.Main.0.W",
        "W.A._@.Main._hyg.7",
    ],
    text_constants: &["x", "B.y", "W", "T.x", "A.B.x", "W.x._@.Main._hyg.7"],
    aliases: &[("W.A.x", "Tgt.a"), ("Tgt.a", "Tgt.b"), ("A.B.y", "Tgt.c")],
    possible_aliases: &[("W.T.x", "Tgt.d"), ("Tgt.d", "Tgt.e")],
    spaces: &["A", "W", "T", "C"],
    defs: &["x", "A.x", "T.y", "W.T.x", "C"],
    later: &["A", "B", "T", "A.B"],
    alias: &["W.x", "W.A.y", "T.B.x", "B.x"],
    target: &["Tgt.a", "Tgt.d"],
    structures: &["x", "A.x", "T.x", "W.x"],
    unusual: &["", "_root_", "x.1", "_root_.1"],
    event: None,
};

/// Names with a NUMBER at every place: no text makes one, but a private name has one, and an
/// identifier with a number can complete the private prefix that an entry starts.
const NUMBERS: Words = Words {
    ids: &[
        "A",
        "W",
        "_root_",
        "_private",
        "_private.Main",
        "Main",
        "0",
        "0.W",
        "Main.0.W",
        "Main.0",
        "_private.Main.0.W",
        "_private.Text.0.A",
        "A.1",
        "1.B",
        "0.A",
        "Nope",
        "0.A._@.Main._hyg.7",
    ],
    consts: &[
        "x",
        "0.x",
        "Main.0.x",
        "_private.Main.0.x",
        "0.A.x",
        "A.x",
        "1.x",
        "x.1",
        "W.0.x",
        "_root_.0.x",
        "0.x._@.Main._hyg.7",
    ],
    rewritten: [
        &["", "W"],
        &["_private.Main", "W"],
        &["_private"],
        &["", "_private.Main"],
        &["W", "A.1"],
        &["0", "W.0"],
    ],
    tool_namespaces: &["A", "B", "W.A"],
    text_namespaces: &[
        "",
        "W",
        "_private",
        "_private.Main",
        "_private.Main.0",
        "_private.Main.0.W",
        "_private.Main.A",
        "0.W",
        "A.1",
        "A.1.B",
        "0.A._@.Main._hyg.7",
    ],
    text_constants: &["x", "0.x", "A.1.x", "W.0.x", "_private.Main.0.W.x"],
    aliases: &[
        ("W.0.x", "Tgt.a"),
        ("Tgt.a", "_private.Main.0.Tgt.b"),
        ("_private.Main.0.x", "Tgt.1"),
        ("_private.Main.A.0.x", "Tgt.c"),
        ("x", "0.Tgt"),
    ],
    possible_aliases: &[("0.x", "Tgt.d"), ("Tgt.d", "Tgt.0.e")],
    spaces: &["A", "W", "_private", "_private.Main", "A.1"],
    defs: &["x", "A.x", "0.x", "A.1", "W.0.y"],
    later: &[
        "",
        "A",
        "_private",
        "_private.Main",
        "_private.Main.0.W",
        "1.B",
    ],
    alias: &["W.x", "W.0.A.x", "_private.Main.0.A.x", "1.x"],
    target: &["Tgt.a", "Tgt.0.d", "_private.Main.0.Tgt.e"],
    structures: &["x", "A.x", "0.x", "W.0.x"],
    unusual: &[
        "",
        "_root_",
        "0.x",
        "Main.0.x",
        "_private.Main.0.x",
        "_root_._private.Main.0.x",
        "x.0",
    ],
    event: None,
};

/// Names for the rules of `env::generated` below which everything is in doubt (step S4w,
/// module `cones`): a component below a constant with and without a kind (`T.low`, `D.match_1`,
/// `P.ext`, `P.casesOn`), a touched constant (`F`), `_…`, `inst…`, the `let rec` of a `variable` command, names
/// of the shape of a root auxiliary (rule R1) as identifiers and as namespaces, and names inside a
/// private prefix.
const CONES: Words = Words {
    ids: &[
        "A",
        "B",
        "T",
        "low",
        "P",
        "ext",
        "D.match_1",
        "_aux",
        "instQ",
        "Nq.go",
        "F.low",
        "T.low",
        "_private",
        "match_2",
        "0.A",
        "match_1",
        "unsafe_2",
        "match_1_2",
        "D.unsafe_2",
    ],
    consts: &[
        "x",
        "y",
        "low.x",
        "A.x",
        "T.low.x",
        "_root_.x",
        "ext",
        "x._@.Main._hyg.7",
        "0.x",
        "casesOn",
        "match_1",
        "unsafe_2",
        "match_1_2",
        "A.match_1",
    ],
    rewritten: [&[], &["W"], &["A.B"], &[], &["T.A"], &[]],
    tool_namespaces: &["A", "B", "A.B"],
    text_namespaces: &["T", "P", "P.ext", "D", "_private.Main.0.T", "T.A"],
    text_constants: &["T", "P", "D", "T.x", "A.x", "_private.Main.0.T", "_private"],
    aliases: &[
        ("T.low.x", "Tgt.a"),
        ("Tgt.a", "Tgt.b"),
        ("P.ext.A.y", "Tgt.c"),
    ],
    possible_aliases: &[("_aux.x", "Tgt.d"), ("Tgt.d", "Tgt.e")],
    spaces: &["A", "T", "P", "_private.Main.0"],
    defs: &["x", "A", "T.low", "P.ext", "D", "F", "A.x"],
    later: &["A", "T.low"],
    alias: &["T.low.A.x", "A.low.x", "F.low.x", "x"],
    target: &["Tgt.a", "Tgt.d"],
    structures: &["x", "A.x", "T.x", "T"],
    unusual: &["", "_root_", "low.A", "0.x"],
    event: Some(change_the_predicate),
};

/// The kinds and the structure sets the import `Text` of [`CONES`] records.
fn with_kinds(mut t: ContextTracker) -> ContextTracker {
    if let Some(g) = t.decls.generated.as_mut() {
        let kinds = [("P", DeclKind::Structure), ("D", DeclKind::Definition)];
        *g = g
            .with_imported_kinds(Some(kinds.map(|(n, k)| (name(n), k)).into()))
            .with_imported_parentless(Some((
                [name("P")].into(),
                [name("P.ext"), name("P.ext_iff")].into(),
            )));
    }
    t
}

/// One of the later events that write what the rules read.
fn change_the_predicate(t: &mut ContextTracker, r: &mut Random) -> String {
    let form = r.next(9);
    if form == 0 {
        t.elaborate(&attribute("F"));
        return "touched F".to_string();
    }
    let constant = r.pick(&["T", "P", "D", "T.low", "P.ext", "A", "_private.Main.0.P"]);
    let Some(g) = t.decls.generated.as_mut() else {
        return String::new();
    };
    match form {
        1 => g.note_rewritten(&name(constant), "a macro"),
        2 => g.note_variable_let_rec(&name("Nq.go")),
        // Was the mark of a `variable` command; kept so that the other arms draw as before.
        3 => {}
        4 => g.note_stored_tactic(StoredTactic::Written),
        5 => g.note_instance_generator(&Name::anonymous(), "an instance"),
        6 => g.note_written_aux(&name("ext")),
        7 => g.note_extending(&name(constant)),
        // A private structure of the user name, or a refused declaration.
        _ => g.note_parentless(&name(constant), Default::default()),
    }
    format!("event {form} {constant}")
}

/// What one run of the differential test met, so that the test can show it met everything.
#[derive(Debug, Default)]
struct Met {
    commands: usize,
    entries: usize,
    absorbed: usize,
    plain: usize,
    deferred: usize,
    evaluated: usize,
    dropped: usize,
    patterns: usize,
    alias_targets: usize,
    parents: usize,
    scoped: usize,
    exports: usize,
    private: usize,
    hidden: usize,
    /// Touched identifiers that completed a private prefix an absorbed entry starts.
    completed: usize,
    /// Entries inside a private prefix.
    inside: usize,
}

/// Whether `n` is a part of a private prefix: `_private`, `_private.Main`.
fn is_inside(n: &Name) -> bool {
    n.get_root() == Name::mk_simple("_private") && !crate::command::names::is_private_name(n)
}

/// The names near `n`: its prefixes, itself with a component more, another last one.
fn near(n: &Name) -> Vec<Name> {
    let mut out = vec![Name::mk_str(n, "x"), Name::mk_str(n, "Zz"), n.get_prefix()];
    out.push(Name::mk_str(&n.get_prefix(), "Zz"));
    out.push(mk_private_name(&Name::dotted("Main"), n));
    out.push(mk_private_name(&Name::dotted("Other"), n));
    out.push(mk_private_name(&Name::dotted("Text"), n));
    out.push(crate::command::names::private_to_user_name(n));
    out
}

/// The membership of the description against the list.
fn compare_members(t: &ContextTracker, context: &str) {
    let list: HashSet<(Name, Vec<Name>)> = simples(shadow(t)).into_iter().collect();
    let plain: HashSet<(Name, Vec<Name>)> = t.possible_opens.plain_entries().into_iter().collect();
    let hidings: HashSet<Vec<Name>> = list
        .iter()
        .map(|(_, h)| h.clone())
        .chain([Vec::new(), names(&["x"]), names(&["y"])])
        .collect();
    let asked: HashSet<Name> = list
        .iter()
        .flat_map(|(n, _)| near(n).into_iter().chain([n.clone()]))
        .collect();
    let set = t.possible_opens.absorbed();
    for n in &asked {
        for h in &hidings {
            let key = (n.clone(), h.clone());
            let held = set.holds(n, false, &|x| x == h.as_slice()) || plain.contains(&key);
            assert_eq!(
                held,
                list.contains(&key),
                "{context}: member {n} hiding {h:?}"
            );
        }
    }
    // The enumeration of the absorbed part, against the automaton.
    let mut seen = HashSet::new();
    set.each_entry(&mut |n, h| {
        assert!(seen.insert((n.clone(), h.to_vec())), "{context}: {n} twice");
        true
    });
    let expected: HashSet<(Name, Vec<Name>)> = list
        .iter()
        .filter(|(n, h)| set.holds(n, false, &|x| x == h.as_slice()))
        .cloned()
        .collect();
    assert_eq!(seen, expected, "{context}: the enumeration");
}

/// An attribute on `id`: the touched names against the list's, and every pattern written and
/// read back.
fn compare_touched(t: &mut ContextTracker, id: &str, met: &mut Met, context: &str) {
    let target = names(&[id])[0].erase_macro_scopes();
    met.completed += usize::from(simples(shadow(t)).iter().any(|(n, hiding)| {
        !crate::command::names::is_private_name(n)
            && !hiding.contains(&target)
            && t.possible_opens.absorbed().holds(n, false, &|_| true)
            && crate::command::names::is_private_name(&n.append(&target))
    }));
    let curr = t.curr_namespace().clone();
    let expected: BTreeSet<Name> = ListReference {
        t,
        possible: shadow(t),
    }
    .touched(&[target], &curr)
    .into_iter()
    .collect();
    let before = t.clone();
    // On an empty record, so that this command alone answers.
    if let Some(g) = t.decls.generated.as_mut() {
        *g = g.without_touched();
    }
    // The anonymous identifier, as `deriving instance` hands it over.
    t.elaborate(&attribute(if id.is_empty() {
        "(hygieneInfo [anonymous])"
    } else {
        id
    }));
    let g = t.decls.generated.as_ref().expect("mode N");
    let (found, rest) = g.touched_for_summary(usize::MAX);
    assert!(rest.is_empty());
    let found: BTreeSet<Name> = found.into_iter().collect();
    assert_eq!(found, expected, "{context}: touched by {id}");
    let (by_name, patterns) = g.touched_for_summary(0);
    met.patterns += patterns.len();
    met.alias_targets += usize::from(by_name.iter().any(|n| n.get_root() == Name::dotted("Tgt")));
    met.private += usize::from(expected.iter().any(crate::command::names::is_private_name));
    let json = serde_json::to_string(&patterns).expect("patterns as JSON");
    let back: Vec<TouchedPattern> = serde_json::from_str(&json).expect("patterns from JSON");
    assert_eq!(back, patterns, "{context}");
    let importer = GeneratedDoubt::new(vec![true], Some(Default::default()))
        .with_imported_touched(Some(by_name.into_iter().collect()))
        .with_imported_touched_patterns(back);
    let asked: BTreeSet<Name> = expected
        .iter()
        .flat_map(|n| near(n).into_iter().chain([n.clone()]))
        .collect();
    for n in &asked {
        assert_eq!(
            g.is_touched(n),
            expected.contains(n),
            "{context}: {n} touched by {id}"
        );
        assert_eq!(
            importer.is_touched_by_import(n),
            expected.contains(n),
            "{context}: {n} touched by {id}, read back"
        );
    }
    *t = before;
}

/// One sequence of random commands.
fn sequence(
    seed: u64,
    words: &Words,
    prepare: &dyn Fn(ContextTracker) -> ContextTracker,
    met: &mut Met,
) {
    let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let w = World {
        tool_namespaces: words.tool_namespaces,
        text_namespaces: words.text_namespaces,
        tool_constants: &["A.x", "W.T.x", "Tgt.c"],
        text_constants: words.text_constants,
        rewritten: words.rewritten[r.next(6)],
        aliases: words.aliases,
        possible_aliases: words.possible_aliases,
        import_all: if r.next(3) == 0 { &["Text"] } else { &[] },
    };
    let mut t = prepare(tracker(&w));
    let mut scopes: Vec<Option<&str>> = Vec::new();
    let mut log = String::new();
    for _ in 0..4 + r.next(9) {
        let form = r.next(20);
        if shadow(&t).len() > PRODUCTS && matches!(form, 8 | 9 | 19) {
            continue;
        }
        let (what, stx) = match form {
            0..=5 => {
                let ids: Vec<&str> = (0..1 + r.next(3)).map(|_| r.pick(words.ids)).collect();
                let ids = ids.join(" ");
                (format!("open {ids}"), open(&simple(&ids)))
            }
            6 | 7 => {
                let (n, x) = (r.pick(words.ids), r.pick(words.consts));
                met.hidden += 1;
                (
                    format!("open {n} hiding {x}"),
                    open(&format!(
                        "(Lean.Parser.Command.openHiding {n} \"hiding\" [{x}])"
                    )),
                )
            }
            8 => {
                let (n, x, y) = (
                    r.pick(words.ids),
                    r.pick(words.consts),
                    r.pick(words.consts),
                );
                (
                    format!("open {n} ({x} {y})"),
                    open(&format!(
                        "(Lean.Parser.Command.openOnly {n} \"(\" [{x} {y}] \")\")"
                    )),
                )
            }
            9 => {
                let (n, x, y) = (
                    r.pick(words.ids),
                    r.pick(words.consts),
                    r.pick(words.consts),
                );
                (
                    format!("open {n} renaming {x} -> {y}"),
                    open(&format!("(Lean.Parser.Command.openRenaming {n} \"renaming\" [(Lean.Parser.Command.openRenamingItem {x} \"→\" {y})])")),
                )
            }
            10 => {
                let (a, b) = (r.pick(words.ids), r.pick(words.ids));
                (
                    format!("open {a} in def {b}"),
                    tree(&format!(
                        "(Lean.Parser.Command.in (Lean.Parser.Command.open \"open\" {}) \"in\" (Lean.Parser.Command.declaration (Lean.Parser.Command.declModifiers [] [] [] [] [] [] []) (Lean.Parser.Command.definition \"def\" (Lean.Parser.Command.declId {b} []) [] [])))",
                        simple(a)
                    )),
                )
            }
            11 | 12 => {
                let n = r.pick(words.spaces);
                scopes.push(Some(n));
                (format!("namespace {n}"), namespace(n))
            }
            13 => {
                scopes.push(None);
                ("section".to_string(), section())
            }
            14 | 15 => {
                let Some(top) = scopes.pop() else { continue };
                (format!("end {}", top.unwrap_or_default()), end(top))
            }
            16 => {
                let n = r.pick(words.defs);
                (format!("def {n}"), def(n))
            }
            17 => {
                // A definition becomes rewritten after it may have been opened.
                if let Some(event) = words.event {
                    log.push_str(&format!("{}; ", event(&mut t, &mut r)));
                    continue;
                }
                let n = r.pick(words.later);
                log.push_str(&format!("rewritten {n}; "));
                if let Some(g) = t.decls.generated.as_mut() {
                    g.note_rewritten(&name(n), "a macro");
                }
                continue;
            }
            18 => {
                let (a, b) = (r.pick(words.alias), r.pick(words.target));
                log.push_str(&format!("alias {a} {b}; "));
                t.decls.own.add_alias(name(a), name(b));
                continue;
            }
            _ => {
                let (n, x) = (r.pick(words.ids), r.pick(words.consts));
                (
                    format!("export {n} ({x})"),
                    command("export", &format!("\"export\" {n} \"(\" [{x}] \")\"")),
                )
            }
        };
        log.push_str(&what);
        log.push_str("; ");
        let context = format!("seed {seed}: {log}");
        if stx.is_of_kind(&Name::dotted("Lean.Parser.Command.export")) {
            let st = t.open_state();
            let expected = ListReference {
                t: &t,
                possible: shadow(&t),
            }
            .lean_export_aliases(&stx, &st);
            assert_eq!(t.lean_export_aliases(&stx, &st), expected, "{context}");
            met.exports += expected.len();
        }
        t.elaborate(&stx);
        met.commands += 1;
        assert_eq!(
            simples(&list(&t, false)),
            simples(shadow(&t)),
            "{context}: the order of the simple entries"
        );
        compare_members(&t, &context);
        // A structure's parent: the first candidate.
        let head = names(&[r.pick(words.consts)])[0].clone();
        let structure = names(&[r.pick(words.structures)])[0].clone();
        let id = r.pick(words.consts);
        let unusual = r.pick(words.unusual);
        if shadow(&t).len() > PRODUCTS {
            compare_touched(&mut t, unusual, met, &context);
            if shadow(&t).len() > 100 {
                break;
            }
            continue;
        }
        let curr = t.curr_namespace().clone();
        let expected = ListReference {
            t: &t,
            possible: shadow(&t),
        }
        .other_parent_candidate(&curr, &head, &structure);
        assert_eq!(
            t.other_parent_candidate(&curr, &head, &structure),
            expected,
            "{context}: the parent {head}"
        );
        met.parents += usize::from(expected.is_some());
        met.scoped += usize::from(head.has_macro_scopes());
        compare_touched(&mut t, id, met, &context);
        compare_touched(&mut t, unusual, met, &context);
    }
    // The whole list with the deferred commands computed now, long after them.
    assert_eq!(
        list(&t, true),
        shadow(&t),
        "seed {seed}: {log}: the whole list"
    );
    let report = t.possible_opens_report();
    met.entries += shadow(&t).len();
    met.inside += simples(shadow(&t))
        .iter()
        .filter(|(n, _)| is_inside(n))
        .count();
    met.absorbed += report.roots;
    met.plain += report.plain;
    met.deferred += report.deferred;
    met.evaluated += report.evaluations;
    met.dropped += t.possible_opens.absorbed().sizes().2;
}

/// The differential test (brief 5.2): membership, near misses, order, first parent, touched
/// names, `export` aliases, and the deferred commands.
fn differential(words: &Words, seeds: std::ops::RangeInclusive<u64>, least: usize) -> Met {
    let mut met = Met::default();
    for seed in seeds {
        let began = std::time::Instant::now();
        sequence(seed, words, &|t| t, &mut met);
        let took = began.elapsed().as_millis();
        if seed % 1_000 == 0 || took > 5_000 {
            println!("seed {seed}: {took} ms; {} commands so far", met.commands);
        }
    }
    println!("{met:?}");
    // The sequences met every form.
    for n in [
        met.commands,
        met.entries,
        met.absorbed,
        met.plain,
        met.deferred,
        met.evaluated,
        met.dropped,
        met.patterns,
        met.alias_targets,
        met.parents,
        met.scoped,
        met.exports,
        met.private,
        met.hidden,
    ] {
        assert!(n >= least, "{met:?}");
    }
    met
}

#[test]
fn every_reader_answers_as_the_list_did() {
    differential(&WORDS, 1..=200, 10);
}

/// The same with numbers in the names: opened identifiers, touched targets, namespaces,
/// aliases, renamings and `hiding` lists, over rewritten names that lie inside a private prefix
/// (finding S1 of the final check of the ninth run and what a third look at its class found).
#[test]
fn every_reader_answers_as_the_list_did_with_numbers() {
    let met = differential(&NUMBERS, 1..=200, 10);
    assert!(met.completed >= 10 && met.inside >= 10, "{met:?}");
}

/// The same over many more sequences.
#[test]
#[ignore = "long: 5,000 sequences"]
fn every_reader_answers_as_the_list_did_with_numbers_long() {
    let met = differential(&NUMBERS, 201..=5_200, 200);
    assert!(met.completed >= 200 && met.inside >= 200, "{met:?}");
}

/// The same over many more sequences (minutes, in a release build).
#[test]
#[ignore = "long: 20,000 sequences"]
fn every_reader_answers_as_the_list_did_long() {
    differential(&WORDS, 201..=20_200, 1_000);
}

const SPACES: [&str; 25] = [
    "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9", "N10", "N11", "N12", "N13", "N14", "N15",
    "N16", "N17", "N18", "N19", "N20", "N21", "N22", "N23", "N24", "N25",
];

/// A file that opens the rewritten definition `W` and then `k` namespaces.
fn opened(k: usize, with_list: bool) -> ContextTracker {
    let mut t = tracker(&World {
        tool_namespaces: &SPACES,
        text_namespaces: &["W"],
        tool_constants: &["N1.x", "N1.y"],
        rewritten: &["W"],
        ..World::default()
    });
    if !with_list {
        t.shadow = None;
    }
    t.elaborate(&open(&simple("W")));
    for n in &SPACES[..k] {
        t.elaborate(&open(&simple(n)));
    }
    t
}

/// The count of work (brief 5.1). The list algorithm, at k = 12, stores about 2^12 entries (the
/// failure of the code before this run); the description stays small at 12 and at 20.
#[test]
fn the_work_of_open_does_not_double() {
    let t = opened(12, true);
    assert_eq!(shadow(&t).len(), (1 << 12) - 1);
    assert_eq!(list(&t, false), shadow(&t));
    for k in [12, 20] {
        let mut t = opened(k, false);
        let r = t.possible_opens_report();
        assert!(r.questions <= 1_000, "{k}: {r:?}");
        assert!(r.steps + r.roots + r.plain <= 100, "{k}: {r:?}");
        // `open N (x y)`: no product; nothing is computed until a reader resolves `x`.
        t.elaborate(&open("(Lean.Parser.Command.openOnly N1 \"(\" [x y] \")\")"));
        let r = t.possible_opens_report();
        assert_eq!((r.deferred, r.evaluations), (1, 0));
        // A declaring attribute: one pattern, and still no evaluation.
        t.elaborate(&attribute("A.b"));
        let r = t.possible_opens_report();
        assert_eq!((r.patterns, r.evaluations), (1, 0));
        let g = t.decls.generated.as_ref().expect("mode N");
        assert!(g.is_touched(&Name::dotted("W.N1.N3.N7.A.b")));
        assert!(!g.is_touched(&Name::dotted("W.N3.N1.A.b")));
        // The first candidate of a parent: the walk stops there.
        let mut walk = t.possible_opens.walk();
        let mut first = None;
        let _ = walk.each_open(None, &mut |d| {
            first = Some(d.clone());
            ControlFlow::Break(())
        });
        assert_eq!(
            first,
            Some(OpenDecl::Simple {
                ns: Name::dotted("W.N1"),
                except: Vec::new()
            })
        );
        assert!(walk.work() <= 20, "{}", walk.work());
    }
}

/// No operation walks the derivations of an entry (finding F2 of the check of the brief): the
/// same identifier opened 25 times gives at most 26 entries.
#[test]
fn an_identifier_opened_again_and_again() {
    let mut t = tracker(&World {
        tool_namespaces: &["N1"],
        text_namespaces: &["W", "W.N1"],
        rewritten: &["W"],
        ..World::default()
    });
    t.elaborate(&open(&simple("W")));
    for _ in 0..25 {
        t.elaborate(&open(&simple("N1")));
    }
    assert_eq!(list(&t, false), shadow(&t));
    let mut walk = t.possible_opens.walk();
    let _ = walk.each_open(None, &mut |_| ControlFlow::Continue(()));
    assert!(
        walk.made() <= 26 && walk.work() <= 2_000,
        "{} {}",
        walk.made(),
        walk.work()
    );
    let mut entries = 0;
    t.possible_opens.absorbed().each_entry(&mut |_, _| {
        entries += 1;
        true
    });
    assert!(entries <= 26, "{entries}");
}

/// The alias rule (finding F1): an alias target is touched only through an entry that does not
/// hide the identifier.
#[test]
fn a_hidden_alias_is_not_followed() {
    for (hidden, followed) in [("x", false), ("y", true)] {
        let mut t = tracker(&World {
            tool_namespaces: &["T"],
            text_namespaces: &["W"],
            rewritten: &["W"],
            ..World::default()
        });
        t.elaborate(&open(&simple("W")));
        t.elaborate(&open(&format!(
            "(Lean.Parser.Command.openHiding T \"hiding\" [{hidden}])"
        )));
        t.decls
            .own
            .add_alias(Name::dotted("W.T.x"), Name::dotted("Tgt.z"));
        compare_touched(&mut t, "x", &mut Met::default(), "hidden alias");
        t.elaborate(&attribute("x"));
        let g = t.decls.generated.as_ref().expect("mode N");
        assert!(g.is_touched(&Name::dotted("W.T.x")));
        assert_eq!(g.is_touched(&Name::dotted("Tgt.z")), followed);
    }
}

/// The command that touched a name first gives the text, also when its pattern has no last
/// component and a later one has.
#[test]
fn the_first_command_gives_the_text() {
    let set = opened(3, false).possible_opens.absorbed().clone();
    let pattern = |id: &str| TouchedPattern {
        id: names(&[id])[0].clone(),
        privates: Vec::new(),
        set: set.clone(),
        targets: None,
    };
    let mut g = GeneratedDoubt::new(vec![true], Some(Default::default()));
    g.note_touched_pattern(pattern(""), "first");
    g.note_touched_pattern(pattern("N3"), "second");
    assert_eq!(g.touched_text(&Name::dotted("W.N1.N3")), Some("first"));
    assert_eq!(g.touched_text(&Name::dotted("W.N1.N3.N3")), Some("second"));
}

/// A pattern for an identifier with macro scopes, and one for `_root_` alone: the names it
/// stands for against its own enumeration.
#[test]
fn patterns_of_unusual_identifiers() {
    let mut set = AbsorbedSet::default();
    set.push_root(&Name::dotted("W"), 1, &[]);
    set.push_step(&Name::dotted("A"), 2, &[]);
    set.push_root(&names(&["_private.Main.0.W"])[0], 2, &names(&["x"]));
    set.push_step(&Name::dotted("B"), 3, &names(&["x"]));
    for id in names(&[
        "x",
        "x._@.Main._hyg.7",
        "_root_",
        "_root_.x",
        "A.x",
        "",
        "x.1",
    ]) {
        let pattern = TouchedPattern {
            id: id.clone(),
            privates: names(&["Main", "Text"]),
            set: set.clone(),
            targets: None,
        };
        let expected = pattern.names_up_to(usize::MAX).expect("no limit");
        assert!(expected.len() > 4, "{id}");
        let near: BTreeSet<Name> = expected
            .iter()
            .flat_map(|n| {
                near(n)
                    .into_iter()
                    .chain([n.clone(), n.erase_macro_scopes()])
            })
            .collect();
        for n in near {
            assert_eq!(pattern.holds(&n), expected.contains(&n), "{id}: {n}");
        }
        assert!(pattern.names_up_to(expected.len()).is_some());
        assert!(pattern.names_up_to(expected.len() - 1).is_none());
    }
}

/// The planted faults: with the patterns dropped the differential test is red; with the
/// absorbed entries kept one by one the outcomes are the same and the count of work is not.
#[cfg(feature = "instrument-faults")]
#[test]
fn the_planted_faults_are_seen() {
    let red = |fault: TrackerFault| {
        (1..=20).any(|seed| {
            std::panic::catch_unwind(|| {
                sequence(seed, &WORDS, &|t| t.with_fault(fault), &mut Met::default())
            })
            .is_err()
        })
    };
    assert!(!red(TrackerFault::None));
    assert!(red(TrackerFault::TouchedPatternsDropped));
    // The lemma of `cones` taken for a pair whose doubt can end.
    let below = |fault: TrackerFault| {
        let mut t = with_kinds(tracker(&World {
            tool_namespaces: &SPACES,
            text_constants: &["P"],
            ..World::default()
        }))
        .with_fault(fault);
        t.elaborate(&open(&simple("P.ext")));
        if let Some(g) = t.decls.generated.as_mut() {
            g.note_parentless(&name("_private.Main.0.P"), Default::default());
        }
        t.elaborate(&open(&simple("N1")));
        list(&t, false) == shadow(&t)
    };
    assert!(below(TrackerFault::None));
    assert!(!below(TrackerFault::EveryPairLasts));
    let mut t = opened(0, true).with_fault(TrackerFault::AbsorbedKeptOneByOne);
    t.elaborate(&open(&simple("N1 N2 N3 N4 N5 N6 N7")));
    assert_eq!(list(&t, false), shadow(&t));
    assert!(t.possible_opens_report().plain > 100);
}

/// The same over the rules below whose names everything is in doubt (step S4w), with every event
/// that can change an answer between two commands.
#[test]
fn every_reader_answers_as_the_list_did_below_doubtful_names() {
    cones(1..=200, 10);
}

/// The same over many more sequences.
#[test]
#[ignore = "long: 5,000 sequences"]
fn every_reader_answers_as_the_list_did_below_doubtful_names_long() {
    cones(201..=5_200, 200);
}

fn cones(seeds: std::ops::RangeInclusive<u64>, least: usize) {
    let mut met = Met::default();
    for seed in seeds {
        sequence(seed, &CONES, &with_kinds, &mut met);
    }
    println!("{met:?}");
    for n in [
        met.commands,
        met.entries,
        met.absorbed,
        met.plain,
        met.deferred,
        met.evaluated,
        met.dropped,
        met.patterns,
        met.alias_targets,
        met.parents,
        met.exports,
        met.private,
    ] {
        assert!(n >= least, "{met:?}");
    }
}

/// **The claims of `env::generated`, module `cones`**: below a name whose cone is lasting every
/// name is in doubt, as a namespace and as a constant, and stays so whatever the file does.
#[test]
fn a_lasting_cone_lasts() {
    let mut lasting = BTreeSet::new();
    let mut unsettled = BTreeSet::new();
    let mut until_number = BTreeSet::new();
    for seed in 1..=150u64 {
        let mut r = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        let mut t = with_kinds(tracker(&World {
            text_constants: CONES.text_constants,
            rewritten: CONES.rewritten[r.next(6)],
            ..World::default()
        }));
        let mut held: BTreeSet<Name> = BTreeSet::new();
        for _ in 0..8 {
            if r.next(2) == 0 {
                change_the_predicate(&mut t, &mut r);
            } else {
                t.elaborate(&def(r.pick(CONES.defs)));
            }
            let ids = CONES.ids.len();
            for (a, b) in (0..ids).flat_map(|a| (0..ids).map(move |b| (a, b))) {
                let s = name(CONES.ids[a]).append(&name(CONES.ids[b]));
                for s in [name(CONES.ids[a]), s] {
                    match t.decls.cone(&s) {
                        Cone::Lasting => {
                            held.insert(s);
                        }
                        Cone::Unsettled => {
                            unsettled.insert(s);
                        }
                        Cone::UntilNumber => {
                            // The claims for identifiers without a number.
                            for id in ["A", "low", "x.y"] {
                                let n = s.append(&name(id));
                                assert!(t.decls.namespace_in_doubt(&n), "seed {seed}: {n}");
                                assert!(t.decls.resolution_in_doubt(&n), "seed {seed}: {n}");
                                assert_ne!(t.decls.cone(&n), Cone::None, "seed {seed}: {n}");
                            }
                            until_number.insert(s);
                        }
                        Cone::None => {}
                    }
                }
            }
            for s in &held {
                assert_eq!(t.decls.cone(s), Cone::Lasting, "seed {seed}: {s}");
                for id in ["A", "low", "ext", "0.A", "x.y", "Zz"] {
                    let n = s.append(&name(id));
                    assert!(t.decls.namespace_in_doubt(&n), "seed {seed}: {n}");
                    assert!(t.decls.resolution_in_doubt(&n), "seed {seed}: {n}");
                    assert_eq!(t.decls.cone(&n), Cone::Lasting, "seed {seed}: {n}");
                }
            }
        }
        lasting.extend(held);
    }
    // Every rule was met.
    for n in [
        "T.low",
        "P.ext",
        "D.match_1",
        "_aux",
        "instQ",
        "Nq.go",
        "F.low",
        "match_2",
        "A._aux",
        "match_1",
        "unsafe_2",
        "match_1_2",
    ] {
        assert!(lasting.contains(&name(n)), "{n}");
    }
    assert!(unsettled.contains(&name("P.ext")));
    assert!(until_number.contains(&name("_private")));
}

/// `open _private` (a text can write it): one root and one step per identifier until one has a
/// number; then the entries are written out, counted, and described again afterwards.
#[test]
fn inside_a_private_prefix_until_a_number() {
    for (k, with_list) in [(4, true), (20, false)] {
        let mut t = tracker(&World {
            tool_namespaces: &SPACES,
            ..World::default()
        });
        if !with_list {
            t.shadow = None;
        }
        t.elaborate(&open(&simple("_private")));
        for n in &SPACES[..k] {
            t.elaborate(&open(&simple(n)));
        }
        let r = t.possible_opens_report();
        assert_eq!((r.plain, r.unsettled, r.largest_numbered), (0, 0, 0));
        assert_eq!((r.roots, r.steps), (1, k));
        if with_list {
            for n in ["0.N9", "N8", "N7 1.N6 N5"] {
                t.elaborate(&open(&simple(n)));
                assert_eq!(list(&t, false), shadow(&t), "after {n}");
                compare_members(&t, n);
            }
            assert!(t.possible_opens_report().largest_numbered >= 1 << k);
        }
    }
}

/// Below each kind of doubtful name one root and one step per identifier (step S4w; the ninth
/// run kept 2^k entries there): the outcome is the list's.
#[test]
fn below_a_doubtful_component_nothing_doubles() {
    let world = World {
        tool_namespaces: &SPACES,
        text_constants: &["T", "D"],
        ..World::default()
    };
    for first in [
        "T.low",
        "D.match_1",
        "instQ",
        "_aux",
        "Nq.go",
        "F.low",
        "A._aux.B",
    ] {
        for (k, with_list) in [(5, true), (20, false)] {
            let mut t = with_kinds(tracker(&world));
            if !with_list {
                t.shadow = None;
            }
            if let Some(g) = t.decls.generated.as_mut() {
                g.note_instance_generator(&Name::anonymous(), "an instance");
                g.note_variable_let_rec(&name("Nq.go"));
                g.note_touched(&name("F"), "an attribute");
            }
            t.elaborate(&open(&simple(first)));
            for n in &SPACES[..k] {
                t.elaborate(&open(&simple(n)));
            }
            let r = t.possible_opens_report();
            assert!(r.roots >= 1 && r.roots <= k + 1, "{first} {k}: {r:?}");
            assert_eq!((r.plain, r.steps, r.unsettled), (0, k, 0), "{first} {k}");
            if with_list {
                assert_eq!(shadow(&t).len(), 1 << k, "{first}");
                assert_eq!(list(&t, false), shadow(&t), "{first}");
            }
        }
    }
}

/// What still doubles (step S4w): a conditional member of an imported structure without
/// parents, whose doubt ends when the file notes a structure of the user name. The outcome is
/// the list's, and the entries are counted.
#[test]
fn an_unsettled_cone_still_doubles_and_is_counted() {
    {
        let (first, ends) = ("P.ext", true);
        let mut t = with_kinds(tracker(&World {
            tool_namespaces: &SPACES,
            text_constants: &["P"],
            ..World::default()
        }));
        t.elaborate(&open(&simple(first)));
        let mut unsettled = Vec::new();
        for n in &SPACES[..5] {
            t.elaborate(&open(&simple(n)));
            assert_eq!(list(&t, false), shadow(&t), "{first}");
            unsettled.push(t.possible_opens_report().unsettled);
        }
        assert_eq!(unsettled, [2, 4, 8, 16, 32], "{first}");
        assert_eq!(t.possible_opens_report().roots, 0, "{first}");
        // The event that ends the doubt.
        if let Some(g) = t.decls.generated.as_mut() {
            g.note_parentless(&name("_private.Main.0.P"), Default::default());
        }
        let below = name(first).append(&name("N9"));
        assert_eq!(t.decls.namespace_in_doubt(&below), !ends, "{first}");
        t.elaborate(&open(&simple("N9")));
        assert_eq!(list(&t, false), shadow(&t), "{first}: after the event");
    }
}

/// The three readers that cost as the list did, at a small size: the same outcome, and their
/// sizes are counted.
#[test]
fn the_readers_that_read_the_whole_list_are_counted() {
    let mut t = opened(5, true);
    let entries = shadow(&t).len();
    let export = command("export", "\"export\" N1 \"(\" [x] \")\"");
    let st = t.open_state();
    let expected = ListReference {
        t: &t,
        possible: shadow(&t),
    }
    .lean_export_aliases(&export, &st);
    assert_eq!(t.lean_export_aliases(&export, &st), expected);
    assert_eq!(t.possible_opens_report().largest_export, entries);
    let head = &names(&["q._@.Main._hyg.7"])[0];
    let curr = Name::anonymous();
    assert_eq!(t.other_parent_candidate(&curr, head, &curr), None);
    assert_eq!(t.possible_opens_report().largest_parent, entries);
    t.elaborate(&open("(Lean.Parser.Command.openOnly N1 \"(\" [z] \")\")"));
    assert_eq!(t.possible_opens_report().evaluations, 0);
    let expected = ListReference {
        t: &t,
        possible: shadow(&t),
    }
    .other_parent_candidate(&curr, &Name::dotted("z"), &curr);
    assert_eq!(
        t.other_parent_candidate(&curr, &Name::dotted("z"), &curr),
        expected
    );
    assert_eq!(list(&t, true), shadow(&t));
    let r = t.possible_opens_report();
    assert_eq!((r.evaluations, r.largest_deferred), (1, entries));
}

/// Every name a pattern writes out is one it holds, and near names are answered alike.
fn both_forms_agree(set: &AbsorbedSet, id: &str) {
    let pattern = TouchedPattern {
        id: names(&[id])[0].clone(),
        privates: names(&["Main"]),
        set: set.clone(),
        targets: None,
    };
    let expected = pattern.names_up_to(usize::MAX).expect("no limit");
    for n in expected
        .iter()
        .flat_map(|n| near(n).into_iter().chain([n.clone()]))
    {
        assert_eq!(pattern.holds(&n), expected.contains(&n), "{n}: {set:?}");
    }
}

/// A private entry that a STEP makes out of one that is not private (the anonymous name, or one
/// that ends inside the private prefix): its user name is touched too (finding A1 of the check
/// of the ninth run).
#[test]
fn a_private_entry_made_by_a_step() {
    for steps in [
        &["_private.Main.0.W"][..],
        &["A", "_private.Main.0.W", "B"],
        &["_private", "A", "Main.0.W", "B"],
        &["_private.Main", "0.W", "B"],
        &["_private.Main.0", "W"],
    ] {
        let mut set = AbsorbedSet::default();
        set.push_root(&Name::anonymous(), 1, &[]);
        for (i, s) in steps.iter().enumerate() {
            let id = s
                .split('.')
                .fold(Name::anonymous(), |n, c| match c.parse() {
                    Ok(i) => Name::mk_num(&n, i),
                    Err(_) => Name::mk_str(&n, c),
                });
            set.push_step(&id, 2 + i as u32, &[]);
        }
        both_forms_agree(&set, "x");
    }
}

/// The same through commands.
#[test]
fn a_private_entry_opened_after_the_anonymous_name() {
    for together in [false, true] {
        let mut t = tracker(&World {
            text_namespaces: &["", "_private.Main.0.W"],
            rewritten: &[""],
            ..World::default()
        });
        if together {
            t.elaborate(&open(&simple("_root_ _private.Main.0.W Nope")));
        } else {
            t.elaborate(&open(&simple("_root_ Nope")));
            t.elaborate(&open(&simple("_private.Main.0.W Nope")));
        }
        compare_touched(&mut t, "x", &mut Met::default(), "private after anonymous");
    }
}

/// One identifier makes several absorbed entries out of entries that are not: the written
/// pattern is the same in every run (finding A2: it followed the order of a hash map).
#[test]
fn a_written_pattern_is_the_same_in_every_run() {
    let once = || {
        let mut t = tracker(&World {
            text_namespaces: &["P", "Q", "R", "S"],
            rewritten: &["P.A", "Q.A", "R.A", "S.A"],
            ..World::default()
        });
        // `Nope` fails: the port keeps none, Lean may hold all.
        t.elaborate(&open(&simple("P Q R S Nope")));
        t.elaborate(&open(&simple("A")));
        t.elaborate(&attribute("x"));
        let g = t.decls.generated.as_ref().expect("mode N");
        serde_json::to_string(&g.touched_for_summary(0)).expect("JSON")
    };
    let all: BTreeSet<String> = (0..40).map(|_| once()).collect();
    assert_eq!(all.len(), 1, "{all:?}");
}

/// A file whose set has the root `W` and that has opened nothing else.
fn with_a_root() -> ContextTracker {
    let mut t = tracker(&World {
        tool_namespaces: &["A"],
        text_namespaces: &["W"],
        tool_constants: &["A.x"],
        rewritten: &["W"],
        ..World::default()
    });
    t.elaborate(&open(&simple("W Nope")));
    t
}

/// What the port itself opened of a deferred `open A (x)` is no entry after the section
/// (finding A3, the first form no test saw).
#[test]
fn a_deferred_open_the_port_has_itself() {
    let mut t = with_a_root();
    t.elaborate(&section());
    t.elaborate(&open("(Lean.Parser.Command.openOnly A \"(\" [x] \")\")"));
    assert!(
        t.open_decls()
            .iter()
            .any(|d| matches!(d, OpenDecl::Explicit { .. })),
        "the port opened it"
    );
    t.elaborate(&end(None));
    assert_eq!(t.possible_opens_report().deferred, 1);
    assert_eq!(list(&t, true), shadow(&t));
    compare_touched(&mut t, "x", &mut Met::default(), "after the section");
}

/// A deferred `open A (x)` answers for `x.y` too (finding A3, the second form).
#[test]
fn a_deferred_open_read_below_its_identifier() {
    let mut t = with_a_root();
    t.elaborate(&open("(Lean.Parser.Command.openOnly A \"(\" [x zz] \")\")"));
    assert_eq!(t.possible_opens_report().deferred, 1);
    compare_touched(&mut t, "x.y", &mut Met::default(), "below");
    t.elaborate(&attribute("x.y"));
    let g = t.decls.generated.as_ref().expect("mode N");
    assert!(g.is_touched(&Name::dotted("A.x.y")));
}

/// `open N (x)` where entries are kept one by one and nothing is absorbed (finding B1; since step
/// S4w the entries below `P.ext`, the unsettled pair): no product is made before a reader
/// resolves `x`; then it is counted.
#[test]
fn an_explicit_open_over_plain_entries_is_deferred() {
    let mut t = with_kinds(tracker(&World {
        tool_namespaces: &["N1", "N2", "N3", "N4", "N5"],
        text_constants: &["P"],
        ..World::default()
    }));
    t.elaborate(&open(&simple("P.ext")));
    for n in &SPACES[..5] {
        t.elaborate(&open(&simple(n)));
    }
    let entries = shadow(&t).len();
    t.elaborate(&open("(Lean.Parser.Command.openOnly N1 \"(\" [x y] \")\")"));
    let r = t.possible_opens_report();
    assert_eq!((r.roots, r.plain), (0, 32));
    assert_eq!((r.deferred, r.evaluations), (1, 0));
    compare_touched(&mut t, "x", &mut Met::default(), "over plain entries");
    assert_eq!(list(&t, true), shadow(&t));
    let r = t.possible_opens_report();
    assert_eq!((r.evaluations, r.largest_deferred), (1, entries));
}

/// A structure parent that every possible entry hides (finding B2): the outcome is the list's,
/// the walk goes over the whole list, and it is counted.
#[test]
fn a_parent_hidden_by_every_entry_is_counted() {
    let mut t = tracker(&World {
        tool_namespaces: &SPACES,
        text_namespaces: &["W"],
        rewritten: &["W"],
        ..World::default()
    });
    for n in ["W", "N1", "N2", "N3", "N4", "N5"] {
        t.elaborate(&open(&format!(
            "(Lean.Parser.Command.openHiding {n} \"hiding\" [Glob])"
        )));
    }
    let entries = shadow(&t).len();
    assert!(entries > 32, "{entries}");
    let (curr, head) = (Name::anonymous(), Name::dotted("Glob"));
    let expected = ListReference {
        t: &t,
        possible: shadow(&t),
    }
    .other_parent_candidate(&curr, &head, &head);
    assert_eq!(t.other_parent_candidate(&curr, &head, &head), expected);
    assert_eq!(expected, None);
    assert_eq!(t.possible_opens_report().largest_parent, entries);
}

/// A file whose open declarations inside a private prefix are absorbed (the anonymous name is
/// rewritten); `Nope` fails, so the port has none of them itself.
fn inside_the_private_prefix(spaces: &[&str]) -> ContextTracker {
    let mut t = tracker(&World {
        tool_namespaces: &SPACES,
        text_namespaces: &["", "_private.Main", "_private"],
        rewritten: &[""],
        ..World::default()
    });
    t.elaborate(&open(&simple("_root_ Nope")));
    for n in spaces {
        t.elaborate(&open(&simple(&format!("{n} Nope"))));
    }
    t
}

/// The TOUCHED identifier completes the private prefix an open declaration starts: the user
/// name is touched too (finding S1 of the final check of the ninth run), as the list touched it.
#[test]
fn fin_id_completes_the_private_prefix_commands() {
    for (space, id) in [
        ("_private.Main", "0.x"),
        ("_private", "Main.0.x"),
        ("", "_private.Main.0.x"),
    ] {
        let spaces: &[&str] = if space.is_empty() { &[] } else { &[space] };
        let mut t = inside_the_private_prefix(spaces);
        compare_touched(&mut t, id, &mut Met::default(), space);
        let stx = attribute(id);
        assert_eq!(stx.get_arg(4).get_arg(0).get_id(), &name(id));
        t.elaborate(&stx);
        let g = t.decls.generated.as_ref().expect("mode N");
        assert!(g.is_touched(&name("_private.Main.0.x")), "{space}: {id}");
        assert!(g.is_touched(&name("x")), "{space}: {id}");
        assert!(!g.is_touched(&name("y")), "{space}: {id}");
    }
}

/// The same where the entry hides the identifier (nothing is asked through it), where another
/// open declaration renames to it, and inside `open … in`.
#[test]
fn the_completed_private_prefix_in_every_form_of_open() {
    let touches_x = |t: &ContextTracker| {
        let g = t.decls.generated.as_ref().expect("mode N");
        g.is_touched(&name("x"))
    };
    for (hidden, touched) in [("0.x", false), ("x", true)] {
        let mut t = inside_the_private_prefix(&[]);
        t.elaborate(&open(&format!(
            "(Lean.Parser.Command.openHiding _private.Main \"hiding\" [{hidden}])"
        )));
        // The port opened that one itself; only the section's end leaves it to Lean.
        let mut s = inside_the_private_prefix(&[]);
        s.elaborate(&section());
        s.elaborate(&open(&simple("Nope")));
        s.elaborate(&open(&format!(
            "(Lean.Parser.Command.openHiding _private.Main \"hiding\" [{hidden}])"
        )));
        s.elaborate(&end(None));
        for t in [&mut t, &mut s] {
            compare_touched(t, "0.x", &mut Met::default(), hidden);
        }
        t.elaborate(&attribute("0.x"));
        assert_eq!(touches_x(&t), touched, "hiding {hidden}");
    }
    let mut t = inside_the_private_prefix(&["_private.Main"]);
    t.elaborate(&open(
        "(Lean.Parser.Command.openRenaming N1 \"renaming\" [(Lean.Parser.Command.openRenamingItem y \"→\" 0.x)])",
    ));
    compare_touched(&mut t, "0.x", &mut Met::default(), "renaming");
    t.elaborate(&attribute("0.x"));
    assert!(touches_x(&t));
    // `open _private.Main Nope in attribute [ext] 0.x`.
    let mut t = inside_the_private_prefix(&[]);
    let mut opened = t.clone();
    opened.elaborate(&section());
    opened.elaborate(&open(&simple("_private.Main Nope")));
    let expected: BTreeSet<Name> = ListReference {
        t: &opened,
        possible: shadow(&opened),
    }
    .touched(&names(&["0.x"]), &Name::anonymous())
    .into_iter()
    .collect();
    t.elaborate(&command(
        "in",
        &format!(
            "(Lean.Parser.Command.open \"open\" {}) \"in\" {}",
            simple("_private.Main Nope"),
            "(Lean.Parser.Command.attribute \"attribute\" \"[\" [(Lean.Parser.Term.attrInstance (Lean.Parser.Term.attrKind []) (Lean.Parser.Attr.simple ext []))] \"]\" [0.x])"
        ),
    ));
    let g = t.decls.generated.as_ref().expect("mode N");
    let (found, _) = g.touched_for_summary(usize::MAX);
    assert_eq!(found.into_iter().collect::<BTreeSet<Name>>(), expected);
    assert!(touches_x(&t));
}

/// An importer reads the user name from the summary whether the pattern is written out or as
/// itself: the tracker touches it by name (format 27; no text makes such an identifier, so the
/// summary is filled from the tracker, as `frontend::export` does).
#[test]
fn a_completed_private_name_reaches_the_importer() {
    use crate::env::generated::EXPANDED_TOUCHED_NAMES;
    use crate::frontend::summary::ModuleSummary;
    for (opens, patterns) in [(3, 0), (13, 1)] {
        let mut t = inside_the_private_prefix(&["_private.Main"]);
        t.shadow = None;
        for n in &SPACES[..opens] {
            t.elaborate(&open(&simple(n)));
        }
        t.elaborate(&attribute("0.x"));
        let g = t.decls.generated.as_ref().expect("mode N");
        let mut answers = Vec::new();
        for limit in [EXPANDED_TOUCHED_NAMES, usize::MAX, 0] {
            let mut s = ModuleSummary::new(Name::dotted("Touch"), false);
            let (by_name, by_pattern) = g.touched_for_summary(limit);
            if limit == EXPANDED_TOUCHED_NAMES {
                assert_eq!(by_pattern.len(), patterns, "{opens} opens");
            }
            s.touched = Some(by_name);
            s.touched_patterns = by_pattern;
            let json = s.to_json().expect("the summary is written");
            let s = ModuleSummary::from_json(&json).expect("the summary is read");
            let importer = GeneratedDoubt::new(vec![true], Some(Default::default()))
                .with_imported_touched(s.touched.map(|l| l.into_iter().collect()))
                .with_imported_touched_patterns(s.touched_patterns);
            let asked = [
                "x",
                "0.x",
                "_private.Main.0.x",
                "N1.N3.0.x",
                "N3.N1.0.x",
                "y",
            ];
            answers.push(asked.map(|n| importer.is_touched_by_import(&name(n))));
        }
        let expected = [true, true, true, true, false, false];
        assert_eq!(answers, vec![expected; 3], "{opens} opens");
    }
}

/// **A name inside a private prefix is absorbed with the anonymous name only.** Below a
/// rewritten `_private.Main` the identifier `0.W` gives a private name whose user name `W` lies
/// below nothing rewritten: the list did not hold it (the third place of the class of A1
/// and S1).
#[test]
fn a_rewritten_name_inside_the_private_prefix() {
    for (rewritten, id) in [("_private.Main", "0.W"), ("_private", "Main.0.W")] {
        let mut t = tracker(&World {
            text_namespaces: &[rewritten],
            rewritten: &[rewritten],
            ..World::default()
        });
        for n in [rewritten, "A", id, "B"] {
            t.elaborate(&open(&simple(&format!("{n} Nope"))));
            assert_eq!(list(&t, false), shadow(&t), "{rewritten}: after {n}");
            compare_members(&t, rewritten);
        }
        compare_touched(&mut t, "x", &mut Met::default(), rewritten);
        compare_touched(&mut t, id, &mut Met::default(), rewritten);
        // From the moment the anonymous name is rewritten all of it is absorbed.
        if let Some(g) = t.decls.generated.as_mut() {
            g.note_rewritten(&Name::anonymous(), "a macro");
        }
        for n in [id, "B"] {
            t.elaborate(&open(&simple(&format!("{n} Nope"))));
            assert_eq!(list(&t, false), shadow(&t), "{rewritten}: again {n}");
            compare_members(&t, rewritten);
        }
        compare_touched(&mut t, "x", &mut Met::default(), rewritten);
        assert_eq!(t.possible_opens_report().plain, 0);
    }
}

/// `open N (x)` while no simple entry exists is computed at once, and the size of what it went
/// over or made is counted (note N2 of the final check).
#[test]
fn an_explicit_open_computed_at_once_is_counted() {
    let mut t = tracker(&World {
        tool_namespaces: &["A"],
        tool_constants: &["A.x"],
        ..World::default()
    });
    assert_eq!(t.possible_opens_report().largest_explicit, 0);
    t.elaborate(&open("(Lean.Parser.Command.openOnly A \"(\" [x] \")\")"));
    let r = t.possible_opens_report();
    assert_eq!((r.deferred, r.evaluations), (0, 0));
    assert!(r.largest_explicit > 0, "{r:?}");
}

/// R1 (S4w part B): a first component of the shape of a root auxiliary puts the user name and
/// every name below it in doubt, with no `variable` command.
#[test]
fn a_root_auxiliary_is_in_doubt_without_a_variable_command() {
    let t = tracker(&World::default());
    // Below the root auxiliary no reserved shape (`eq_1`, `splitter`): another rule would answer.
    for n in ["match_1", "match_1.foo", "_private.M.0.match_1.foo"] {
        assert!(t.decls.resolution_in_doubt(&name(n)), "constant {n}");
        assert!(t.decls.namespace_in_doubt(&name(n)), "namespace {n}");
    }
    assert!(!t.decls.resolution_in_doubt(&name("N.match_1")));
    assert!(!t.decls.namespace_in_doubt(&name("N.match_1")));
}
