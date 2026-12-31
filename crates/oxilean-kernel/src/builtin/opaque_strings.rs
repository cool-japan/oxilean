//! The kernel's strings without their structure.
//!
//! [`crate::init_builtin_env`] declares `String` as an inductive type over
//! `List Char`. In Lean it is a structure over UTF-8 bytes, so an environment
//! that is to state what Lean states cannot keep that constructor and its
//! recursor. It takes them out ([`Environment::retract`]) and has the kernel
//! declare the opaque strings of this module in their place.

use crate::{BinderInfo, Declaration, EnvError, Environment, Expr, Level, Name, Node};
use std::fmt;

/// Why [`add_opaque_strings`] declared nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum OpaqueStringsError {
    /// The environment was not made by [`crate::init_builtin_env`]: what is
    /// declared in it is not the kernel's.
    NotTheBuiltins,
    /// One of the four names is taken.
    AlreadyDeclared(Name),
    /// `Nat`, `List` or `Char` is not what a string literal takes it for; the
    /// reason is that of [`crate::LiteralFacts::check_natural_numbers`] or of
    /// [`crate::LiteralFacts::check_strings`].
    NoStringLiterals(String),
}

impl fmt::Display for OpaqueStringsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotTheBuiltins => write!(
                f,
                "the opaque strings belong to the builtin environment, and this is another one"
            ),
            Self::AlreadyDeclared(name) => write!(f, "`{name}` is declared already"),
            Self::NoStringLiterals(reason) => write!(f, "{reason}"),
        }
    }
}

impl std::error::Error for OpaqueStringsError {}

/// Declare `String`, `String.mk`, `String.length` and `String.append` in an
/// environment of the builtins that has none of them any more, each as an
/// axiom with the statement it has in Lean:
///
/// ```text
/// String        : Type
/// String.mk     : List Char → String
/// String.length : String → Nat
/// String.append : String → String → String
/// ```
///
/// `String.length` (the number of characters) and `String.append` are computed
/// on literals, as they are among the builtins. A literal has the type
/// `String` and is not written out: that `"a"` is `String.mk` of a list holds
/// where `String.mk` is a constructor, and here it is not one.
///
/// The names and the statements are the kernel's and none is an argument. So
/// the environment says of the four only what stands above, and the rule for
/// the two operations is all they mean. What holds of a constant holds while
/// it is declared: one that is taken out and declared again by someone else is
/// an axiom like any other.
///
/// # Errors
/// [`OpaqueStringsError`]. The environment is then as it was.
pub fn add_opaque_strings(env: &mut Environment) -> Result<(), OpaqueStringsError> {
    if !env.has_literal_primitives() {
        return Err(OpaqueStringsError::NotTheBuiltins);
    }
    let declarations = statements();
    if let Some(taken) = declarations.iter().find(|d| env.contains(d.name())) {
        return Err(OpaqueStringsError::AlreadyDeclared(taken.name().clone()));
    }
    let mut next = env.clone();
    for declaration in declarations {
        next.add(declaration).map_err(|e| match e {
            EnvError::DuplicateDeclaration(name) => OpaqueStringsError::AlreadyDeclared(name),
            other => OpaqueStringsError::NoStringLiterals(other.to_string()),
        })?;
    }
    next.note_opaque_strings()
        .map_err(OpaqueStringsError::NoStringLiterals)?;
    *env = next;
    Ok(())
}

/// The four declarations.
fn statements() -> [Declaration; 4] {
    let constant = |name: &str| Expr::Const(Name::str(name), vec![]);
    let string = || constant("String");
    let pi = |binder: &str, from: Expr, to: Expr| {
        Expr::Pi(
            BinderInfo::Default,
            Name::str(binder),
            Node::new(from),
            Node::new(to),
        )
    };
    let axiom = |name: &str, ty: Expr| Declaration::Axiom {
        name: Name::str(name),
        univ_params: vec![],
        ty,
    };
    let chars = Expr::App(
        Node::new(Expr::Const(Name::str("List"), vec![Level::zero()])),
        Node::new(constant("Char")),
    );
    [
        axiom("String", Expr::Sort(Level::succ(Level::zero()))),
        axiom("String.mk", pi("data", chars, string())),
        axiom("String.length", pi("s", string(), constant("Nat"))),
        axiom(
            "String.append",
            pi("a", string(), pi("b", string(), string())),
        ),
    ]
}
