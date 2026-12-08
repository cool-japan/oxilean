//! The declarations OxiLean does not elaborate at all: `structure`, `class`, `class inductive`,
//! `inductive` (every form), a `deriving` clause, `deriving instance`, `instance` and `mutual`
//! (decision D3 of round 3).
//!
//! Lean generates from such a declaration a family of constants (the constructors, the
//! projections, the recursor, the class registration, the derived instances). The legacy
//! elaborator generates none of them, and a stub (an axiom of the type's name) would be shown as
//! `checked` while every use of a constructor or a field fails. So each of these is the named
//! outcome `unsupported`, NOTHING of it is added to the environment, and the declaration is a
//! file gap under its own name and line: every later use says "uses `T` (line N), which OxiLean
//! did not elaborate" (see [`crate::elaborate::missing_core`]).
//!
//! An `instance` is one of them even in the form `instance name : C a := value`: Lean accepts it
//! only when `C` is a class ("The declaration `x` should not be an instance as its return type
//! `T` is not a type class" otherwise, recorded with real Lean), and OxiLean's environment has
//! no class: the user's classes are gaps of this module, Lean's are constants of its library.

use super::types::DeclElabError;
use oxilean_parse::{Constructor, Decl, FieldDecl};

/// The named outcome of `decl` when it is one of the declarations of this module (looking
/// through attributes), declared under the full name `full` (its namespace included); `None`
/// for every other command.
pub fn structure_like_outcome(decl: &Decl, full: Option<&str>) -> Option<DeclElabError> {
    let name = |own: &str| full.map_or_else(|| own.to_string(), str::to_string);
    let what = match decl {
        Decl::Attribute { decl: inner, .. } => return structure_like_outcome(&inner.value, full),
        Decl::Structure {
            name: own,
            ctor,
            fields,
            deriving,
            ..
        } => structure_sentence(
            "structure",
            &name(own),
            ctor.as_ref().map(|c| c.name.as_str()),
            fields,
            deriving,
        ),
        Decl::ClassDecl {
            name: own,
            ctor,
            fields,
            deriving,
            ..
        } => structure_sentence(
            "class",
            &name(own),
            ctor.as_ref().map(|c| c.name.as_str()),
            fields,
            deriving,
        ),
        Decl::Inductive {
            name: own,
            ctors,
            deriving,
            is_class,
            ..
        } => inductive_sentence(&name(own), ctors, deriving, *is_class),
        Decl::Derive {
            instances,
            type_name,
        } => format!(
            "OxiLean does not elaborate `deriving instance` yet (it would have to generate the \
             instance{} {} for `{type_name}`)",
            plural(instances.len()),
            listed(instances.iter().map(String::as_str))
        ),
        Decl::InstanceDecl { class_name, .. } => format!(
            "OxiLean does not elaborate `instance` declarations yet (it would have to check that \
             `{class_name}` is a class and register the instance; OxiLean has no type classes)"
        ),
        Decl::Mutual { decls } => {
            let names: Vec<&str> = decls.iter().filter_map(|d| d.value.name()).collect();
            format!(
                "OxiLean does not elaborate `mutual` blocks yet (they declare {} together)",
                listed(names.iter().copied())
            )
        }
        _ => return None,
    };
    Some(DeclElabError::not_elaborated(format!(
        "{what}. Lean may accept this declaration."
    )))
}

/// The sentence of a `structure` or a `class` named `full`.
fn structure_sentence(
    keyword: &str,
    full: &str,
    ctor: Option<&str>,
    fields: &[FieldDecl],
    deriving: &[String],
) -> String {
    let ctor = format!("`{full}.{}`", ctor.unwrap_or("mk"));
    let projections: Vec<String> = fields
        .iter()
        .flat_map(|f| f.names.iter())
        .map(|f| format!("`{full}.{f}`"))
        .collect();
    let mut parts = vec![format!("the constructor {ctor}")];
    if !projections.is_empty() {
        parts.push(format!(
            "the projection{} {}",
            plural(projections.len()),
            projections.join(", ")
        ));
    }
    parts.push("the recursor".to_string());
    let mut generated = listed(parts.iter().map(String::as_str));
    if keyword == "class" {
        generated.push_str(", and register the class");
    }
    format!(
        "OxiLean does not elaborate `{keyword}` declarations yet (it would have to generate \
         {generated}{})",
        deriving_part(deriving)
    )
}

/// The sentence of an `inductive` (or `class inductive`) named `full`.
fn inductive_sentence(
    full: &str,
    ctors: &[Constructor],
    deriving: &[String],
    is_class: bool,
) -> String {
    let names: Vec<String> = ctors
        .iter()
        .map(|c| format!("`{full}.{}`", c.name))
        .collect();
    let mut parts = Vec::new();
    if !names.is_empty() {
        parts.push(format!(
            "the constructor{} {}",
            plural(names.len()),
            names.join(", ")
        ));
    }
    parts.push("the recursor".to_string());
    let mut generated = listed(parts.iter().map(String::as_str));
    if is_class {
        generated.push_str(", and register the class");
    }
    let keyword = if is_class {
        "class inductive"
    } else {
        "inductive"
    };
    format!(
        "OxiLean does not elaborate `{keyword}` declarations yet (it would have to generate \
         {generated}{})",
        deriving_part(deriving)
    )
}

/// The part of a sentence for a `deriving` clause.
fn deriving_part(deriving: &[String]) -> String {
    if deriving.is_empty() {
        String::new()
    } else {
        format!(
            ", and derive {}",
            listed(deriving.iter().map(|d| d.as_str()))
        )
    }
}

/// `"s"` for more than one.
fn plural(n: usize) -> &'static str {
    if n == 1 {
        ""
    } else {
        "s"
    }
}

/// `a`, `a and b`, `a, b and c`.
fn listed<'a>(items: impl Iterator<Item = &'a str>) -> String {
    let items: Vec<&str> = items.collect();
    match items.split_last() {
        None => String::new(),
        Some((last, [])) => (*last).to_string(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decl(src: &str) -> Decl {
        match oxilean_parse::Parser::from_source(src).parse_decl() {
            Ok(d) => d.value,
            Err(e) => panic!("parse {src}: {e}"),
        }
    }

    fn sentence(src: &str, full: Option<&str>) -> String {
        match structure_like_outcome(&decl(src), full) {
            Some(e) => {
                assert!(e.is_unsupported(), "{e}");
                e.to_string()
            }
            None => panic!("{src}: no named outcome"),
        }
    }

    #[test]
    fn a_structure_names_what_lean_generates() {
        let s = sentence("structure Point where\n  x : Nat\n  y : Nat", None);
        assert!(
            s.contains(
                "OxiLean does not elaborate `structure` declarations yet (it would have to \
                 generate the constructor `Point.mk`, the projections `Point.x`, `Point.y` and \
                 the recursor). Lean may accept this declaration."
            ),
            "{s}"
        );
        let s = sentence("structure Vec2 where\n  x : Nat", Some("Geo.Vec2"));
        assert!(
            s.contains("`Geo.Vec2.mk`, the projection `Geo.Vec2.x`"),
            "{s}"
        );
    }

    #[test]
    fn classes_inductives_and_the_rest() {
        let s = sentence("class Shape (α : Type) where\n  area : α → Nat", None);
        assert!(
            s.contains("`class` declarations") && s.contains("register the class"),
            "{s}"
        );
        let s = sentence("inductive Light where\n  | on\n  | off", None);
        assert!(
            s.contains("the constructors `Light.on`, `Light.off` and the recursor"),
            "{s}"
        );
        let s = sentence("structure Dot where\n  x : Nat\n  deriving Repr", None);
        assert!(s.contains("and derive Repr"), "{s}");
        let s = sentence("instance natShape : Shape Nat := ⟨fun n => n⟩", None);
        assert!(
            s.contains("`instance` declarations") && s.contains("`Shape`"),
            "{s}"
        );
        let s = sentence("@[simp] structure W where\n  a : Nat", None);
        assert!(s.contains("`structure` declarations"), "{s}");
        assert!(structure_like_outcome(&decl("def f : Nat := Nat.zero"), None).is_none());
    }

    #[test]
    fn lists_read_as_english() {
        assert_eq!(listed(["a"].into_iter()), "a");
        assert_eq!(listed(["a", "b"].into_iter()), "a and b");
        assert_eq!(listed(["a", "b", "c"].into_iter()), "a, b and c");
    }
}
