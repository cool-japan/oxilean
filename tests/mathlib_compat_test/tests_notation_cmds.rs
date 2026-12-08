//! Unit tests of the notation-command collector: the command finder
//! ([`super::notation_cmds`]), the scope replay ([`super::notation_scopes`]),
//! the import graph ([`super::notation_imports`]) and the query
//! ([`super::notation_env`]). Every scope rule tested here was checked with
//! Lean v4.37.0-rc1 on the same kind of snippet; none needs the corpus.

use std::path::PathBuf;

use super::extract::extract_decls;
use super::notation_cmds::{
    atoms, blank_source, file_commands, is_complete, line_states, parse_open, AttrKind,
    AttrKindSyntax, CmdKind, InPrefix, OpenDecl,
};
use super::notation_env::{parallel_map, CmdRef, NotationIndex};
use super::notation_imports::{parse_header, BitSet, Header, ImportFlags, ModuleGraph, SourceFile};
use super::notation_scopes::{
    analyze_file, find_notation_cmds, namespace_set, track_scopes, NamespaceSet, NoNamespaces,
    NotationCmd,
};

/// `(line, attr_kind, namespace, scope_ns)` of every notation command.
fn rows(src: &str) -> Vec<(usize, &'static str, String, String)> {
    find_notation_cmds(src)
        .into_iter()
        .map(|c| (c.line, c.attr_kind.name(), c.namespace, c.scope_ns))
        .collect()
}

/// The texts of the notation commands of `src` in effect at 1-based line
/// `line` of the same file, with namespaces known from the file itself.
fn own_in_effect(src: &str, line: usize) -> Vec<String> {
    let commands = file_commands(src);
    let declared = track_scopes(&commands, &NoNamespaces).declared;
    let oracle = namespace_set([&declared]);
    let scopes = track_scopes(&commands, &oracle);
    let scope = scopes.scope_at(line);
    scopes
        .own_in_effect(&scope)
        .into_iter()
        .map(|i| scopes.notations[i].text.clone())
        .collect()
}

/// 1-based line of the first line of `src` that contains `needle`.
fn line_of(src: &str, needle: &str) -> usize {
    src.lines()
        .position(|l| l.contains(needle))
        .map_or(0, |i| i + 1)
}

/// The atom of a test notation `notation "⟪X⟫" => …` is `⟪X⟫`; whether a
/// test notation is in effect at the line containing `probe`.
fn active_at(src: &str, probe: &str, atom: &str) -> bool {
    own_in_effect(src, line_of(src, probe))
        .iter()
        .any(|t| t.contains(&format!("\"{atom}\"")))
}

#[test]
fn blanks_comments_and_keeps_doc_comments() {
    let blanked = blank_source("a -- x\n/-- doc\n -/ b /- c /- d -/ e -/ f \"--s\"");
    assert_eq!(blanked.text.lines().count(), 3);
    assert!(blanked.text.contains("\"--s\""));
    assert!(!blanked.text.contains('x') && !blanked.text.contains('d'));
    assert_eq!(blanked.docs.len(), 1);
    assert_eq!(
        (blanked.docs[0].start_line, blanked.docs[0].end_line),
        (1, 2)
    );
    assert!(blanked.docs[0].text.starts_with("/-- doc"));
}

#[test]
fn line_states_skip_strings_and_char_literals() {
    let states = line_states("f (x\n\")\" '(' y)\nz \"a\nb\"\nw");
    let depths: Vec<usize> = states.iter().map(|s| s.depth).collect();
    assert_eq!(depths, [0, 1, 0, 0, 0]);
    assert!(states[3].in_string && !states[4].in_string);
}

#[test]
fn finds_every_notation_kind_with_its_line() {
    let src = "infix:50 \" ~' \" => f\ninfixl:65 \" +' \" => f\ninfixr:65 \" *' \" => f\n\
prefix:max \"√'\" => f\npostfix:max \"!'\" => f\nnotation \"⟪a⟫\" => 1\n\
notation3 \"⟪b⟫\" => 2\nbinder_predicate x \" >' \" y:term => `($x > $y)\n\
syntax \"foo\" : term\nmacro \"bar\" : term => `(1)\nelab \"baz\" : term => pure default\n\
declare_syntax_cat mycat\nmacro_rules | `(foo) => `(1)\nelab_rules : term | `(baz) => pure default\n";
    let kinds: Vec<(usize, CmdKind)> = find_notation_cmds(src)
        .iter()
        .map(|c| (c.line, c.kind))
        .collect();
    let expected: Vec<(usize, CmdKind)> = CmdKind::ALL
        .iter()
        .enumerate()
        .map(|(i, k)| (i + 1, *k))
        .collect();
    assert_eq!(kinds, expected);
    assert!(!CmdKind::MacroRules.adds_syntax() && CmdKind::Syntax.adds_syntax());
}

#[test]
fn head_keeps_doc_attributes_and_prefixes() {
    let src = "/-- The dual unit. -/\n@[inherit_doc]\nscoped[DualNumber] notation \"ε\" => eps\n\
open Foo in\nset_option pp.all true in\n@[simp, inherit_doc Bar]\nlocal infixl:65 \" ⊕' \" => g\n";
    let cmds = find_notation_cmds(src);
    assert_eq!(cmds.len(), 2);
    let a = &cmds[0];
    assert_eq!((a.line, a.start_line), (3, 2));
    assert_eq!(a.attr_kind, AttrKind::Scoped);
    assert_eq!(a.scope_ns, "DualNumber");
    assert_eq!(a.attributes, ["inherit_doc"]);
    assert!(a.doc.as_ref().is_some_and(|d| d.text.contains("dual unit")));
    assert_eq!(a.text, "notation \"ε\" => eps");
    assert_eq!(a.prefix_text, "@[inherit_doc] scoped[DualNumber]");
    let b = &cmds[1];
    assert_eq!((b.line, b.start_line), (7, 4));
    assert_eq!(
        b.in_prefixes,
        [
            InPrefix::Open(OpenDecl::Simple(vec!["Foo".into()])),
            InPrefix::SetOption("pp.all true".into())
        ]
    );
    assert_eq!(b.attributes, ["simp, inherit_doc Bar"]);
    assert_eq!(b.attr_kind, AttrKind::Local);
    assert!(b.modifiers.is_empty());
    assert_eq!(b.text, "infixl:65 \" ⊕' \" => g");
    assert!(b.doc.is_none());
}

#[test]
fn scoped_ns_on_its_own_line_and_with_a_space() {
    // Mathlib/ModelTheory/Semantics.lean writes `scoped[FirstOrder]` on a line
    // of its own; Mathlib/NumberTheory/Padics/Measure/Basic.lean writes
    // `scoped [NS]`.
    let src = "namespace A\n@[inherit_doc]\nscoped[FirstOrder]\n  notation:25 A \" ≅[\" L \"] \" B:50 => E L A B\n\
scoped [Padic] notation \"ℤ_[\" p \"]\" => PadicInt p\nend A\n";
    assert_eq!(
        rows(src),
        [
            (4, "scoped", "A".to_string(), "FirstOrder".to_string()),
            (5, "scoped", "A".to_string(), "Padic".to_string())
        ]
    );
    let cmds = find_notation_cmds(src);
    assert_eq!(cmds[0].start_line, 2);
    assert_eq!(cmds[1].text, "notation \"ℤ_[\" p \"]\" => PadicInt p");
}

#[test]
fn quotations_and_indented_lines_are_not_commands() {
    // `namespace $typeName` inside a `(…)` quotation (Mathlib/Data/UInt.lean)
    // and `syntax …` inside one (Mathlib/Util/Notation3.lean) are not
    // commands of the file.
    let src = "run_cmd\n  for t in ts do\n  elabCommand (← `(\n    namespace $t\n    syntax \"x\" : term\n    end $t))\n\
namespace B\ninfixl:65 \" +' \" => f\nend B\n";
    assert_eq!(rows(src), [(8, "global", "B".to_string(), String::new())]);
}

#[test]
fn incomplete_header_takes_the_next_lines() {
    let src = "notation:max\n\"⟪\" x \"⟫\" => f x\ntheorem t : True := trivial\n";
    let cmds = find_notation_cmds(src);
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].text, "notation:max \"⟪\" x \"⟫\" => f x");
    assert_eq!(cmds[0].end_line, 2);
    assert!(is_complete(CmdKind::Syntax, "\"foo\" : term"));
    assert!(!is_complete(CmdKind::Syntax, "\"foo\""));
    assert!(is_complete(CmdKind::DeclareSyntaxCat, "cat"));
    assert!(!is_complete(CmdKind::Notation, ":50 a \" + \" b =>"));
}

#[test]
fn commands_continue_over_indented_and_bracketed_lines() {
    let src = "notation3 \"∑' \" (...) \", \"\n    r:67:(scoped f => tsum f) => r\nmacro \"m\" : term =>\n  `(\nfoo)\ndef x := 1\n";
    let cmds = find_notation_cmds(src);
    assert_eq!(cmds.len(), 2);
    assert_eq!(cmds[0].end_line, 2);
    assert_eq!(cmds[1].text, "macro \"m\" : term => `( foo)");
}

#[test]
fn reads_open_declarations() {
    assert_eq!(
        parse_open(" A B.C"),
        OpenDecl::Simple(vec!["A".into(), "B.C".into()])
    );
    assert_eq!(
        parse_open(" scoped A B"),
        OpenDecl::Scoped(vec!["A".into(), "B".into()])
    );
    assert_eq!(
        parse_open(" A (x y)"),
        OpenDecl::Only("A".into(), vec!["x".into(), "y".into()])
    );
    assert_eq!(
        parse_open(" A hiding x y"),
        OpenDecl::Hiding("A".into(), vec!["x".into(), "y".into()])
    );
    assert_eq!(
        parse_open(" A renaming x → y, z → w"),
        OpenDecl::Renaming("A".into())
    );
    assert_eq!(
        OpenDecl::Hiding("A".into(), vec!["x".into()]).namespaces(),
        ["A"]
    );
}

/// The snippet of the Lean run `t1.lean`: scoped notations of `A` and `A.B`.
const T1: &str = "namespace A.B\nscoped notation \"⟪AB⟫\" => (2 : Nat)\nend A.B\n\
namespace A\nscoped notation \"⟪A⟫\" => (1 : Nat)\nend A\n";

#[test]
fn namespace_with_two_components_activates_both() {
    let src = format!("{T1}namespace A.B\ndef p1 := 1\nend B\ndef p2 := 1\nend A\ndef p3 := 1\n");
    assert!(active_at(&src, "def p1", "⟪A⟫") && active_at(&src, "def p1", "⟪AB⟫"));
    assert!(active_at(&src, "def p2", "⟪A⟫") && !active_at(&src, "def p2", "⟪AB⟫"));
    assert!(!active_at(&src, "def p3", "⟪A⟫"));
    let scopes = analyze_file(&src, &NoNamespaces);
    let state = scopes.scope_at(line_of(&src, "def p1")).state;
    assert_eq!(state.namespace, "A.B");
    assert_eq!(state.headers, ["A", "B"]);
}

#[test]
fn open_forms_activate_as_in_lean() {
    let probe = |open: &str| {
        let src = format!("{T1}section\n{open}\ndef p := 1\nend\ndef q := 1\n");
        (
            active_at(&src, "def p", "⟪A⟫"),
            active_at(&src, "def q", "⟪A⟫"),
        )
    };
    assert_eq!(probe("open A"), (true, false));
    assert_eq!(probe("open scoped A"), (true, false));
    assert_eq!(probe("open A hiding x"), (true, false));
    assert_eq!(probe("open A (x)"), (false, false));
    assert_eq!(probe("open A renaming x → y"), (false, false));
}

#[test]
fn open_in_lasts_for_one_command_and_hiding_in_does_not_activate() {
    let src = format!(
        "{T1}open A in def p1 := 1\nopen scoped A in\ndef p2 := 1\nopen A hiding a in def p3 := 1\ndef p4 := 1\n"
    );
    assert!(active_at(&src, "def p1", "⟪A⟫"));
    assert!(active_at(&src, "def p2", "⟪A⟫"));
    assert!(!active_at(&src, "def p3", "⟪A⟫"));
    assert!(!active_at(&src, "def p4", "⟪A⟫"));
}

#[test]
fn local_under_an_in_prefix_lands_in_the_enclosing_scope() {
    let src = format!(
        "{T1}section\nopen A in local notation \"⟪L⟫\" => 5\ndef p1 := 1\n\
set_option pp.all true in local notation \"⟪M⟫\" => 6\ndef p2 := 1\nend\ndef p3 := 1\n"
    );
    assert!(active_at(&src, "def p1", "⟪L⟫"));
    assert!(active_at(&src, "def p2", "⟪M⟫"));
    assert!(!active_at(&src, "def p3", "⟪L⟫") && !active_at(&src, "def p3", "⟪M⟫"));
}

#[test]
fn prefixed_section_keeps_its_prefix_and_leaks_locals() {
    // The Lean runs `t5.lean` and `t6.lean`: `variable … in section`
    // (Mathlib/Data/TypeVec.lean); an `open` in it stops the leak.
    let src = format!(
        "{T1}namespace T\nvariable {{n : Nat}} in\nsection\nlocal notation \"⟪L⟫\" => 1\ndef p1 := 1\nend\ndef p2 := 1\nend T\n\
open A in\nsection\ndef p3 := 1\nend\ndef p4 := 1\n\
variable {{n : Nat}} in\nsection\nopen A\nlocal notation \"⟪M⟫\" => 1\ndef p5 := 1\nend\ndef p6 := 1\n"
    );
    assert!(active_at(&src, "def p1", "⟪L⟫") && active_at(&src, "def p2", "⟪L⟫"));
    let scopes = analyze_file(&src, &NoNamespaces);
    assert_eq!(
        scopes.scope_at(line_of(&src, "def p2")).state.namespace,
        "T"
    );
    assert_eq!(scopes.unmatched_ends, 0);
    assert!(active_at(&src, "def p3", "⟪A⟫") && !active_at(&src, "def p4", "⟪A⟫"));
    assert!(active_at(&src, "def p5", "⟪M⟫") && !active_at(&src, "def p6", "⟪M⟫"));
}

#[test]
fn indented_commands_of_dependencies_are_found() {
    // `Cli/Cli/Basic.lean` indents the commands inside a section.
    let src = "namespace Cli
section Macro
  open Lean
  syntax lit := str <|> ident
  namespace Inner
  end Inner
end Macro
structure S where
  prefix := 1
  notation : Nat
  end (lineAfter := true)
end Cli
noncomputable section
deriving instance Repr for Nat
end
";
    assert_eq!(rows(src), [(4, "global", "Cli".to_string(), String::new())]);
    assert_eq!(analyze_file(src, &NoNamespaces).unmatched_ends, 0);
}

#[test]
fn local_ends_with_its_scope_in_every_section_form() {
    let src = "module\nnamespace A.B\nlocal notation \"⟪L1⟫\" => 1\ndef p1 := 1\nend B\ndef p2 := 1\nend A\n\
@[expose] public section\nlocal notation \"⟪L2⟫\" => 2\nend\ndef p3 := 1\n\
noncomputable section X.Y\nlocal notation \"⟪L3⟫\" => 3\nend Y\ndef p4 := 1\nend X\n\
public meta section\nlocal notation \"⟪L4⟫\" => 4\ndef p5 := 1\nend\ndef p6 := 1\n\
section\nlocal notation \"⟪L5⟫\" => 5\nmutual\ndef f := 1\ndef g := 1\nend\ndef p7 := 1\nend\ndef p8 := 1\n\
local notation \"⟪L6⟫\" => 6\ndef p9 := 1\n";
    assert!(active_at(src, "def p1", "⟪L1⟫") && !active_at(src, "def p2", "⟪L1⟫"));
    assert!(!active_at(src, "def p3", "⟪L2⟫"));
    assert!(!active_at(src, "def p4", "⟪L3⟫"));
    assert!(active_at(src, "def p5", "⟪L4⟫") && !active_at(src, "def p6", "⟪L4⟫"));
    assert!(active_at(src, "def p7", "⟪L5⟫") && !active_at(src, "def p8", "⟪L5⟫"));
    assert!(active_at(src, "def p9", "⟪L6⟫"));
    let scopes = analyze_file(src, &NoNamespaces);
    assert_eq!(scopes.unmatched_ends, 0);
}

#[test]
fn scoped_is_visible_inside_its_namespace_and_where_it_is_opened() {
    let src = "namespace Foo\nscoped notation \"⟪F⟫\" => 6\ndef p1 := 1\nend Foo\ndef p2 := 1\n\
open Foo\ndef p3 := 1\nscoped[Bar] notation \"⟪B⟫\" => 7\ndef p4 := 1\nopen Bar\ndef p5 := 1\n";
    assert!(active_at(src, "def p1", "⟪F⟫") && !active_at(src, "def p2", "⟪F⟫"));
    assert!(active_at(src, "def p3", "⟪F⟫"));
    assert!(!active_at(src, "def p4", "⟪B⟫") && active_at(src, "def p5", "⟪B⟫"));
}

#[test]
fn open_resolves_relative_to_the_current_namespace() {
    // The Lean run `t2.lean`: `C` and `B.C` both exist.
    let base = "namespace C\nscoped notation \"⟪C⟫\" => 3\nend C\nnamespace B.C\nscoped notation \"⟪BC⟫\" => 4\nend B.C\n";
    let inside = format!("{base}namespace B\nopen C\ndef p := 1\nend B\n");
    assert!(active_at(&inside, "def p", "⟪BC⟫") && !active_at(&inside, "def p", "⟪C⟫"));
    let root = format!("{base}open C\ndef p := 1\n");
    assert!(active_at(&root, "def p", "⟪C⟫") && !active_at(&root, "def p", "⟪BC⟫"));
    let two = format!("{base}open B\nopen C\ndef p := 1\n");
    assert!(active_at(&two, "def p", "⟪C⟫") && active_at(&two, "def p", "⟪BC⟫"));
    let one = format!("{base}open B C\ndef p := 1\n");
    assert!(active_at(&one, "def p", "⟪C⟫") && active_at(&one, "def p", "⟪BC⟫"));
    let commands = file_commands(&inside);
    let oracle = namespace_set([&track_scopes(&commands, &NoNamespaces).declared]);
    let stats = track_scopes(&commands, &oracle).resolution;
    assert_eq!(
        (stats.names, stats.differs, stats.all_prefixes_differs),
        (1, 1, 1)
    );
}

#[test]
fn unknown_namespaces_are_taken_as_written() {
    let src = "namespace X\nopen Y\nend X\n";
    let scopes = analyze_file(src, &NoNamespaces);
    assert!(scopes.scope_at(3).state.is_active("Y"));
    assert_eq!(scopes.resolution.unresolved, 1);
    assert!(scopes.opens.contains("Y"));
    let mut set = NamespaceSet::default();
    set.insert_with_prefixes("A.B.C");
    assert_eq!(set.len(), 3);
    assert!(!set.is_empty());
}

#[test]
fn root_namespace_component_is_literal() {
    let src = "namespace Complex\nnamespace _root_.ComplexOrder\nnotation \"⟪x⟫\" => 1\nend _root_.ComplexOrder\nend Complex\n";
    assert_eq!(rows(src)[0].2, "Complex._root_.ComplexOrder");
    assert_eq!(analyze_file(src, &NoNamespaces).unmatched_ends, 0);
}

#[test]
fn name_poly_vars_generates_local_notations() {
    let src = "section\nname_poly_vars X, Y over R\ndef p := 1\nend\ndef q := 1\n";
    let cmds = find_notation_cmds(src);
    assert_eq!(cmds.len(), 2);
    assert_eq!(cmds[0].attr_kind, AttrKind::Local);
    assert_eq!(cmds[0].generated_by, Some("name_poly_vars"));
    assert_eq!(
        cmds[1].text,
        "notation3 \"Y\" => MvPolynomial.X (R := R) (σ := Fin 2) (1 : Fin 2)"
    );
    assert!(active_at(src, "def p", "Y") && !active_at(src, "def q", "Y"));
}

#[test]
fn reads_atoms() {
    assert_eq!(
        atoms(
            CmdKind::Notation,
            "notation:50 a \" ≤[\" b \"] \" c => f \"x\""
        ),
        ["≤[", "]"]
    );
    assert_eq!(
        atoms(CmdKind::Syntax, "syntax \"foo\" (\" bar\")? : term"),
        ["foo", "bar"]
    );
}

#[test]
fn extracted_declarations_carry_their_start_line() {
    let src = "import A\n\n/-- doc -/\n@[simp]\ntheorem a : True := trivial\nopen Foo in\nlemma b : True := trivial\ndef c := 1\n";
    let lines: Vec<usize> = extract_decls(src).iter().map(|d| d.line).collect();
    assert_eq!(lines, [4, 6, 8]);
    // The query finds the command of a declaration from that line.
    let scopes = analyze_file(src, &NoNamespaces);
    let scope = scopes.scope_at(6);
    assert_eq!(scope.extra, ["Foo".to_string()]);
}

#[test]
fn reads_headers() {
    let header = parse_header("module -- c\n/- x -/\nprelude\npublic import A.B\nmeta import C\npublic meta import D\nimport all E\n\nimport F\ndef x := 1\nimport G\n");
    assert!(header.is_module && header.prelude);
    assert!(header.imports[1].flags.meta && !header.imports[0].flags.meta);
    let got: Vec<(&str, ImportFlags)> = header
        .imports
        .iter()
        .map(|i| (i.module.as_str(), i.flags))
        .collect();
    let f = |public, meta, all| ImportFlags { public, meta, all };
    assert_eq!(
        got,
        [
            ("A.B", f(true, false, false)),
            ("C", f(false, true, false)),
            ("D", f(true, true, false)),
            ("E", f(false, false, true)),
            ("F", f(false, false, false)),
        ]
    );
    assert_eq!(
        parse_header("/-! doc import X -/\nimport Y\n")
            .imports
            .len(),
        1
    );
}

/// A source file named after its module, for graphs built from snippets.
fn source(module: &str) -> SourceFile {
    let rel = format!("{}.lean", module.replace('.', "/"));
    SourceFile {
        key: rel.clone(),
        path: PathBuf::from(rel),
        module: module.to_string(),
    }
}

/// The files of the Lean run on module files (`imp/P/*.lean`).
fn module_tree() -> (Vec<SourceFile>, Vec<String>) {
    let texts = [
        ("P.A", "module\npublic section\nnotation \"⟪A⟫\" => 1\nnamespace NS\nscoped notation \"⟪S⟫\" => 2\nend NS\nend\nlocal notation \"⟪LA⟫\" => 3\n"),
        ("P.B", "module\nimport P.A\ndef b := 1\n"),
        ("P.C", "module\npublic import P.A\n"),
        ("P.D", "module\npublic import P.B\ndef d := 1\n"),
        ("P.E", "module\nimport P.C\ndef e1 := 1\nopen NS\ndef e2 := 1\n"),
        ("P.F", "module\nimport all P.B\ndef f := 1\n"),
        ("P.G", "import P.B\ndef g := 1\n"),
        ("P.H", "module\nmeta import P.C\nimport Mathlib.Missing\ndef h := 1\n"),
    ];
    let files = texts.iter().map(|(m, _)| source(m)).collect();
    let texts = texts.iter().map(|(_, t)| t.to_string()).collect();
    (files, texts)
}

#[test]
fn module_imports_are_transitive_only_through_public_imports() {
    let (files, texts) = module_tree();
    let headers: Vec<Header> = texts.iter().map(|t| parse_header(t)).collect();
    let graph = ModuleGraph::build(files, headers);
    let id = |m: &str| {
        graph
            .index_of(&format!("{}.lean", m.replace('.', "/")))
            .unwrap_or(usize::MAX)
    };
    let a = id("P.A");
    assert!(graph.sees(id("P.B"), a));
    assert!(!graph.sees(id("P.D"), a));
    assert!(graph.sees(id("P.E"), a));
    assert!(graph.sees(id("P.F"), a));
    assert!(graph.sees(id("P.G"), a));
    assert!(graph.sees(id("P.H"), a));
    assert!(graph.transitive(id("P.D")).is_some_and(|t| t.contains(a)));
    assert_eq!(graph.external[id("P.H")], ["Mathlib.Missing"]);
    for (i, edges) in graph.edges.iter().enumerate() {
        for &(j, _) in edges {
            assert!(graph.topo_pos[j] < graph.topo_pos[i]);
        }
    }
    assert_eq!((graph.cycle_edges, graph.duplicate_modules), (0, 0));
}

#[test]
fn query_combines_imports_scopes_and_the_file() {
    let (files, texts) = module_tree();
    let index = NotationIndex::from_texts(files, &texts);
    let texts_at = |key: &str, line: usize| -> Vec<String> {
        let Some(file) = index.file_index(key) else {
            return vec![format!("no file {key}")];
        };
        let env = index.file_env(file);
        let effect = env.at_line(line);
        assert_eq!(effect.len(), effect.ordered(&index).len());
        assert_eq!(effect.is_empty(), effect.ordered(&index).is_empty());
        assert!(std::ptr::eq(env.index(), &index));
        assert!(env.scope_at(line).is_some());
        effect
            .ordered(&index)
            .into_iter()
            .filter_map(|r: CmdRef| index.cmd(r))
            .map(|c: &NotationCmd| c.text.clone())
            .collect()
    };
    assert_eq!(texts_at("P/B.lean", 3), ["notation \"⟪A⟫\" => 1"]);
    assert!(texts_at("P/D.lean", 3).is_empty());
    assert_eq!(texts_at("P/E.lean", 3), ["notation \"⟪A⟫\" => 1"]);
    assert_eq!(
        texts_at("P/E.lean", 5),
        ["notation \"⟪A⟫\" => 1", "notation \"⟪S⟫\" => 2"]
    );
    // The local notation of P/A.lean is never exported.
    assert!(texts_at("P/G.lean", 2).iter().all(|t| !t.contains("LA")));
}

#[test]
fn bit_sets_and_parallel_map() {
    let mut set = BitSet::new(130);
    set.insert(3);
    set.insert(129);
    let mut other = BitSet::new(130);
    other.insert(64);
    set.union_with(&other);
    assert_eq!(set.iter().collect::<Vec<_>>(), [3, 64, 129]);
    assert_eq!(set.count(), 3);
    assert!(set.contains(64) && !set.contains(65));
    assert_eq!(parallel_map(&[1, 2, 3], |x| x * 2), [2, 4, 6]);
}

#[test]
fn heads_of_other_commands() {
    let commands = file_commands("@[simp] private theorem t : True := trivial\nscoped[NS] attribute [instance] foo\n#check 1\n");
    let keywords: Vec<&str> = commands
        .commands
        .iter()
        .map(|c| c.head.keyword.as_str())
        .collect();
    assert_eq!(keywords, ["theorem", "attribute", "#check"]);
    assert_eq!(commands.commands[0].head.modifiers, ["private"]);
    assert_eq!(
        commands.commands[1].head.attr_kind,
        AttrKindSyntax::ScopedIn("NS".into())
    );
    assert_eq!(commands.command_at(1), Some(1));
    assert_eq!(commands.lines, 4);
}
