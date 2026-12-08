//! The commands of the final pipeline that declare nothing and change the scope or other
//! declarations: `include` / `omit` (Lean's `elabInclude` / `elabOmit`,
//! `Lean/Elab/BuiltinCommand.lean`) and `attribute [attrs] names` (Lean's `elabAttr`).

use super::pipeline::push_decl_error;
use super::scopes::Scopes;
use super::types::{DeclElab, DeclStatus, DiagnosticCause, FileElab};
use crate::elab_decl::DeclElabError;
use crate::elaborate::missing_core;
use crate::elaborate::ElabError;
use oxilean_kernel::{Environment, Name};
use oxilean_parse::{print_expr, Binder, BinderKind, Located};

/// `include h₁ h₂` / `omit h [inst]`: the variables named must be section variables of the
/// scope (Lean's errors otherwise); then every later declaration of the scope takes the
/// included ones, and an omitted instance-implicit variable is no longer taken for its
/// dependencies alone. Returns whether it raised an error.
pub(super) fn include_omit(
    out: &mut FileElab,
    decl: &mut DeclElab,
    index: usize,
    scopes: &mut Scopes,
    omit: bool,
    targets: &[Binder],
) -> bool {
    let variables = scopes.variables();
    let mut resolved: Vec<String> = Vec::new();
    for target in targets {
        match (&target.ty, omit) {
            // A name: a variable of the scope (`getBracketedBinderIds` of the `variable`s).
            (None, _) => {
                if variables.iter().any(|v| v.name == target.name) {
                    resolved.push(target.name.clone());
                } else {
                    let message = if omit {
                        format!(
                            "`{}` did not match any variables in the current scope",
                            target.name
                        )
                    } else {
                        format!(
                            "invalid 'include', variable `{}` has not been declared in the \
                             current scope",
                            target.name
                        )
                    };
                    return fail(out, decl, index, scope_variable_error(message));
                }
            }
            // `omit [x : T]`: the variable named `x`.
            (Some(_), true) if target.name != "_" => {
                if variables.iter().any(|v| v.name == target.name) {
                    resolved.push(target.name.clone());
                } else {
                    let message = format!(
                        "`[{} : …]` did not match any variables in the current scope",
                        target.name
                    );
                    return fail(out, decl, index, scope_variable_error(message));
                }
            }
            // `omit [T]`: Lean matches the elaborated type of every variable by definitional
            // equality; OxiLean compares the written types.
            (Some(ty), true) => {
                let written = print_expr(&ty.value);
                let matching = variables.iter().find(|v| {
                    v.info == BinderKind::Instance
                        && v.ty
                            .as_deref()
                            .is_some_and(|t| print_expr(&t.value) == written)
                });
                match matching {
                    Some(v) => resolved.push(instance_key(v)),
                    None => {
                        let message = format!(
                            "OxiLean matches `omit [{written}]` against the written types of \
                             the section variables only (Lean compares the elaborated types), \
                             and no instance variable is written `{written}`"
                        );
                        decl.status = DeclStatus::Unsupported;
                        push_decl_error(
                            out,
                            decl,
                            index,
                            DiagnosticCause::Elaboration(DeclElabError::not_elaborated(
                                message.clone(),
                            )),
                            message,
                            None,
                        );
                        return true;
                    }
                }
            }
            (Some(_), false) => {}
        }
    }
    for name in resolved {
        scopes.add_inclusion(!omit, &name);
    }
    decl.status = DeclStatus::NoDeclaration;
    false
}

/// Lean's error for an `include` / `omit` of a name that is no variable of the scope, charged
/// to the user unless a reading guard withholds it (a `variable` OxiLean did not read may have
/// declared it).
fn scope_variable_error(message: String) -> DeclElabError {
    match crate::verdict::certify_confirmed(crate::verdict::ConfirmedClass::ScopeVariable, true) {
        Ok(cert) => DeclElabError::User(crate::verdict::UserError {
            cert,
            message,
            subject: None,
        }),
        Err(limit) => DeclElabError::Limit(limit),
    }
}

/// The key under which an `omit [T]` records an instance variable: its name, or for an
/// anonymous one (`[Inhabited α]`) its written type.
pub(super) fn instance_key(v: &Binder) -> String {
    if v.name != "_" {
        return v.name.clone();
    }
    match v.ty.as_deref() {
        Some(t) => format!("[{}]", print_expr(&t.value)),
        None => v.name.clone(),
    }
}

/// `attribute [attrs] names`: every name must be a declaration (Lean's "Unknown constant" at
/// the name otherwise; a declaration of the file OxiLean did not elaborate, or a constant of
/// Lean's library, is the named outcome). OxiLean applies no attribute (no `simp` set, no
/// instance table of Lean's): the command is the named outcome that says so. Returns whether
/// it raised an error.
pub(super) fn attribute_command(
    out: &mut FileElab,
    decl: &mut DeclElab,
    index: usize,
    env: &Environment,
    scopes: &Scopes,
    attrs: &[String],
    names: &[Located<String>],
) -> bool {
    let namespace = scopes.namespace();
    for name in names {
        if resolve(env, namespace.as_deref(), &name.value).is_some() {
            continue;
        }
        let error = crate::verdict::names::unknown_constant(env, &name.value);
        let unsupported = error.is_unsupported();
        decl.status = if unsupported {
            DeclStatus::Unsupported
        } else {
            DeclStatus::ElabError
        };
        let error = DeclElabError::Elab(error);
        let message = error.to_string();
        push_decl_error(
            out,
            decl,
            index,
            DiagnosticCause::Elaboration(error),
            message,
            Some(name.span.clone()),
        );
        return !unsupported;
    }
    let shown: Vec<&str> = attrs.iter().map(String::as_str).collect();
    let message = format!(
        "OxiLean does not apply attributes yet (`attribute [{}]`): it found the declarations \
         named and checked nothing else",
        shown.join(", ")
    );
    decl.status = DeclStatus::Unsupported;
    let error = DeclElabError::Elab(ElabError::not_elaborated(message.clone()));
    push_decl_error(
        out,
        decl,
        index,
        DiagnosticCause::Elaboration(error),
        message,
        None,
    );
    false
}

/// The constant `name` names from inside `namespace` (the innermost namespace first, then the
/// enclosing ones, then the root), if the environment has it.
fn resolve(env: &Environment, namespace: Option<&str>, name: &str) -> Option<Name> {
    let mut prefixes: Vec<String> = Vec::new();
    if let Some(ns) = namespace {
        let parts: Vec<&str> = ns.split('.').collect();
        for k in (1..=parts.len()).rev() {
            prefixes.push(parts[..k].join("."));
        }
    }
    prefixes
        .iter()
        .map(|p| format!("{p}.{name}"))
        .chain(std::iter::once(name.to_string()))
        .map(Name::str)
        .find(|n| env.contains(n))
}

/// Reports `error` at the command and marks it failed.
fn fail(out: &mut FileElab, decl: &mut DeclElab, index: usize, error: DeclElabError) -> bool {
    decl.status = DeclStatus::ElabError;
    let message = error.to_string();
    push_decl_error(
        out,
        decl,
        index,
        DiagnosticCause::Elaboration(error),
        message,
        None,
    );
    true
}
