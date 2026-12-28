//! The shapes the searches of rule E read (fix turn 5 of package 9 of step S4w): the form of a
//! configuration item, what is data, a pattern that opens a quotation, the `macro` instances of a
//! command. Split out of [`super`] to keep that file below the line limit.

#[cfg(feature = "instrument-faults")]
pub(crate) use crate::command::cmd_macro::planted;
use crate::name::Name;
use crate::syntax::Syntax;

/// The three forms of a configuration item.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfigForm {
    /// `+n`.
    On,
    /// `-n`.
    Off,
    /// `(n := v)`.
    Value,
}

/// The form of a configuration item as `foldConfigM` reads it
/// (`Lean/Elab/ConfigEval/Basic.lean`, lines 177-236): by its ATOMS, never by its kind: two
/// arguments of which the first is the atom `+` or `-`, or at most five of which the first is
/// the atom `(`. `None` (a door for the caller) for another shape, and for an item whose kind
/// says another form than its atom: no parser makes such a node, macro code does (`setKind`,
/// `modifyArg`; fix turn 5 of package 9 of step S4w, finding F-1, real Lean `t5a_cmdneg`,
/// `t5a_native`: the kind of `-native` with the atom `+` runs the user's code).
pub(crate) fn config_item_form(item: &Syntax) -> Option<ConfigForm> {
    let args = item.get_num_args();
    let atom = item.get_arg(0);
    let read = match atom.get_atom_val() {
        "+" if args == 2 => ConfigForm::On,
        "-" if args == 2 => ConfigForm::Off,
        "(" if (4..=5).contains(&args) => ConfigForm::Value,
        _ => return None,
    };
    let said = match item.get_kind().last_str() {
        Some("posConfigItem") => ConfigForm::On,
        Some("negConfigItem") => ConfigForm::Off,
        Some("valConfigItem") => ConfigForm::Value,
        _ => return None,
    };
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::ConfigItemsByKind) {
        return Some(said);
    }
    (atom.is_atom() && read == said).then_some(read)
}

/// Whether `stx` is a quotation whose content is DATA for the searches of this module: by its
/// kind ([`Syntax::is_toolchain_quot`]), not by the last component of the kind, which a user's
/// `syntax (name := X.quot)` can have (finding F-4, real Lean `t5a_quotkind`).
pub(crate) fn is_data(stx: &Syntax) -> bool {
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::QuotByLastComponent) {
        return stx.is_quot();
    }
    stx.is_toolchain_quot()
}

/// **A pattern that takes a part out of a quotation** (finding F-3; real Lean `t5a_pats`,
/// `t5a_patmr`): in `` `(zzs `($x)) => `($x) `` the variable stands below a quotation INSIDE
/// the pattern, so what it binds was data where the macro is used, asked nothing, and is
/// elaborated where the right side puts it. Such a rule can take a door out of a quotation: a
/// rule with a door. `alt`: a `Term.matchAlt` (`"|" patterns "=>" rhs`); a quotation is here
/// what Lean's patterns take for one (`Syntax.isQuot`, by the last component: the wide side).
fn pattern_opens_quotation(alt: &Syntax) -> bool {
    #[cfg(feature = "instrument-faults")]
    if planted::is(planted::Fault::PatternBelowQuotation) {
        return false;
    }
    let mut todo = vec![(alt.get_arg(1), 0_u8)];
    while let Some((stx, depth)) = todo.pop() {
        if depth >= 2 && (stx.is_any_antiquot() || stx.is_antiquots()) {
            return true;
        }
        let quotation = stx.is_quot() || stx.get_kind().last_str() == Some("quotSeq");
        // `` `(cat| …) `` is a node of kind `cat.quot` in one of `Term.quot`: one quotation.
        let depth = match (quotation, stx.get_args()) {
            (true, [inner]) if inner.is_quot() => depth,
            (true, _) => depth.saturating_add(1).min(2),
            (false, _) => depth,
        };
        todo.extend(stx.get_args().iter().map(|a| (a, depth)));
    }
    false
}

/// The first alternative of `stx` (at any depth) whose pattern opens a quotation
/// ([`pattern_opens_quotation`]).
pub(crate) fn has_opening_pattern(stx: &Syntax) -> bool {
    let alt = Name::from_parts(&["Lean", "Parser", "Term", "matchAlt"]);
    stx.top_down(false)
        .any(|n| n.is_of_kind(&alt) && pattern_opens_quotation(n))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(kind: &str, args: Vec<Syntax>) -> Syntax {
        Syntax::mk_node(Name::dotted(kind), args)
    }

    fn item(kind: &str, sign: &str, name: &str) -> Syntax {
        node(
            &format!("Lean.Parser.Tactic.{kind}"),
            vec![Syntax::mk_atom(sign), Syntax::mk_ident(Name::dotted(name))],
        )
    }

    /// Clause E4 (finding F-1): `foldConfigM` reads the atom; an item whose kind says another
    /// form is a door, whatever the two say. Real Lean: `t5a_cmdneg` (`-native` with the atom
    /// `+` runs the user's code).
    #[test]
    fn config_items_are_read_by_their_atoms() {
        assert!(config_item_form(&item("posConfigItem", "+", "native")) == Some(ConfigForm::On));
        assert!(config_item_form(&item("negConfigItem", "-", "native")) == Some(ConfigForm::Off));
        for (kind, sign) in [
            ("negConfigItem", "+"),
            ("posConfigItem", "-"),
            ("valConfigItem", "+"),
            ("other", "-"),
        ] {
            assert!(config_item_form(&item(kind, sign, "native")).is_none());
        }
        #[cfg(feature = "instrument-faults")]
        {
            planted::set(Some(planted::Fault::ConfigItemsByKind));
            let read = config_item_form(&item("negConfigItem", "+", "native"));
            planted::set(None);
            assert!(read == Some(ConfigForm::Off), "the fault is seen");
        }
    }

    /// Clause E7 (finding F-4): every parser of the toolchain whose node kind ends in `quot`
    /// makes a node of the list, and the quotation of a declared category stands in one; a
    /// user's `X.quot` is none.
    #[test]
    fn data_are_the_quotation_kinds_of_the_toolchain() {
        let core = crate::grammar::embedded::FILES
            .iter()
            .find(|(n, _)| *n == "core.jsonl")
            .map(|(_, t)| *t)
            .expect("core.jsonl is shipped");
        let (mut outer, mut inner) = (0, 0);
        for line in core.lines() {
            let Ok(record) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            let Some(kind) = record.get("kind").and_then(|k| k.as_str()) else {
                continue;
            };
            let quotation = |k: &str| matches!(k.rsplit('.').next(), Some("quot" | "dynamicQuot"));
            if quotation(kind) {
                assert!(
                    is_data(&node(kind, Vec::new())),
                    "{kind} is not in the list"
                );
                outer += 1;
            }
            // The nodes inside: a category's quotation.
            let nested = record.pointer("/tree/p/kind").and_then(|k| k.as_str());
            if let Some(nested) = nested.filter(|k| quotation(k)) {
                assert!(
                    quotation(kind),
                    "{nested} stands in no quotation of the toolchain"
                );
                inner += 1;
            }
        }
        assert!(outer >= 20 && inner >= 15, "{outer} and {inner}");
        assert!(!is_data(&node("Zz.quot", Vec::new())));
    }
}
