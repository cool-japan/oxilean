//! **`name_poly_vars` and `name_power_vars`** (Mathlib, task 4.4, C-o): one `local notation3`
//! per variable.
//!
//! `Mathlib/Tactic/Ring/NamePolyVars.lean` (lines 47-62) and `NamePowerVars.lean` (lines 48-63)
//! declare `syntax (name := namePolyVarsOver) "name_poly_vars" (ppSpace ident),+ " over " term :
//! command` (and `namePowerVarsOver` with `"name_power_vars"`) and a `command_elab` that, for
//! the variables `vars` of the command, with `size := vars.size`, runs for every index `idx`
//!
//! ```text
//! elabCommand `(command| local notation3 $var:str =>
//!   MvPolynomial.X (R := $R) (σ := Fin $sizeStx) $idx)
//! ```
//!
//! (`MvPowerSeries.X` for `name_power_vars`), with `var := quote s!"{var.getId}"`. Each of the
//! `size` commands is elaborated by `elabCommand`, one after the other, in the environment the
//! previous ones left: [`super::layer::elaborate_in_sequence`]. What an earlier one declared
//! (its constant, hence the name `mkUnusedBaseName` must avoid) is visible to the next: the
//! variables `x` and `X` both generate `termX`, the second gets `termX_1`.
//!
//! The command each variable builds is [`super::notation3::notation3_command`] with the
//! attribute kind `local`, no documentation, attributes, precedence, name, priority or
//! pretty-printing option, the one string item and the right-hand side above; the registration
//! is [`super::notation3::elab_notation3`]'s.

use super::env::CommandEnv;
use super::layer::elaborate_in_sequence;
use super::notation3::{
    attr_kind_node, elab_notation3, notation3_command, notation3_str_item, Notation3CommandParts,
};
use super::outcome::{elab_error, AttrKind, HandlerResult, Outcome};
use super::quote::{app, atom, ident, null, num_lit};
use crate::name::Name;
use crate::syntax::Syntax;
use std::sync::OnceLock;

struct Kinds {
    name_poly_vars: Name,
    name_power_vars: Name,
    named_argument: Name,
    type_ascription: Name,
    hygienic_lparen: Name,
    hygiene_info: Name,
}

fn v_kinds() -> &'static Kinds {
    static CELL: OnceLock<Kinds> = OnceLock::new();
    CELL.get_or_init(|| Kinds {
        name_poly_vars: Name::dotted("Mathlib.Tactic.namePolyVarsOver"),
        name_power_vars: Name::dotted("Mathlib.Tactic.namePowerVarsOver"),
        named_argument: Name::dotted("Lean.Parser.Term.namedArgument"),
        type_ascription: Name::dotted("Lean.Parser.Term.typeAscription"),
        hygienic_lparen: Name::dotted("Lean.Parser.Term.hygienicLParen"),
        hygiene_info: Name::mk_simple("hygieneInfo"),
    })
}

/// The node kind of `name_poly_vars`.
pub fn name_poly_vars_kind() -> &'static Name {
    &v_kinds().name_poly_vars
}

/// The node kind of `name_power_vars`.
pub fn name_power_vars_kind() -> &'static Name {
    &v_kinds().name_power_vars
}

/// `(name := $arg)`: `Term.namedArgument` = `atomic ("(" ident " := ") termParser ")"`.
fn named_argument(name: &str, value: Syntax) -> Syntax {
    Syntax::mk_node(
        v_kinds().named_argument.clone(),
        vec![atom("("), ident(name), atom(":="), value, atom(")")],
    )
}

/// `` `(($e : $ty)) ``: `Term.typeAscription` = `hygienicLParen termParser " :" optional(ppSpace
/// termParser) ")"`, `hygienicLParen` = `"(" hygieneInfo`.
fn type_ascription(e: Syntax, ty: Syntax) -> Syntax {
    let k = v_kinds();
    let lparen = Syntax::mk_node(
        k.hygienic_lparen.clone(),
        vec![
            atom("("),
            Syntax::mk_node(k.hygiene_info.clone(), vec![null(vec![ident("anonymous")])]),
        ],
    );
    Syntax::mk_node(
        k.type_ascription.clone(),
        vec![lparen, e, atom(":"), null(vec![ty]), atom(")")],
    )
}

/// The right-hand side `$ctor (R := $r) (σ := Fin $size) $idx` with `$idx` = `(($i : Fin
/// $size))`, `$size` and `$i` number literals.
fn rhs(ctor: &str, r: &Syntax, size: u64, i: u64) -> Syntax {
    let fin_size = || app(ident("Fin"), vec![num_lit(size)]);
    app(
        Syntax::mk_ident(Name::dotted(ctor)),
        vec![
            named_argument("R", r.clone()),
            named_argument("σ", fin_size()),
            type_ascription(num_lit(i), fin_size()),
        ],
    )
}

/// The variables of `name_poly_vars $vars:ident,* over $R:term` and `R` (the elements of the
/// `sepBy`, every other child of its null node).
fn parts(stx: &Syntax, kind: &Name) -> HandlerResult<(Vec<Syntax>, Syntax)> {
    if !(stx.is_of_kind(kind)
        && stx.get_num_args() == 4
        && stx.get_arg(1).get_num_args() % 2 == 1
        && stx
            .get_arg(1)
            .get_args()
            .iter()
            .step_by(2)
            .all(Syntax::is_ident))
    {
        return elab_error("unsupported syntax");
    }
    let vars = stx
        .get_arg(1)
        .get_args()
        .iter()
        .step_by(2)
        .cloned()
        .collect();
    Ok((vars, stx.get_arg(3).clone()))
}

/// **The `local notation3` commands** `name_poly_vars` / `name_power_vars` elaborate, one per
/// variable, for the constructor `ctor` (`MvPolynomial.X`, `MvPowerSeries.X`).
pub fn notation3_commands(stx: &Syntax, kind: &Name, ctor: &str) -> HandlerResult<Vec<Syntax>> {
    let (vars, r) = parts(stx, kind)?;
    let size = u64::try_from(vars.len()).unwrap_or(u64::MAX);
    Ok(vars
        .iter()
        .enumerate()
        .map(|(idx, var)| {
            notation3_command(Notation3CommandParts {
                doc: null(Vec::new()),
                attrs: null(Vec::new()),
                attr_kind: attr_kind_node(&AttrKind::Local),
                prec: null(Vec::new()),
                name: null(Vec::new()),
                prio: null(Vec::new()),
                pp: null(Vec::new()),
                items: vec![notation3_str_item(&var.get_id().to_string())],
                rhs: rhs(ctor, &r, size, u64::try_from(idx).unwrap_or(u64::MAX)),
            })
        })
        .collect())
}

fn elaborate(env: &dyn CommandEnv, stx: &Syntax, kind: &Name, ctor: &str) -> Outcome {
    match notation3_commands(stx, kind, ctor) {
        Ok(cmds) => elaborate_in_sequence(env, &cmds, &|e, c| elab_notation3(e, c)),
        Err(e) => e.into_outcome(),
    }
}

/// **`name_poly_vars`**: the registrations of its `local notation3` per variable.
pub fn elab_name_poly_vars(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    elaborate(env, stx, name_poly_vars_kind(), "MvPolynomial.X")
}

/// **`name_power_vars`**: the registrations of its `local notation3` per variable.
pub fn elab_name_power_vars(env: &dyn CommandEnv, stx: &Syntax) -> Outcome {
    elaborate(env, stx, name_power_vars_kind(), "MvPowerSeries.X")
}
