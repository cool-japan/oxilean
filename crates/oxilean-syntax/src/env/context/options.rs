//! Options: `set_option` (elaborated, `Elab/SetOption.lean`; at parse time,
//! `optionValueToDataValue?` of `Parser/Extension.lean`) and the two options parsers read
//! (rule E41 item 4).

use super::{ContextTracker, ElabIssue};
use crate::name::Name;
use crate::parser::{DataValue, Options};
use crate::syntax::lit::{is_nat_lit, is_str_lit};
use crate::syntax::Syntax;
use std::sync::OnceLock;

/// The name of the option `doc.verso`.
pub fn verso_name() -> &'static Name {
    static N: OnceLock<Name> = OnceLock::new();
    N.get_or_init(|| Name::dotted(VERSO))
}

/// The name of the option `doc.verso.module`.
pub fn verso_module_name() -> &'static Name {
    static N: OnceLock<Name> = OnceLock::new();
    N.get_or_init(|| Name::dotted(VERSO_MODULE))
}

/// `doc.verso`.
pub const VERSO: &str = "doc.verso";
/// `doc.verso.module`.
pub const VERSO_MODULE: &str = "doc.verso.module";

/// `Lean.Doc.Parser.ifVerso` inside `docComment` (`Term.lean`): the body of a documentation
/// comment is parsed as Verso iff `options.getBool doc.verso` (absent or not a Bool: `false`).
pub fn doc_comment_is_verso(options: &Options) -> bool {
    options.get_bool(verso_name(), false)
}

/// `ifVersoModuleDocs` inside `moduleDoc` (`Command.lean`): `doc.verso.module` when it is set,
/// otherwise `doc.verso`.
pub fn module_doc_is_verso(options: &Options) -> bool {
    match options.get(verso_module_name()) {
        Some(_) => options.get_bool(verso_module_name(), false),
        None => doc_comment_is_verso(options),
    }
}

/// `optionValueToDataValue?` (`Parser/Extension.lean`, lines 724-729; parse time, `set_option …
/// in` of every level): a string literal is a String (`isStrLit?`), a numeral a Nat
/// (`isNatLit?`), the atom `true`/`false` a Bool; anything else `None` (the option is left
/// unchanged while parsing). The decoders are [`crate::syntax::lit`]'s.
pub fn option_value_to_data_value(val: &Syntax) -> Option<DataValue> {
    if let Some(s) = is_str_lit(val) {
        return Some(DataValue::OfString(s));
    }
    if let Some(n) = is_nat_lit(val) {
        return Some(DataValue::OfNat(n));
    }
    match val {
        Syntax::Atom(a) if &*a.val == "true" => Some(DataValue::OfBool(true)),
        Syntax::Atom(a) if &*a.val == "false" => Some(DataValue::OfBool(false)),
        _ => None,
    }
}

/// The parse-time effect of `set_option name val in …` (`withSetOptionValueFnCore`): the
/// options with `name` (macro scopes erased) set to the value, or unchanged.
pub fn set_option_value(options: &Options, name: &Syntax, val: &Syntax) -> Options {
    match option_value_to_data_value(val) {
        Some(v) => options.set(name.get_id().erase_macro_scopes(), v),
        None => options.clone(),
    }
}

/// The declared value type of an option the tracker knows (`OptionDecl.defValue`'s
/// constructor): `Some(true)` for a Bool option.
fn known_bool_option(name: &Name) -> bool {
    name == verso_name() || name == verso_module_name()
}

impl ContextTracker {
    /// `elabSetOption` (standalone `set_option`): the value as `elabSetOption` reads it (string,
    /// numeral, `true`/`false`), validated against the option's type when the tracker knows
    /// it; set in the head scope when elaboration succeeds.
    pub(super) fn elab_set_option(&mut self, id: &Syntax, val: &Syntax) {
        let name = id.get_id().erase_macro_scopes();
        if name.is_anonymous() {
            return;
        }
        let value = if let Some(s) = is_str_lit(val) {
            Some(DataValue::OfString(s))
        } else if let Some(n) = is_nat_lit(val) {
            Some(DataValue::OfNat(n))
        } else {
            match val {
                Syntax::Atom(a) if &*a.val == "true" => Some(DataValue::OfBool(true)),
                Syntax::Atom(a) if &*a.val == "false" => Some(DataValue::OfBool(false)),
                _ => None,
            }
        };
        let value = match value {
            Some(v) if known_bool_option(&name) && !matches!(v, DataValue::OfBool(_)) => None,
            v => v,
        };
        match value {
            Some(v) => {
                let options = self.options().set(name, v);
                self.head_mut().scope.options = options;
            }
            None => self.effects.issues.push(ElabIssue::BadOptionValue(name)),
        }
    }
}
