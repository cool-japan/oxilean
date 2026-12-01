//! Options: `set_option` (elaborated, `Elab/SetOption.lean`; at parse time,
//! `optionValueToDataValue?` of `Parser/Extension.lean`) and the two options parsers read
//! (rule E41 item 4).

use super::{ContextTracker, ElabIssue};
use crate::name::Name;
use crate::parser::{DataValue, Options};
use crate::syntax::{kinds, Syntax};
use crate::token::classes::is_whitespace;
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

/// `Syntax.isNatLit?`: the value of a `num` literal node (decimal, `0x`, `0b`, `0o`).
fn nat_lit(stx: &Syntax) -> Option<u64> {
    let text = stx.is_lit(kinds::num_lit())?;
    let (digits, radix) = if let Some(r) = text.strip_prefix("0x").or(text.strip_prefix("0X")) {
        (r, 16)
    } else if let Some(r) = text.strip_prefix("0b").or(text.strip_prefix("0B")) {
        (r, 2)
    } else if let Some(r) = text.strip_prefix("0o").or(text.strip_prefix("0O")) {
        (r, 8)
    } else {
        (text, 10)
    };
    u64::from_str_radix(digits, radix).ok()
}

/// `Syntax.isStrLit?`: the value of a `str` literal node (`decodeStrLit`: the escapes `\\`,
/// `\"`, `\'`, `\n`, `\t`, `\r`, `\xHH`, `\u{H…}` and the string gap `\` whitespace).
fn str_lit(stx: &Syntax) -> Option<String> {
    let text = stx.is_lit(kinds::str_lit())?;
    let inner = text.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::new();
    let mut chars = inner.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            '\\' => out.push('\\'),
            '"' => out.push('"'),
            '\'' => out.push('\''),
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'x' => {
                let hex: String = [chars.next()?, chars.next()?].iter().collect();
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            'u' => {
                if chars.next()? != '{' {
                    return None;
                }
                let mut hex = String::new();
                loop {
                    match chars.next()? {
                        '}' => break,
                        h => hex.push(h),
                    }
                }
                out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
            }
            // `decodeStringGap`: a gap starts with a whitespace character and skips every
            // following one, with `Char.isWhitespace` (space, tab, CR, LF: a no-break space
            // ends the gap and stays in the value).
            w if is_whitespace(w) => {
                while chars.peek().copied().is_some_and(is_whitespace) {
                    chars.next();
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

/// `optionValueToDataValue?` (parse time, `set_option … in` of every level): a string literal
/// is a String, a numeral a Nat, the atom `true`/`false` a Bool; anything else `None` (the
/// option is left unchanged while parsing).
pub fn option_value_to_data_value(val: &Syntax) -> Option<DataValue> {
    if let Some(s) = str_lit(val) {
        return Some(DataValue::OfString(s));
    }
    if let Some(n) = nat_lit(val) {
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
        let value = if let Some(s) = str_lit(val) {
            Some(DataValue::OfString(s))
        } else if let Some(n) = nat_lit(val) {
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
