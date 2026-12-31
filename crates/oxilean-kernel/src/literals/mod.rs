//! What the literals of the kernel stand on, and which declared operations the
//! kernel may compute on them.
//!
//! A literal and an operation on literals are rules of the kernel about
//! constants of the environment: `5` is a term of type `Nat` and the same as
//! `Nat.succ 4`, `"a"` is `String.ofList [Char.ofNat 97]`, and `Nat.add 2 3`
//! computes to `5` without a look at the definition of `Nat.add`. The rules
//! are true of the declarations Lean's library makes under these names and of
//! others only by accident, and an environment replayed from a file declares
//! whatever the file says. Lean's kernel takes the names on trust
//! (`src/kernel/type_checker.cpp`: `reduce_nat` compares the head of a term
//! with `*g_nat_add` and its companions, the type of a literal is the constant
//! `Nat` or `String`, unseen); a checker of files cannot. So this module
//! decides, from the declarations and before any rule is used, what holds in
//! an environment, and [`LiteralFacts`] is the only answer the kernel's rules
//! go by:
//!
//! * a literal has a type only where the declarations behind it are the right
//!   ones ([`LiteralFacts::check_natural_numbers`] and `check_strings`);
//!   anywhere else a literal is an error of the declaration that uses it;
//! * an operation is computed only where its declaration was PROVED to be the
//!   function the kernel computes ([`LiteralFacts::operation`]); anywhere else
//!   the constant is one like any other and reduces by its declaration.
//!
//! Names are compared by their components. The builtin environment, whose
//! names are one component each (`«Nat.add»`), is known by what built it and
//! never by how its names look when they are printed.
//!
//! # How an operation is recognised
//!
//! `Nat.add … Nat.shiftRight` are definitions, and Lean's versions define them
//! differently (`Nat.div` by well-founded recursion, by recursion on a fuel;
//! `Decidable` with two constructors, with one). A list of the forms seen so
//! far would have to be right about each and would end at the next version.
//! Instead the kernel holds a definition of its own of every operation, by
//! plain recursion (`laws.txt`), and proofs that the file's definition agrees
//! with it: `∀ x y, op x y = f x y`. The proofs are terms, checked by the
//! kernel's ordinary check against the file's own declarations and with no
//! operation on literals computed. If one checks, the file's theory proves
//! every equation the kernel's arithmetic uses, so computing adds nothing to
//! it. If none does, nothing is computed.
//!
//! What is trusted besides the kernel's check is that a function `f` of
//! `laws.txt` and the arithmetic of [`crate::bignat`] are the same function;
//! the text gives the reason beside each, and the tests compare them.
//!
//! # When
//!
//! Once for each declaration, at the moment it stands in the environment
//! ([`LiteralFacts::declared`]). Nothing that uses a rule can come earlier: the
//! declaration that defines an operation does not see it computed, and one
//! that uses a literal before `Nat` is declared is refused.

mod laws;
mod proofs;
pub(crate) mod shapes;
#[cfg(test)]
mod tests;

use crate::bignat::BigNat;
use crate::declaration::ConstantInfo;
use crate::{Expr, Level, Literal, Name, NameView, Node};
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::OnceLock;

/// The declarations of an environment, as this module reads them.
pub trait Declarations {
    /// The constant `name`, if it is declared: borrowed where the
    /// environment holds it, owned where it is made for this question.
    fn constant(&self, name: &Name) -> Option<Cow<'_, ConstantInfo>>;
}

/// An operation the kernel can compute on literals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LiteralOp {
    /// `Nat.succ`, the constructor.
    Succ,
    /// `Nat.add`.
    Add,
    /// `Nat.sub`, truncated at 0.
    Sub,
    /// `Nat.mul`.
    Mul,
    /// `Nat.div`, with `x / 0 = 0`.
    Div,
    /// `Nat.mod`, with `x % 0 = x`.
    Mod,
    /// `Nat.pow`.
    Pow,
    /// `Nat.gcd`.
    Gcd,
    /// `Nat.beq`.
    Beq,
    /// `Nat.ble`.
    Ble,
    /// `Nat.land`.
    Land,
    /// `Nat.lor`.
    Lor,
    /// `Nat.xor`.
    Xor,
    /// `Nat.shiftLeft`.
    ShiftLeft,
    /// `Nat.shiftRight`.
    ShiftRight,
    /// `Nat.pred`; computed in the builtin environment only.
    Pred,
    /// `Nat.blt`; computed in the builtin environment only.
    Blt,
    /// `Nat.log2`; computed in the builtin environment only.
    Log2,
    /// `String.length`; computed in the builtin environment only.
    StringLength,
    /// `String.append`; computed in the builtin environment only.
    StringAppend,
    /// `String.beq`; computed in the builtin environment only.
    StringBeq,
}

impl LiteralOp {
    /// The operations Lean's kernel computes, besides `Nat.succ`
    /// (`src/kernel/type_checker.cpp`, `reduce_nat`): those that are looked
    /// for in every environment.
    pub const OF_LEAN: [LiteralOp; 14] = [
        LiteralOp::Add,
        LiteralOp::Sub,
        LiteralOp::Mul,
        LiteralOp::Div,
        LiteralOp::Mod,
        LiteralOp::Pow,
        LiteralOp::Gcd,
        LiteralOp::Beq,
        LiteralOp::Ble,
        LiteralOp::Land,
        LiteralOp::Lor,
        LiteralOp::Xor,
        LiteralOp::ShiftLeft,
        LiteralOp::ShiftRight,
    ];

    /// The operations that only the builtin environment has, where they are
    /// declared without a definition and their rule is their meaning.
    const OF_THE_BUILTINS: [LiteralOp; 6] = [
        LiteralOp::Pred,
        LiteralOp::Blt,
        LiteralOp::Log2,
        LiteralOp::StringLength,
        LiteralOp::StringAppend,
        LiteralOp::StringBeq,
    ];

    /// The namespace and the last component of the operation's name.
    const fn parts(self) -> (&'static str, &'static str) {
        match self {
            LiteralOp::Succ => ("Nat", "succ"),
            LiteralOp::Add => ("Nat", "add"),
            LiteralOp::Sub => ("Nat", "sub"),
            LiteralOp::Mul => ("Nat", "mul"),
            LiteralOp::Div => ("Nat", "div"),
            LiteralOp::Mod => ("Nat", "mod"),
            LiteralOp::Pow => ("Nat", "pow"),
            LiteralOp::Gcd => ("Nat", "gcd"),
            LiteralOp::Beq => ("Nat", "beq"),
            LiteralOp::Ble => ("Nat", "ble"),
            LiteralOp::Land => ("Nat", "land"),
            LiteralOp::Lor => ("Nat", "lor"),
            LiteralOp::Xor => ("Nat", "xor"),
            LiteralOp::ShiftLeft => ("Nat", "shiftLeft"),
            LiteralOp::ShiftRight => ("Nat", "shiftRight"),
            LiteralOp::Pred => ("Nat", "pred"),
            LiteralOp::Blt => ("Nat", "blt"),
            LiteralOp::Log2 => ("Nat", "log2"),
            LiteralOp::StringLength => ("String", "length"),
            LiteralOp::StringAppend => ("String", "append"),
            LiteralOp::StringBeq => ("String", "beq"),
        }
    }

    /// The name of the operation in Lean's library, by components.
    #[must_use]
    pub fn name(self) -> Name {
        let (namespace, leaf) = self.parts();
        Name::str(namespace).append_str(leaf)
    }

    /// The operation written `text`, `"Nat.add"`: for the helpers that take
    /// an operation by its spelling. No constant is recognised by it.
    pub(crate) fn spelled(text: &str) -> Option<Self> {
        let parts = text.split_once('.')?;
        std::iter::once(LiteralOp::Succ)
            .chain(Self::OF_LEAN)
            .chain(Self::OF_THE_BUILTINS)
            .find(|op| op.parts() == parts)
    }

    /// How many arguments the operation takes. It is computed at exactly this
    /// number, so an operation applied to more keeps them all.
    #[must_use]
    pub const fn arity(self) -> usize {
        match self {
            LiteralOp::Succ | LiteralOp::Pred | LiteralOp::Log2 | LiteralOp::StringLength => 1,
            _ => 2,
        }
    }

    /// Whether the operation answers with a truth value.
    const fn is_test(self) -> bool {
        matches!(
            self,
            LiteralOp::Beq | LiteralOp::Ble | LiteralOp::Blt | LiteralOp::StringBeq
        )
    }

    /// The operation of Lean's kernel that `name` is, by its two components.
    fn of_lean(name: &Name) -> Option<Self> {
        let (namespace, leaf) = two_components(name)?;
        Self::OF_LEAN
            .into_iter()
            .find(|op| op.parts() == (namespace, leaf))
    }
}

/// `(a, b)` for the name of the two text components `a.b`.
fn two_components(name: &Name) -> Option<(&str, &str)> {
    let NameView::Str(parent, leaf) = name.view() else {
        return None;
    };
    let NameView::Str(root, namespace) = parent.view() else {
        return None;
    };
    root.is_anonymous().then_some((namespace, leaf))
}

/// Whether a declaration under `name` can change what a literal stands on.
fn is_behind_literals(name: &Name) -> bool {
    match two_components(name) {
        Some(parts) => matches!(
            parts,
            ("Nat", "zero" | "succ")
                | ("Bool", "false" | "true")
                | ("List", "nil" | "cons")
                | ("Char", "ofNat")
                | ("String", "ofList" | "mk")
        ),
        None => match name.view() {
            NameView::Str(parent, leaf) if parent.is_anonymous() => matches!(
                leaf,
                "Nat"
                    | "Bool"
                    | "List"
                    | "Char"
                    | "String"
                    // The builtin environment's; anywhere else they only cost
                    // a look.
                    | "Nat.zero"
                    | "Nat.succ"
                    | "Bool.false"
                    | "Bool.true"
                    | "List.nil"
                    | "List.cons"
                    | "Char.ofNat"
                    | "String.mk"
            ),
            _ => false,
        },
    }
}

/// Whether [`LiteralFacts::declared`] needs to be told of a constant of this
/// name. Any other name changes no fact.
#[must_use]
pub fn concerns(name: &Name) -> bool {
    is_behind_literals(name) || LiteralOp::of_lean(name).is_some()
}

/// The declarations a literal stands on in Lean's library, whatever an
/// environment has under these names; the constructors come with their types.
/// The function a string is written out with is `String.ofList` here, that
/// of Lean since the end of 2025; before it was `String.mk`.
///
/// For a caller that must know what a term depends on without a judged
/// environment (a replay that keeps the names of failed declarations).
#[must_use]
pub fn names_behind(literal: &Literal) -> &'static [Name] {
    static NUMBER: OnceLock<[Name; 1]> = OnceLock::new();
    static STRING: OnceLock<[Name; 6]> = OnceLock::new();
    match literal {
        Literal::Nat(_) => NUMBER.get_or_init(|| [Name::str("Nat")]),
        Literal::Str(_) => STRING.get_or_init(|| {
            [
                Name::str("Nat"),
                Name::str("List"),
                Name::str("Char"),
                Name::str("Char").append_str("ofNat"),
                Name::str("String"),
                Name::str("String").append_str("ofList"),
            ]
        }),
    }
}

impl Declarations for HashMap<Name, ConstantInfo> {
    fn constant(&self, name: &Name) -> Option<Cow<'_, ConstantInfo>> {
        self.get(name).map(Cow::Borrowed)
    }
}

/// How the names of an environment are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Spelling {
    /// By components, `Nat` ++ `add`: every environment but the builtin one.
    #[default]
    Components,
    /// As one component with a dot in it, `«Nat.add»`: the environment
    /// [`crate::builtin::init_builtin_env`] makes.
    OneComponent,
}

impl Spelling {
    fn name(self, namespace: &str, leaf: &str) -> Name {
        match self {
            Spelling::Components => Name::str(namespace).append_str(leaf),
            Spelling::OneComponent => Name::str(format!("{namespace}.{leaf}")),
        }
    }
}

/// The natural numbers of an environment: `inductive Nat | zero | succ (n : Nat)`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NaturalNumbers {
    /// The type.
    pub(crate) ty: Name,
    /// The constructor of `0`.
    pub(crate) zero: Name,
    /// The constructor of `n + 1`.
    pub(crate) succ: Name,
}

/// The truth values of an environment: `inductive Bool | false | true`.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TruthValues {
    pub(crate) no: Name,
    pub(crate) yes: Name,
}

/// What a string literal of an environment is written out with.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Strings {
    /// `String`.
    pub(crate) ty: Name,
    /// `List`, `List.nil`, `List.cons`.
    pub(crate) list: Name,
    pub(crate) nil: Name,
    pub(crate) cons: Name,
    /// `Char`.
    pub(crate) char: Name,
    /// `Char.ofNat : Nat → Char`.
    pub(crate) char_of_nat: Name,
    /// The function `List Char → String` a literal is an application of:
    /// `String.mk` where it is the constructor of `String` (Lean until its
    /// strings became byte arrays), else `String.ofList`, or `String.mk` where
    /// that is not declared (the versions between).
    pub(crate) make: Name,
    /// The strings are the kernel's opaque ones
    /// ([`crate::builtin::add_opaque_strings`]): a literal has its type and is
    /// not written out.
    pub(crate) is_opaque: bool,
}

impl Strings {
    /// Every constant a string is written out with, besides those of the
    /// numbers.
    fn constants(&self) -> [&Name; 7] {
        [
            &self.ty,
            &self.list,
            &self.nil,
            &self.cons,
            &self.char,
            &self.char_of_nat,
            &self.make,
        ]
    }

    fn constant(name: &Name) -> Expr {
        Expr::Const(name.clone(), Vec::new())
    }

    /// `f : List.{0} Char`, for the list functions.
    fn of_chars(&self, f: &Name) -> Expr {
        Expr::App(
            Node::new(Expr::Const(f.clone(), vec![Level::zero()])),
            Node::new(Self::constant(&self.char)),
        )
    }

    /// `List Char`.
    pub(crate) fn chars(&self) -> Expr {
        self.of_chars(&self.list)
    }

    /// The empty list of characters.
    pub(crate) fn no_chars(&self) -> Expr {
        self.of_chars(&self.nil)
    }

    /// `Char.ofNat code :: rest`.
    pub(crate) fn char_and(&self, code: Expr, rest: Expr) -> Expr {
        let ch = Expr::App(
            Node::new(Self::constant(&self.char_of_nat)),
            Node::new(code),
        );
        self.cons_of(ch, rest)
    }

    fn cons_of(&self, ch: Expr, rest: Expr) -> Expr {
        Expr::App(
            Node::new(Expr::App(
                Node::new(self.of_chars(&self.cons)),
                Node::new(ch),
            )),
            Node::new(rest),
        )
    }

    /// The character `c`: `Char.ofNat` of its code, a literal number.
    pub(crate) fn character(&self, c: char) -> Expr {
        Expr::App(
            Node::new(Self::constant(&self.char_of_nat)),
            Node::new(Expr::Lit(Literal::nat(u64::from(u32::from(c))))),
        )
    }

    /// The string of a list of characters.
    pub(crate) fn string_of(&self, chars: Expr) -> Expr {
        Expr::App(Node::new(Self::constant(&self.make)), Node::new(chars))
    }

    /// What the literal `s` stands for: `String.ofList [Char.ofNat 97, …]`,
    /// Lean's `string_lit_to_constructor` (`src/kernel/inductive.cpp:1358`).
    pub(crate) fn expand(&self, s: &str) -> Expr {
        let chars = s.chars().rev().fold(self.no_chars(), |rest, c| {
            self.cons_of(self.character(c), rest)
        });
        self.string_of(chars)
    }
}

/// A declaration under the name of an operation that is not computed.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Unrecognised {
    /// The operation whose name it bears.
    pub operation: LiteralOp,
    /// Why it is not taken for it.
    pub reason: String,
}

/// What literals and the operations on them stand on in one environment.
///
/// A value of this type is made by looking at declarations
/// ([`LiteralFacts::judge`], [`LiteralFacts::declared`]) or says nothing
/// ([`LiteralFacts::none`]): there is no way to state a fact from outside. The
/// kernel states what it has declared itself: the builtin environment and its
/// opaque strings ([`crate::builtin`]). An
/// environment that implements the kernel's lookup keeps one beside its
/// constants and tells it of every constant it adds.
#[derive(Clone, Debug)]
pub struct LiteralFacts {
    spelling: Spelling,
    natural_numbers: Result<NaturalNumbers, String>,
    truth_values: Result<TruthValues, String>,
    strings: Result<Strings, String>,
    /// The operations that are computed, by the name they are declared under.
    operations: Vec<(Name, LiteralOp)>,
    unrecognised: Vec<Unrecognised>,
}

impl Default for LiteralFacts {
    /// Nothing holds.
    fn default() -> Self {
        Self::NOTHING
    }
}

impl LiteralFacts {
    /// Nothing holds: the facts of an environment without constants.
    const NOTHING: Self = Self {
        spelling: Spelling::Components,
        natural_numbers: Err(String::new()),
        truth_values: Err(String::new()),
        strings: Err(String::new()),
        operations: Vec::new(),
        unrecognised: Vec::new(),
    };

    /// Nothing holds: no literal has a type, no operation is computed. What an
    /// environment answers that has not looked at its declarations.
    #[must_use]
    pub fn none() -> &'static Self {
        static NONE: LiteralFacts = LiteralFacts::NOTHING;
        &NONE
    }

    /// The facts of the environment `from`, from all its declarations at
    /// once: for one that did not come about declaration by declaration.
    #[must_use]
    pub fn judge(from: &dyn Declarations) -> Self {
        let mut facts = Self::NOTHING;
        facts.judge_types(from);
        if let Ok(strings) = &facts.strings {
            // What a literal is written out with depends on the order of the
            // declarations where both functions stand, and the order is not
            // known here: so it must not matter.
            let mk = facts.spelling.name("String", "mk");
            if strings.make != mk && from.constant(&mk).is_some() {
                if let Err(reason) = proofs::same_strings(strings, &mk, from, facts.types()) {
                    facts.strings = Err(reason);
                }
            }
        }
        facts.judge_operations(from);
        facts
    }

    /// The facts of the environment that [`crate::builtin::init_builtin_env`]
    /// has just filled. Its names have one component each, and its operations
    /// are declared without a definition: what the kernel computes for them is
    /// all they mean. That is known here because the builder says so, and it
    /// holds for the constants that stand now; one that is added later under
    /// such a name is not recognised.
    pub(crate) fn of_the_builtins(from: &dyn Declarations) -> Self {
        let mut facts = Self {
            spelling: Spelling::OneComponent,
            ..Self::NOTHING
        };
        facts.judge_types(from);
        for op in LiteralOp::OF_LEAN
            .into_iter()
            .chain(LiteralOp::OF_THE_BUILTINS)
        {
            let (namespace, leaf) = op.parts();
            let name = facts.spelling.name(namespace, leaf);
            let stands = matches!(
                from.constant(&name).as_deref(),
                Some(ConstantInfo::Axiom(av)) if !av.is_unsafe
            );
            if stands && facts.can_hold(op) {
                facts.operations.push((name, op));
            }
        }
        facts
    }

    /// Take note that the kernel has just declared its opaque strings here
    /// ([`crate::builtin::add_opaque_strings`]). The types a string literal
    /// stands on have been judged like those of any declaration; what is
    /// added is that a literal is not written out, and that `String.length`
    /// and `String.append`, which have no definition, are computed.
    ///
    /// # Errors
    /// Why a string literal has no type here. Nothing has changed then.
    pub(crate) fn note_opaque_strings(&mut self) -> Result<(), String> {
        self.check_natural_numbers()?;
        self.check_strings()?;
        let mk = self.spelling.name("String", "mk");
        match &mut self.strings {
            Ok(strings) if strings.make == mk => strings.is_opaque = true,
            _ => return Err(format!("a string is not written out with `{mk}` here")),
        }
        for op in [LiteralOp::StringLength, LiteralOp::StringAppend] {
            let (namespace, leaf) = op.parts();
            self.operations
                .push((self.spelling.name(namespace, leaf), op));
        }
        Ok(())
    }

    /// Whether these are the facts of the builtin environment.
    pub(crate) fn is_of_the_builtins(&self) -> bool {
        self.spelling == Spelling::OneComponent
    }

    /// Take note of constants that have just been added to the environment
    /// `from`. All of them stand in it already.
    pub fn declared<'n>(
        &mut self,
        names: impl IntoIterator<Item = &'n Name>,
        from: &dyn Declarations,
    ) {
        let mut behind = false;
        let mut operations = Vec::new();
        for name in names {
            behind = behind || is_behind_literals(name);
            operations.extend(LiteralOp::of_lean(name));
        }
        if behind {
            let before = (self.natural_numbers.is_ok(), self.truth_values.is_ok());
            self.judge_types(from);
            if before != (self.natural_numbers.is_ok(), self.truth_values.is_ok()) {
                // Operations that were declared first: possible in an
                // environment that is put together without checks.
                self.judge_operations(from);
                return;
            }
        }
        for op in operations {
            self.judge_operation(op, from);
        }
    }

    /// Take note of constants that have just been removed from the
    /// environment `from`. A fact about a removed constant is gone; if one is
    /// declared again under the same name it is judged for what it is then.
    pub(crate) fn withdrawn(&mut self, names: &[Name], from: &dyn Declarations) {
        self.operations.retain(|(name, _)| !names.contains(name));
        self.unrecognised
            .retain(|u| !names.contains(&u.operation.name()));
        if names.iter().any(is_behind_literals) {
            self.forget_types(names);
            self.judge_types(from);
            let operations = std::mem::take(&mut self.operations);
            self.operations = operations
                .into_iter()
                .filter(|(_, op)| self.can_hold(*op))
                .collect();
        }
    }

    /// Whether the types `op` is about are what they are taken for.
    fn can_hold(&self, op: LiteralOp) -> bool {
        self.natural_numbers.is_ok()
            && (!op.is_test() || self.truth_values.is_ok())
            && (op.parts().0 != "String" || self.strings.is_ok())
    }

    /// Forget what stands on one of `names`.
    fn forget_types(&mut self, names: &[Name]) {
        let gone = |name: &Name| names.contains(name);
        let numbers = &self.natural_numbers;
        if matches!(numbers, Ok(n) if [&n.ty, &n.zero, &n.succ].into_iter().any(gone)) {
            self.natural_numbers = Err(String::new());
            self.strings = Err(String::new());
        }
        let bool_type = Name::str("Bool");
        let truth = &self.truth_values;
        if matches!(truth, Ok(t) if [&bool_type, &t.no, &t.yes].into_iter().any(gone)) {
            self.truth_values = Err(String::new());
        }
        if matches!(&self.strings, Ok(s) if s.constants().into_iter().any(gone)) {
            self.strings = Err(String::new());
        }
    }

    /// Judge the types that are not known yet. A fact that holds is never
    /// looked at again while its constants stand: what a literal means must
    /// not change under the declarations that were checked with it. (A
    /// `String.ofList` declared after `String.mk` could change it.)
    fn judge_types(&mut self, from: &dyn Declarations) {
        if self.natural_numbers.is_err() {
            self.natural_numbers = shapes::natural_numbers(self.spelling, from);
        }
        if self.truth_values.is_err() {
            self.truth_values = shapes::truth_values(self.spelling, from);
        }
        if self.strings.is_err() {
            self.strings = match &self.natural_numbers {
                Ok(_) => shapes::strings(self.spelling, from).and_then(|parts| {
                    proofs::strings_have_their_type(&parts, from)?;
                    Ok(parts)
                }),
                Err(reason) => Err(reason.clone()),
            };
        }
        self.operations.retain(|(_, op)| *op != LiteralOp::Succ);
        if let Ok(numbers) = &self.natural_numbers {
            self.operations
                .insert(0, (numbers.succ.clone(), LiteralOp::Succ));
        }
    }

    fn judge_operations(&mut self, from: &dyn Declarations) {
        for op in LiteralOp::OF_LEAN {
            self.judge_operation(op, from);
        }
    }

    /// Judge the declaration under the name of `op`, if there is one.
    fn judge_operation(&mut self, op: LiteralOp, from: &dyn Declarations) {
        let name = op.name();
        self.unrecognised.retain(|u| u.operation != op);
        self.operations.retain(|(known, _)| *known != name);
        let Some(ci) = from.constant(&name) else {
            return;
        };
        match self.recognise(op, &ci, from) {
            Ok(()) => self.operations.push((name, op)),
            Err(reason) => self.unrecognised.push(Unrecognised {
                operation: op,
                reason,
            }),
        }
    }

    /// Whether the declaration `ci` is the operation `op`, or why not.
    fn recognise(
        &self,
        op: LiteralOp,
        ci: &ConstantInfo,
        from: &dyn Declarations,
    ) -> Result<(), String> {
        if let Err(reason) = &self.natural_numbers {
            return Err(missing("Nat", reason));
        }
        match &self.truth_values {
            Err(reason) if op.is_test() => return Err(missing("Bool", reason)),
            _ => {}
        }
        if self.spelling != Spelling::Components {
            return Err("`Nat` is the builtin environment's".to_string());
        }
        shapes::operation(ci, op.is_test())?;
        proofs::agrees(op, from, self.types())
    }

    /// The facts under which a proof is checked: numbers and truth values are
    /// what they are here, and no operation is computed but `Nat.succ`.
    fn types(&self) -> Self {
        Self {
            natural_numbers: self.natural_numbers.clone(),
            truth_values: self.truth_values.clone(),
            operations: self
                .operations
                .iter()
                .filter(|(_, op)| *op == LiteralOp::Succ)
                .cloned()
                .collect(),
            ..Self::NOTHING
        }
    }

    /// The operation that is computed under `name`, if any.
    #[must_use]
    pub fn operation(&self, name: &Name) -> Option<LiteralOp> {
        self.operations
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, op)| *op)
    }

    /// The operations that are computed, `Nat.succ` among them, with the
    /// names they are declared under.
    pub fn operations(&self) -> impl Iterator<Item = (&Name, LiteralOp)> {
        self.operations.iter().map(|(name, op)| (name, *op))
    }

    /// The declarations that bear the name of an operation of Lean's kernel
    /// and are not computed, each with the reason. A file whose operations
    /// are all in order has none. A constant here is reduced by its own
    /// declaration: slower on large numbers, and never wrong.
    #[must_use]
    pub fn unrecognised(&self) -> &[Unrecognised] {
        &self.unrecognised
    }

    /// Whether a literal natural number has a type here.
    ///
    /// # Errors
    /// Why it has none.
    pub fn check_natural_numbers(&self) -> Result<(), String> {
        self.natural_numbers().map(|_| ())
    }

    /// Whether a string literal has a type here.
    ///
    /// # Errors
    /// Why it has none.
    pub fn check_strings(&self) -> Result<(), String> {
        self.strings().map(|_| ())
    }

    /// The natural numbers, or why a literal has no type.
    fn natural_numbers(&self) -> Result<&NaturalNumbers, String> {
        self.natural_numbers.as_ref().map_err(|e| {
            format!(
                "a literal natural number has no type here: {}",
                missing("Nat", e)
            )
        })
    }

    /// The strings, or why a literal has no type.
    fn strings(&self) -> Result<&Strings, String> {
        self.strings.as_ref().map_err(|e| {
            format!(
                "a string literal has no type here: {}",
                missing("String", e)
            )
        })
    }

    /// What a string literal is written out with, where it has a type and is
    /// written out at all: an opaque string is not.
    pub(crate) fn string_parts(&self) -> Option<&Strings> {
        self.strings.as_ref().ok().filter(|s| !s.is_opaque)
    }

    /// Whether `name` is the type of the literal numbers.
    pub(crate) fn is_nat(&self, name: &Name) -> bool {
        matches!(&self.natural_numbers, Ok(numbers) if numbers.ty == *name)
    }

    /// Whether `name` is the constructor of `0`.
    pub(crate) fn is_zero(&self, name: &Name) -> bool {
        matches!(&self.natural_numbers, Ok(numbers) if numbers.zero == *name)
    }

    /// Whether `name` is the constructor of `n + 1`.
    pub(crate) fn is_succ(&self, name: &Name) -> bool {
        matches!(&self.natural_numbers, Ok(numbers) if numbers.succ == *name)
    }

    /// The truth value `b`, where `Bool` is what it is taken for.
    pub(crate) fn truth_value(&self, b: bool) -> Option<Expr> {
        let values = self.truth_values.as_ref().ok()?;
        let name = if b { &values.yes } else { &values.no };
        Some(Expr::Const(name.clone(), Vec::new()))
    }

    /// The type of the literal `literal`: Lean's `lit_type`
    /// (`src/kernel/expr.cpp`), the constant `Nat` or `String`, where that
    /// constant is what a literal takes it for.
    ///
    /// # Errors
    /// Why the literal has no type here.
    pub(crate) fn type_of(&self, literal: &Literal) -> Result<Expr, String> {
        let name = match literal {
            Literal::Nat(_) => &self.natural_numbers()?.ty,
            Literal::Str(_) => &self.strings()?.ty,
        };
        Ok(Expr::Const(name.clone(), Vec::new()))
    }

    /// The literal `n` as a constructor applied to its fields: Lean's
    /// `nat_lit_to_constructor` (`src/kernel/inductive.cpp:1349`).
    pub(crate) fn as_constructor(&self, n: &BigNat) -> Option<Expr> {
        let numbers = self.natural_numbers.as_ref().ok()?;
        if n.is_zero() {
            return Some(Expr::Const(numbers.zero.clone(), Vec::new()));
        }
        Some(Expr::App(
            Node::new(Expr::Const(numbers.succ.clone(), Vec::new())),
            Node::new(Expr::Lit(Literal::Nat(n.pred()))),
        ))
    }

    /// The names of the constants the literal `literal` stands on here: what
    /// a term that contains it depends on, beside the constants it names.
    /// Empty where the literal has no type.
    #[must_use]
    pub fn constants_behind(&self, literal: &Literal) -> Vec<Name> {
        let mut names = Vec::new();
        if let Ok(numbers) = &self.natural_numbers {
            names.push(numbers.ty.clone());
            if let (Literal::Str(_), Ok(strings)) = (literal, &self.strings) {
                names.extend(strings.constants().map(Name::clone));
            }
        }
        names
    }
}

/// The reason of a missing type; an empty one is that it is not declared.
pub(crate) fn missing(ty: &str, reason: &str) -> String {
    if reason.is_empty() {
        format!("`{ty}` is not declared")
    } else {
        reason.to_string()
    }
}
