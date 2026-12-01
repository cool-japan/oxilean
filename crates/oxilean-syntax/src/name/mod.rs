//! Lean's hierarchical names (`Lean.Name`).
//!
//! A [`Name`] is the anonymous name, or a prefix name followed by one component that is a string
//! or a number: `Lean.Parser.Term.app` is `str (str (str (str anonymous "Lean") "Parser") "Term")
//! "app"`. Syntax node kinds, parser categories, declaration names, namespaces and option names
//! are all names.
//!
//! # Representation: shared cells, no interning
//!
//! A name is a reference-counted chain of cells, one per component, each cell holding its prefix,
//! its component and a hash of the whole name computed once at construction.
//!
//! * `clone` is one reference-count increment.
//! * `==` first compares the pointers, then the cached hashes, and walks the components only when
//!   both are equal; names of different text are told apart without touching their strings.
//! * Names with a common prefix share the cells of that prefix.
//!
//! There is deliberately **no global interning table**. An interner is process-wide mutable state:
//! it needs a lock or thread-local tables (files are parsed in parallel and parsers are shared
//! between threads), it grows without bound when macro-scoped names are created, and it makes the
//! `wasm32` build and tests depend on initialisation order. The grammar data is loaded once and its
//! names are shared through the reference counts from then on, so the pointer comparison already
//! succeeds in the common case; in the other case the hash comparison decides.
//!
//! The cached hash is **not** Lean's `Name.hash` (which mixes Lean's string hash). Lean's hash is
//! observable only through the iteration order of hash maps and of `Name.quickCmp`-ordered trees;
//! the parser only performs lookups in those (read from `Lean/Parser/Basic.lean` and
//! `Lean/Parser/Extension.lean`: `TokenMap.find?`, `PersistentHashMap.find?`/`contains`), so the
//! order is not ported. [`Name::quick_cmp`] is a total order with the same shape as Lean's, built
//! on this crate's hash.
//!
//! # Numeric components
//!
//! Lean's numeric components are arbitrary-precision naturals. This port stores a `u64`. Numeric
//! components come from private names (`_private.M.0.f`), macro scopes and name literals, and are
//! small; a numeral that does not fit is reported as [`NameError::NumeralTooLarge`] by the readers
//! instead of being truncated.
//!
//! # Text forms
//!
//! * [`Name`]'s `Display` is Lean's `Name.toString` (escaping with `«»` exactly as Lean; checked
//!   against real Lean in `tests/name_lean.rs`).
//! * [`Name::from_lean_string`] is Lean's `String.toName`, the reader Lean itself uses.
//! * [`Name::from_display`] is the inverse of `Display` used for the texts this crate reads back
//!   (canonical trees, dump records); see its documentation for the exact contract.
//!
//! The identifier character classes ([`is_id_first`], [`is_id_rest`], …) live here because
//! `Name.toString` is defined by them; the token reader uses the same functions.

mod chars;
mod ops;
mod text;

#[cfg(test)]
mod tests;

pub use chars::{
    is_greek, is_id_begin_escape, is_id_end_escape, is_id_first, is_id_rest, is_letter_like,
    is_numeric_subscript, is_sub_script_alnum, ID_BEGIN_ESCAPE, ID_END_ESCAPE,
};
pub use ops::{add_macro_scope, MacroScopesView};
pub use text::{escape_part, split_name_lit};

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// A Lean name (`Lean.Name`, `Init/Prelude.lean`). See the [module documentation](self).
#[derive(Clone, Default)]
pub struct Name(Option<Arc<NameCell>>);

/// One component of a name together with its prefix.
struct NameCell {
    prefix: Name,
    part: Part,
    /// Hash of the whole name (this crate's own hash, see the module documentation).
    hash: u64,
}

enum Part {
    Str(Box<str>),
    Num(u64),
}

/// A borrowed view of the outermost constructor of a [`Name`]; the way to pattern-match on names.
///
/// Mirrors the three constructors of `Lean.Name`: `anonymous`, `str pre s`, `num pre i`.
#[derive(Clone, Copy, Debug)]
pub enum NameView<'a> {
    /// `Name.anonymous`.
    Anonymous,
    /// `Name.str prefix s`.
    Str(&'a Name, &'a str),
    /// `Name.num prefix i`.
    Num(&'a Name, u64),
}

/// The last component of a name, without its prefix. Returned by [`Name::components`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameComponent<'a> {
    /// A string component.
    Str(&'a str),
    /// A numeric component.
    Num(u64),
}

/// Errors of the name readers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NameError {
    /// A numeric component does not fit into the `u64` this port stores (Lean stores a `Nat`).
    /// The payload is the text of the numeral.
    NumeralTooLarge(String),
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NameError::NumeralTooLarge(text) => {
                write!(
                    f,
                    "numeric name component `{text}` does not fit into 64 bits"
                )
            }
        }
    }
}

impl std::error::Error for NameError {}

/// Hash of the anonymous name (the value Lean uses as well: 1723).
const ANONYMOUS_HASH: u64 = 1723;

fn mix_hash(prefix: u64, part: u64) -> u64 {
    let mut h = prefix ^ part.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = h.rotate_left(27).wrapping_mul(0x94D0_49BB_1331_11EB);
    h ^ (h >> 31)
}

fn str_hash(s: &str) -> u64 {
    // FNV-1a over the bytes.
    let mut h: u64 = 0xCBF2_9CE4_8422_2325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

impl Name {
    /// The anonymous name (`Name.anonymous`), the root of every name.
    pub const fn anonymous() -> Name {
        Name(None)
    }

    /// `Name.str prefix s` (`Name.mkStr`): `prefix` extended by the string component `s`.
    pub fn mk_str(prefix: &Name, s: &str) -> Name {
        let hash = mix_hash(prefix.hash_value(), str_hash(s));
        Name(Some(Arc::new(NameCell {
            prefix: prefix.clone(),
            part: Part::Str(s.into()),
            hash,
        })))
    }

    /// `Name.num prefix i` (`Name.mkNum`): `prefix` extended by the numeric component `i`.
    pub fn mk_num(prefix: &Name, i: u64) -> Name {
        let hash = mix_hash(prefix.hash_value(), i ^ 0x5851_F42D_4C95_7F2D);
        Name(Some(Arc::new(NameCell {
            prefix: prefix.clone(),
            part: Part::Num(i),
            hash,
        })))
    }

    /// `Name.mkSimple s`: the name with the single string component `s`, **without** splitting at
    /// dots (`mk_simple("a.b")` is the name `«a.b»`).
    pub fn mk_simple(s: &str) -> Name {
        Name::mk_str(&Name::anonymous(), s)
    }

    /// The name whose string components are `parts`, root first (`Name.mkStr1` … `Name.mkStr8`).
    pub fn from_parts(parts: &[&str]) -> Name {
        parts
            .iter()
            .fold(Name::anonymous(), |acc, part| Name::mk_str(&acc, part))
    }

    /// The name obtained by cutting `text` at every `.`; every piece becomes a string component.
    ///
    /// This is a convenience for name constants written in Rust code (`Name::dotted("Lean.Parser.
    /// Term.app")`). It knows nothing about escaping or numerals: use [`Name::from_lean_string`]
    /// or [`Name::from_display`] for text that comes from Lean.
    pub fn dotted(text: &str) -> Name {
        text.split('.')
            .fold(Name::anonymous(), |acc, part| Name::mk_str(&acc, part))
    }

    /// The outermost constructor.
    pub fn view(&self) -> NameView<'_> {
        match &self.0 {
            None => NameView::Anonymous,
            Some(cell) => match &cell.part {
                Part::Str(s) => NameView::Str(&cell.prefix, s),
                Part::Num(i) => NameView::Num(&cell.prefix, *i),
            },
        }
    }

    /// The cached hash of the name. Equal names have equal hashes. This is not Lean's
    /// `Name.hash` (see the module documentation).
    pub fn hash_value(&self) -> u64 {
        match &self.0 {
            None => ANONYMOUS_HASH,
            Some(cell) => cell.hash,
        }
    }

    /// `true` when both names are the same cell (or both anonymous). A cheap sufficient test for
    /// equality.
    pub fn ptr_eq(&self, other: &Name) -> bool {
        match (&self.0, &other.0) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }

    /// `Name.isAnonymous`.
    pub fn is_anonymous(&self) -> bool {
        self.0.is_none()
    }

    /// `Name.isStr`: the last component is a string.
    pub fn is_str(&self) -> bool {
        matches!(self.view(), NameView::Str(..))
    }

    /// `Name.isNum`: the last component is a number.
    pub fn is_num(&self) -> bool {
        matches!(self.view(), NameView::Num(..))
    }

    /// `Name.isAtomic`: anonymous, or a single component.
    pub fn is_atomic(&self) -> bool {
        match self.view() {
            NameView::Anonymous => true,
            NameView::Str(p, _) | NameView::Num(p, _) => p.is_anonymous(),
        }
    }

    /// `Name.getPrefix`: the name without its last component (anonymous for the anonymous name).
    pub fn get_prefix(&self) -> Name {
        match self.view() {
            NameView::Anonymous => Name::anonymous(),
            NameView::Str(p, _) | NameView::Num(p, _) => p.clone(),
        }
    }

    /// The last component when it is a string. Lean code writes this as the pattern `.str _ s`
    /// (for example `isAntiquot`: `.str _ "antiquot"`).
    pub fn last_str(&self) -> Option<&str> {
        match self.view() {
            NameView::Str(_, s) => Some(s),
            _ => None,
        }
    }

    /// `Name.getRoot`: the first component as a name (anonymous for the anonymous name).
    pub fn get_root(&self) -> Name {
        let mut current = self;
        loop {
            match current.view() {
                NameView::Anonymous => return Name::anonymous(),
                NameView::Str(p, _) | NameView::Num(p, _) => {
                    if p.is_anonymous() {
                        return current.clone();
                    }
                    current = p;
                }
            }
        }
    }

    /// `Name.getNumParts`: the number of components.
    pub fn get_num_parts(&self) -> usize {
        let mut count = 0;
        let mut current = self;
        while let NameView::Str(p, _) | NameView::Num(p, _) = current.view() {
            count += 1;
            current = p;
        }
        count
    }

    /// The components from the root to the last one (the data of `Name.components`, which returns
    /// each component as a one-component name).
    pub fn components(&self) -> Vec<NameComponent<'_>> {
        let mut out = Vec::with_capacity(4);
        let mut current = self;
        loop {
            match current.view() {
                NameView::Anonymous => break,
                NameView::Str(p, s) => {
                    out.push(NameComponent::Str(s));
                    current = p;
                }
                NameView::Num(p, i) => {
                    out.push(NameComponent::Num(i));
                    current = p;
                }
            }
        }
        out.reverse();
        out
    }

    /// `prefix` extended by one component.
    pub fn mk_component(prefix: &Name, component: NameComponent<'_>) -> Name {
        match component {
            NameComponent::Str(s) => Name::mk_str(prefix, s),
            NameComponent::Num(i) => Name::mk_num(prefix, i),
        }
    }

    /// `Name.eqStr`: the name is exactly the single string component `s`.
    ///
    /// This is how the pseudo-kind of an atom is tested without building a name
    /// (`Syntax.getKind` of an atom is `Name.mkSimple val`).
    pub fn eq_str(&self, s: &str) -> bool {
        matches!(self.view(), NameView::Str(p, t) if p.is_anonymous() && t == s)
    }

    /// `Name.cmp`: Lean's structural order on names (`Lean/Data/Name.lean`). This is also the
    /// `Ord` instance. The anonymous name is smallest; two names with last components of the same
    /// sort compare their prefixes first and then the components (strings by code points, numbers
    /// by value); a name ending in a number is smaller than a name ending in a string **whatever
    /// their prefixes are**.
    pub fn cmp_lean(&self, other: &Name) -> Ordering {
        if self.ptr_eq(other) {
            return Ordering::Equal;
        }
        match (self.view(), other.view()) {
            (NameView::Anonymous, NameView::Anonymous) => Ordering::Equal,
            (NameView::Anonymous, _) => Ordering::Less,
            (_, NameView::Anonymous) => Ordering::Greater,
            (NameView::Num(p1, i1), NameView::Num(p2, i2)) => {
                p1.cmp_lean(p2).then_with(|| i1.cmp(&i2))
            }
            (NameView::Num(..), NameView::Str(..)) => Ordering::Less,
            (NameView::Str(..), NameView::Num(..)) => Ordering::Greater,
            (NameView::Str(p1, s1), NameView::Str(p2, s2)) => {
                p1.cmp_lean(p2).then_with(|| s1.cmp(s2))
            }
        }
    }

    /// The shape of `Name.quickCmp`: order by hash first, then by `Name.quickCmpAux` (last
    /// components first, then prefixes). A total order consistent with `==`, cheap for unequal
    /// names. Because the hash is this crate's own, the order differs from Lean's; see the module
    /// documentation for why that is not observable.
    pub fn quick_cmp(&self, other: &Name) -> Ordering {
        if self.ptr_eq(other) {
            return Ordering::Equal;
        }
        self.hash_value()
            .cmp(&other.hash_value())
            .then_with(|| self.quick_cmp_aux(other))
    }

    fn quick_cmp_aux(&self, other: &Name) -> Ordering {
        match (self.view(), other.view()) {
            (NameView::Anonymous, NameView::Anonymous) => Ordering::Equal,
            (NameView::Anonymous, _) => Ordering::Less,
            (_, NameView::Anonymous) => Ordering::Greater,
            (NameView::Num(p1, i1), NameView::Num(p2, i2)) => {
                i1.cmp(&i2).then_with(|| p1.quick_cmp_aux(p2))
            }
            (NameView::Num(..), NameView::Str(..)) => Ordering::Less,
            (NameView::Str(..), NameView::Num(..)) => Ordering::Greater,
            (NameView::Str(p1, s1), NameView::Str(p2, s2)) => {
                s1.cmp(s2).then_with(|| p1.quick_cmp_aux(p2))
            }
        }
    }

    fn structural_eq(&self, other: &Name) -> bool {
        let (mut a, mut b) = (self, other);
        loop {
            if a.ptr_eq(b) {
                return true;
            }
            match (a.view(), b.view()) {
                (NameView::Str(p1, s1), NameView::Str(p2, s2)) if s1 == s2 => {
                    a = p1;
                    b = p2;
                }
                (NameView::Num(p1, i1), NameView::Num(p2, i2)) if i1 == i2 => {
                    a = p1;
                    b = p2;
                }
                _ => return false,
            }
        }
    }
}

impl PartialEq for Name {
    /// `Name.beq`: structural equality (pointer and hash are tried first).
    fn eq(&self, other: &Name) -> bool {
        self.ptr_eq(other) || (self.hash_value() == other.hash_value() && self.structural_eq(other))
    }
}

impl Eq for Name {}

impl Hash for Name {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write_u64(self.hash_value());
    }
}

impl PartialOrd for Name {
    fn partial_cmp(&self, other: &Name) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Name {
    /// Lean's `Name.cmp`, see [`Name::cmp_lean`].
    fn cmp(&self, other: &Name) -> Ordering {
        self.cmp_lean(other)
    }
}

impl fmt::Display for Name {
    /// Lean's `Name.toString` with `escape := true`, see [`Name::to_string_with`].
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_string_with(true))
    }
}

impl fmt::Debug for Name {
    /// A backtick followed by the `Display` text, as Lean's `Repr Name` prints names without
    /// numeric components.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{self}")
    }
}

impl From<&str> for Name {
    /// [`Name::dotted`].
    fn from(text: &str) -> Name {
        Name::dotted(text)
    }
}
