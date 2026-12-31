//! The check that a declared operation is the kernel's own function.
//!
//! The declarations an operation rests on are copied into an environment of
//! their own, in which the kernel computes no operation on literals; there the
//! proofs of `laws.txt` are checked by the kernel's ordinary check. What comes
//! out is a theorem of the FILE's theory, `∀ x y, op x y = f x y`, with `f` the
//! function the kernel computes: no reading of the declaration, no sample of
//! values and no table of known forms takes part in it.

use super::laws::{own_name, Item, Laws};
use super::{shapes, Declarations, LiteralFacts, LiteralOp, Strings};
use crate::declaration::{
    AxiomVal, ConstantInfo, ConstantVal, DefinitionSafety, DefinitionVal, TheoremVal,
};
use crate::expr_util::{find_dependency, get_app_fn_args};
use crate::reduce::ReducibilityHint;
use crate::{BinderInfo, Environment, Expr, Level, Name, Node, TypeChecker};
use std::collections::HashSet;
use std::sync::OnceLock;

/// The budget of one judgement, in the units of [`crate::fuel`]: a hundred
/// times what the dearest operation of Lean 4 takes (`Nat.xor`, 178,000). A
/// judgement that needs more ends with "not recognised".
pub(super) const BUDGET: u64 = 20_000_000;

/// How many constants an operation may rest on. The operations of Lean 4
/// rest on fewer than 200, proofs not counted.
const MAX_CONSTANTS: usize = 4096;

/// Why a proof does not stand: the item of the text and the error.
#[derive(Debug)]
pub(super) struct Unproved {
    pub(super) step: String,
    pub(super) cause: String,
}

impl Unproved {
    /// What a user is told. The text's own steps are named, their errors are
    /// not: those are about the proof and say little about the declaration.
    fn reason(self) -> String {
        if self.step == DECLARATION {
            return self.cause;
        }
        format!(
            "it is not shown to be the function the kernel computes (at `{}`)",
            self.step
        )
    }
}

/// The step before the text: collecting what an operation rests on.
const DECLARATION: &str = "its declaration";

/// Prove that the declaration under the name of `op` in `from` is the
/// kernel's function: `∀ x y, op x y = f x y`. `types` are the facts of the
/// environment without its operations.
///
/// The check has a budget of its own, and what the caller has armed or spent
/// of its own is as it was afterwards ([`crate::fuel::aside`]).
pub(super) fn agrees(
    op: LiteralOp,
    from: &dyn Declarations,
    types: LiteralFacts,
) -> Result<(), String> {
    prove(op, from, types).map_err(|unproved| unproved.reason())
}

/// [`agrees`], with the error of the step that fails.
pub(super) fn prove(
    op: LiteralOp,
    from: &dyn Declarations,
    types: LiteralFacts,
) -> Result<(), Unproved> {
    static LAWS: OnceLock<Result<Laws, String>> = OnceLock::new();
    let at = |step: &str| {
        let step = step.to_string();
        move |cause: String| Unproved { step, cause }
    };
    let laws = LAWS
        .get_or_init(Laws::read)
        .as_ref()
        .map_err(|e| at("the text")(e.clone()))?;
    crate::fuel::aside(BUDGET, || {
        let name = op.name();
        let constants = foundations(from, vec![name.clone()]).map_err(at(DECLARATION))?;
        Bench::new(laws, constants, types).agree(op, &name)
    })
}

/// Ask the kernel whether what a string literal is written out to has the
/// type `String`: the empty string, and any string with a character before it.
pub(super) fn strings_have_their_type(
    strings: &Strings,
    from: &dyn Declarations,
) -> Result<(), String> {
    let nat = Name::str("Nat");
    let statements = strings
        .constants()
        .into_iter()
        .chain([&nat])
        .filter_map(|name| from.constant(name))
        .map(|ci| as_statement(&ci))
        .collect();
    let constant = |name: &Name| Expr::Const(name.clone(), Vec::new());
    let under = |make: fn(BinderInfo, Name, Node, Node) -> Expr, ty: Expr, body: Expr| {
        make(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(ty),
            Node::new(body),
        )
    };
    let string = constant(&strings.ty);
    let longer = strings.string_of(strings.char_and(Expr::BVar(1), Expr::BVar(0)));
    crate::fuel::aside(BUDGET, || {
        let mut env = Environment::foundation(statements, LiteralFacts::default());
        for (leaf, ty, value) in [
            (
                "empty",
                string.clone(),
                strings.string_of(strings.no_chars()),
            ),
            (
                "longer",
                under(
                    Expr::Pi,
                    constant(&nat),
                    under(Expr::Pi, strings.chars(), string),
                ),
                under(
                    Expr::Lam,
                    constant(&nat),
                    under(Expr::Lam, strings.chars(), longer),
                ),
            ),
        ] {
            check(&mut env, definition(own_name(leaf), ty, value, 0))
                .map_err(|_| "what a string stands for has not the type `String`".to_string())?;
        }
        Ok(())
    })
}

/// Prove that a string literal is the same whether it is written out with
/// `strings.make` or with `other`: `∀ (l : List Char) (P : String → Prop),
/// P (other l) → P (make l)`, by unfolding the two.
pub(super) fn same_strings(
    strings: &Strings,
    other: &Name,
    from: &dyn Declarations,
    types: LiteralFacts,
) -> Result<(), String> {
    let under = |make: fn(BinderInfo, Name, Node, Node) -> Expr, ty: &Expr, body: Expr| {
        make(
            BinderInfo::Default,
            Name::str("a"),
            Node::new(ty.clone()),
            Node::new(body),
        )
    };
    let string = Expr::Const(strings.ty.clone(), Vec::new());
    let predicate = under(Expr::Pi, &string, Expr::Sort(Level::zero()));
    // `P (f l)`, `P` and `l` the variables of these numbers.
    let holds = |p: u32, f: &Name, l: u32| {
        let made = Expr::App(
            Node::new(Expr::Const(f.clone(), Vec::new())),
            Node::new(Expr::BVar(l)),
        );
        Expr::App(Node::new(Expr::BVar(p)), Node::new(made))
    };
    let by_other = holds(0, other, 1);
    let over = |make: fn(BinderInfo, Name, Node, Node) -> Expr, body: Expr| {
        let body = under(make, &predicate, under(make, &by_other, body));
        under(make, &strings.chars(), body)
    };
    let statement = over(Expr::Pi, holds(1, &strings.make, 2));
    let proof = over(Expr::Lam, Expr::BVar(0));
    crate::fuel::aside(BUDGET, || {
        let roots = vec![strings.make.clone(), other.clone()];
        let mut env = Environment::foundation(foundations(from, roots)?, types);
        check(
            &mut env,
            theorem(own_name("same strings"), statement, proof),
        )
    })
    .map_err(|_| {
        format!(
            "`{}` and `{other}` are both declared and not shown to be the same",
            strings.make
        )
    })
}

/// The statement of a checked constant, as an axiom: enough where no value of
/// it is needed.
fn as_statement(ci: &ConstantInfo) -> ConstantInfo {
    ConstantInfo::Axiom(AxiomVal {
        common: ci.common().clone(),
        is_unsafe: ci.is_unsafe(),
    })
}

/// The kernel's ordinary check of one declaration, which then stands in `env`.
fn check(env: &mut Environment, ci: ConstantInfo) -> Result<(), String> {
    crate::check::check_constant_info(env, ci).map_err(|e| e.to_string())
}

/// A definition of this module's own.
fn definition(name: Name, ty: Expr, value: Expr, height: u32) -> ConstantInfo {
    ConstantInfo::Definition(DefinitionVal {
        all: vec![name.clone()],
        common: ConstantVal {
            name,
            level_params: Vec::new(),
            ty,
        },
        value,
        hints: ReducibilityHint::Regular(height),
        safety: DefinitionSafety::Safe,
    })
}

/// A theorem of this module's own.
fn theorem(name: Name, ty: Expr, value: Expr) -> ConstantInfo {
    ConstantInfo::Theorem(TheoremVal {
        all: vec![name.clone()],
        common: ConstantVal {
            name,
            level_params: Vec::new(),
            ty,
        },
        value,
    })
}

/// The constants `e` depends on, each once; a shared subterm is looked at once.
fn dependencies(e: &Expr) -> HashSet<Name> {
    let mut names = HashSet::new();
    let _ = find_dependency(e, |name| {
        if !names.contains(name) {
            names.insert(name.clone());
        }
        false
    });
    names
}

/// The declarations `roots` rest on: they, the constants their types and
/// values name, and theirs in turn. A theorem or an opaque constant is taken
/// for its statement alone (it is declared, so the kernel has checked it, and
/// the kernel never needs its value), as an axiom. An inductive type brings its
/// constructors and its recursors.
///
/// An unsafe or partial constant among them ends it: its definition need not
/// be well founded, so a proof over it proves nothing.
fn foundations(from: &dyn Declarations, roots: Vec<Name>) -> Result<Vec<ConstantInfo>, String> {
    let mut seen: HashSet<Name> = HashSet::new();
    let mut pending = roots;
    let mut out = Vec::new();
    while let Some(name) = pending.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        if seen.len() > MAX_CONSTANTS {
            return Err(format!("it rests on more than {MAX_CONSTANTS} constants"));
        }
        let ci = from
            .constant(&name)
            .ok_or_else(|| format!("it rests on `{name}`, which is not declared"))?;
        if !shapes::is_safe(&ci) {
            return Err(format!("it rests on `{name}`, which is unsafe or partial"));
        }
        pending.extend(dependencies(ci.ty()));
        match &*ci {
            ConstantInfo::Theorem(_) | ConstantInfo::Opaque(_) => {
                out.push(as_statement(&ci));
                continue;
            }
            ConstantInfo::Definition(dv) => pending.extend(dependencies(&dv.value)),
            ConstantInfo::Inductive(iv) => {
                pending.extend(iv.ctors.iter().cloned());
                pending.extend(iv.all.iter().cloned());
                let recursor = name.clone().append_str("rec");
                if from.constant(&recursor).is_some_and(|ci| ci.is_recursor()) {
                    pending.push(recursor);
                }
            }
            ConstantInfo::Constructor(cv) => pending.push(cv.induct.clone()),
            ConstantInfo::Recursor(rv) => {
                pending.extend(rv.all.iter().cloned());
                for rule in &rv.rules {
                    pending.push(rule.ctor.clone());
                    pending.extend(dependencies(&rule.rhs));
                }
            }
            ConstantInfo::Axiom(_) | ConstantInfo::Quotient(_) => {}
        }
        out.push(ci.into_owned());
    }
    Ok(out)
}

/// The environment in which one operation is judged, and what of the text
/// stands in it.
pub(super) struct Bench<'l> {
    laws: &'l Laws,
    env: Environment,
    standing: HashSet<String>,
}

impl<'l> Bench<'l> {
    /// An environment of `constants`, which the kernel has checked before,
    /// and in which `types` holds.
    fn new(laws: &'l Laws, constants: Vec<ConstantInfo>, types: LiteralFacts) -> Self {
        Self {
            laws,
            env: Environment::foundation(constants, types),
            standing: HashSet::new(),
        }
    }

    /// Prove `∀ x y, op x y = f x y`, with `op` the constant `name`, `f` the
    /// kernel's function and `=` the text's `%E` (numbers) or `%B` (truth
    /// values). The statement is built here, not read from the text.
    fn agree(&mut self, op: LiteralOp, name: &Name) -> Result<(), Unproved> {
        let leaf = op.parts().1;
        let equal = if op.is_test() { "B" } else { "E" };
        let law = format!("{leaf}_eq");
        for item in [equal, leaf, law.as_str()] {
            self.stand(item)?;
        }
        let nat = Expr::Const(Name::str("Nat"), Vec::new());
        let applied = |f: Name| {
            [1, 0].into_iter().fold(Expr::Const(f, Vec::new()), |f, i| {
                Expr::App(Node::new(f), Node::new(Expr::BVar(i)))
            })
        };
        let mut statement = Expr::Const(own_name(equal), Vec::new());
        for side in [applied(name.clone()), applied(own_name(leaf))] {
            statement = Expr::App(Node::new(statement), Node::new(side));
        }
        for binder in ["y", "x"] {
            statement = Expr::Pi(
                BinderInfo::Default,
                Name::str(binder),
                Node::new(nat.clone()),
                Node::new(statement),
            );
        }
        self.add_theorem(
            own_name("agree"),
            statement,
            Expr::Const(own_name(&law), Vec::new()),
        )
        .map_err(|cause| Unproved { step: law, cause })
    }

    /// Make the item `leaf` of the text stand, after the items it names.
    fn stand(&mut self, leaf: &str) -> Result<(), Unproved> {
        let at = |cause: String| Unproved {
            step: leaf.to_string(),
            cause,
        };
        if !self.standing.insert(leaf.to_string()) {
            return Ok(());
        }
        let parsed = self.laws.item(leaf).map_err(at)?;
        for used in parsed.uses {
            self.stand(used)?;
        }
        let name = own_name(leaf);
        match parsed.item {
            Item::Definition { ty, value } => self.add_definition(name, ty, value),
            Item::Argument {
                index,
                of,
                within,
                under,
            } => {
                let value = self.argument(index, &of, &within, under).map_err(at)?;
                let ty = TypeChecker::new(&self.env)
                    .infer_type(&value)
                    .map_err(|e| at(e.to_string()))?;
                self.add_definition(name, ty, value)
            }
            Item::Theorem { ty, proofs } => {
                let mut outcome = Err("no proof".to_string());
                for proof in proofs {
                    outcome = self.add_theorem(name.clone(), ty.clone(), proof);
                    if outcome.is_ok() {
                        break;
                    }
                }
                outcome
            }
        }
        .map_err(at)
    }

    /// The argument number `index` of the application of `of` that the value
    /// of `within` is, below its first `under` binders, as a function of these.
    fn argument(
        &self,
        index: usize,
        of: &Name,
        within: &Name,
        under: usize,
    ) -> Result<Expr, String> {
        let shape = || format!("the value of `{within}` is not an application of `{of}`");
        let mut body = self
            .env
            .find(within)
            .and_then(ConstantInfo::value)
            .ok_or_else(shape)?;
        let mut binders = Vec::new();
        for _ in 0..under {
            match body {
                Expr::Lam(info, name, ty, inner) => {
                    binders.push((*info, name, ty));
                    body = inner;
                }
                _ => return Err(shape()),
            }
        }
        let (head, args) = get_app_fn_args(body);
        if !matches!(head, Expr::Const(name, _) if name == of) {
            return Err(shape());
        }
        let mut value = (*args.get(index).ok_or_else(shape)?).clone();
        for (info, name, ty) in binders.into_iter().rev() {
            value = Expr::Lam(info, name.clone(), ty.clone(), Node::new(value));
        }
        Ok(value)
    }

    fn add_definition(&mut self, name: Name, ty: Expr, value: Expr) -> Result<(), String> {
        let height = dependencies(&value)
            .iter()
            .filter_map(|used| match self.env.find(used)?.reducibility_hint() {
                ReducibilityHint::Regular(height) => Some(height),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        let height = height.saturating_add(1);
        check(&mut self.env, definition(name, ty, value, height))
    }

    fn add_theorem(&mut self, name: Name, ty: Expr, value: Expr) -> Result<(), String> {
        check(&mut self.env, theorem(name, ty, value))
    }
}
