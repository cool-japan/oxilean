//! Tests of namespaces, sections and section variables in the final pipeline. The expected
//! signatures are what real Lean 4.37 prints for the same commands (`#check @…` after `end`,
//! run through the corpus's guarded runner on 2026-12-06):
//!
//! ```text
//! double : Nat → Nat                      -- def using `n`
//! double_eq : ∀ (n : Nat), double n = 2 * n   -- statement mentions `n` (the test proves
//!                                         -- `double n = double n`: the elaborator's unifier is
//!                                         -- syntactic, without delta, see the 1c list)
//! unused : Nat                            -- does not use `n`
//! shadow : ∀ (n : Nat), n = n             -- its own binder shadows the variable
//! @ident : {α : Type} → α → α             -- `x : α` brings `α`
//! @th : ∀ {α : Type} [Inhabited α] (x : α), x = x   -- the instance comes with `α`
//! Foo.bar : Nat, Foo.Baz.qux : Nat        -- nested namespaces; `bar` resolves inside `Foo`
//! ```

use super::scopes::{included_variables, mentions};
use super::*;
use oxilean_kernel::{BinderInfo, Expr, Name};
use oxilean_parse::{Decl, Parser};

fn elab(src: &str) -> FileElab {
    let (mut env, failures) = environment(EnvSetup::Prelude);
    assert!(failures.is_empty(), "{failures:?}");
    elaborate_source(src, &mut env, &FrontendOptions::default())
}

fn decl<'a>(file: &'a FileElab, name: &str) -> &'a DeclElab {
    file.decls
        .iter()
        .find(|d| d.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no command {name}: {:?}", names(file)))
}

fn names(file: &FileElab) -> Vec<(Option<String>, DeclStatus)> {
    file.decls
        .iter()
        .map(|d| (d.name.clone(), d.status))
        .collect()
}

fn binder_infos(ty: &Expr) -> Vec<BinderInfo> {
    let mut out = Vec::new();
    let mut cur = ty;
    while let Expr::Pi(bi, _, _, body) = cur {
        out.push(*bi);
        cur = body;
    }
    out
}

fn checked_type<'a>(file: &'a FileElab, name: &str) -> &'a Expr {
    let d = decl(file, name);
    assert_eq!(
        d.status,
        DeclStatus::Checked,
        "{name}: {:?}",
        file.diagnostics
    );
    d.ty.as_ref()
        .unwrap_or_else(|| panic!("{name} has no type"))
}

#[test]
fn section_variables_are_taken_where_lean_takes_them() {
    let src = "\
section Helpers
variable (n : Nat)

def double : Nat := Nat.add n n

theorem double_eq : Eq (double n) (double n) := rfl

def unused : Nat := Nat.zero

theorem shadow (n : Nat) : Eq n n := rfl

end Helpers
";
    let file = elab(src);
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    let d = BinderInfo::Default;
    assert_eq!(binder_infos(checked_type(&file, "double")), vec![d]);
    assert_eq!(binder_infos(checked_type(&file, "double_eq")), vec![d]);
    assert_eq!(binder_infos(checked_type(&file, "unused")), Vec::new());
    assert_eq!(binder_infos(checked_type(&file, "shadow")), vec![d]);
    // `variable` is a command of its own and declares nothing.
    let var = file
        .decls
        .iter()
        .find(|c| c.kind == CommandKind::Variable)
        .unwrap_or_else(|| panic!("no variable command: {:?}", names(&file)));
    assert_eq!(var.status, DeclStatus::NoDeclaration);
}

#[test]
fn section_variables_bring_the_variables_their_types_mention() {
    let src = "\
section
variable {α : Type} (x : α)
def ident : α := x
end
";
    let file = elab(src);
    assert_eq!(
        binder_infos(checked_type(&file, "ident")),
        vec![BinderInfo::Implicit, BinderInfo::Default]
    );
}

#[test]
fn a_variable_adds_nothing_to_the_environment() {
    let (mut env, _) = environment(EnvSetup::Prelude);
    let file = elaborate_source(
        "section\nvariable (n : Nat)\nend\nopen Nat\nopen Nat\n",
        &mut env,
        &FrontendOptions::default(),
    );
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    assert!(env.find(&Name::str("n")).is_none());
    assert!(env.find(&Name::str("open_axiom")).is_none());
}

#[test]
fn nested_namespaces_prefix_every_command() {
    let src = "\
namespace Foo
def bar : Nat := Nat.zero
namespace Baz
def qux : Nat := bar
end Baz
end Foo
";
    let file = elab(src);
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    for (name, kernel) in [("Foo.bar", "Foo.bar"), ("Foo.Baz.qux", "Foo.Baz.qux")] {
        let d = decl(&file, name);
        assert_eq!(d.status, DeclStatus::Checked);
        assert_eq!(d.kernel_name, Some(Name::str(kernel)));
    }
    // One command info per command, none for the blocks.
    assert_eq!(file.info_trees.len(), 2);
}

/// The planted fault of this module: the legacy pipelines elaborated only the first command of a
/// block, so an ill-typed second one was never looked at and the file passed.
#[test]
fn every_command_of_a_block_is_elaborated() {
    let src = "\
section S
def good : Nat := Nat.zero
def bad : Nat := Prop
end S
namespace N
theorem fine : True := trivial
theorem wrong : True := Nat.zero
end N
";
    let file = elab(src);
    assert_eq!(decl(&file, "good").status, DeclStatus::Checked);
    assert_ne!(decl(&file, "bad").status, DeclStatus::Checked);
    assert_eq!(decl(&file, "N.fine").status, DeclStatus::Checked);
    assert_ne!(decl(&file, "N.wrong").status, DeclStatus::Checked);
    // The diagnostics point into the commands that failed.
    let failing: Vec<&str> = file
        .diagnostics
        .iter()
        .map(|g| &src[g.bytes.start..g.bytes.end])
        .collect();
    assert_eq!(failing.len(), 2, "{failing:?}");
    assert!(
        failing
            .iter()
            .all(|t| !t.contains("good") && !t.contains("fine")),
        "{failing:?}"
    );
    // The legacy CLI pipeline still sees one command per block (its records stay comparable).
    let (mut env, _) = environment(EnvSetup::StdHelpers);
    let legacy = elaborate_source(src, &mut env, &FrontendOptions::legacy(LegacyPipeline::Cli));
    assert_eq!(legacy.decls.len(), 2);
}

fn parse(src: &str) -> Decl {
    match Parser::from_source(src).parse_decl() {
        Ok(d) => d.value,
        Err(e) => panic!("`{src}` must parse: {e}"),
    }
}

fn variables(src: &str) -> Vec<oxilean_parse::Binder> {
    match parse(src) {
        Decl::Variable { binders } => binders,
        other => panic!("not a variable command: {other:?}"),
    }
}

#[test]
fn instance_variables_come_with_their_dependencies() {
    let vars = variables("variable {α : Type} [Inhabited α] (x : α) (n : Nat)");
    let taken = |src: &str| -> Vec<String> {
        included_variables(&vars, &parse(src))
            .into_iter()
            .map(|b| b.name)
            .collect()
    };
    let th = taken("theorem th : Eq x x := rfl");
    assert_eq!(th.len(), 3, "{th:?}");
    assert_eq!(th[0], "α");
    assert_eq!(th[2], "x");
    assert_eq!(taken("theorem tn : Eq n n := rfl"), vec!["n".to_string()]);
    // A theorem's proof does not decide its variables.
    assert!(taken("theorem tp : True := (fun (y : Nat) => trivial) n").is_empty());
    // A definition's body does.
    assert_eq!(taken("def dn : Nat := n"), vec!["n".to_string()]);
}

#[test]
fn mentions_respects_shadowing() {
    let e = |src: &str| match Parser::from_source(src).parse_expr() {
        Ok(e) => e.value,
        Err(err) => panic!("{src}: {err}"),
    };
    assert!(mentions(&e("f n"), "n"));
    assert!(!mentions(&e("fun (n : Nat) => n"), "n"));
    assert!(mentions(&e("fun (m : n) => m"), "n"));
    assert!(!mentions(&e("let n := 1 in n"), "n"));
    assert!(mentions(&e("let m := n in m"), "n"));
}

/// `variable (p)` alone is accepted (Lean accepts it and reports the binder only at a use).
#[test]
fn an_untyped_variable_is_accepted_until_used() {
    let file = elab("variable (p)\ntheorem t : True := trivial\n");
    assert!(file.diagnostics.is_empty(), "{:?}", file.diagnostics);
    assert_eq!(decl(&file, "t").status, DeclStatus::Checked);
    let used = elab("variable (p)\ntheorem t2 : Eq p p := rfl\n");
    assert_ne!(decl(&used, "t2").status, DeclStatus::Checked);
}
