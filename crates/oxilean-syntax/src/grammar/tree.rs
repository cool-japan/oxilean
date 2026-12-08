//! The two kinds of trees of the grammar dump: parser descriptions ("c" trees) and walked
//! expressions ("t" trees), and the dumped form of first tokens.
//!
//! This file is part of the **specification of dump format v2** (see [`crate::grammar`]). Every
//! node is a JSON object; the field `c` (description trees) or `t` (expression trees) says which
//! node it is. Fields that are absent and fields that are `null` mean the same.

use crate::name::Name;
use crate::parser::{FirstTokens, Prec};
use crate::token::Token;
use serde::{Deserialize, Serialize};

fn is_false(value: &bool) -> bool {
    !*value
}

/// A parser description: the image of a value of Lean's `ParserDescr` (the data `syntax`,
/// `notation`, `macro`, `elab`, … declarations compile to), plus the reference node `ref`.
///
/// How a description becomes a parser is `compileParserDescrCore`
/// (`Lean/Parser/Extension.lean`); the mapping is given with each node and is the contract of
/// [`crate::grammar::GrammarCompiler::compile_descr`].
///
/// ```
/// use oxilean_syntax::grammar::DescrTree;
/// // `syntax:70 term:70 " | " term:71 : term` (a trailing parser)
/// let json = r#"{"c":"trailingNode","kind":"VeroffAlgebra.«term_|_»","prec":70,"lhsPrec":70,
///   "p":{"c":"binary","alias":"andthen","p":{"c":"symbol","val":" | "},
///        "q":{"c":"cat","cat":"term","prec":71}}}"#;
/// let tree: DescrTree = serde_json::from_str(json).expect("a description tree");
/// assert!(matches!(tree, DescrTree::TrailingNode { prec: 70, lhs_prec: 70, .. }));
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "c")]
pub enum DescrTree {
    /// `ParserDescr.const alias`: the 0-ary alias `alias` (`ident`, `num`, `ppSpace`, …), looked
    /// up in the alias table.
    #[serde(rename = "const")]
    Const {
        /// The alias name.
        alias: Name,
    },
    /// `ParserDescr.unary alias p`: the 1-ary alias applied to `p` (`many`, `optional`, `group`,
    /// `atomic`, `ppIndent`, …).
    #[serde(rename = "unary")]
    Unary {
        /// The alias name.
        alias: Name,
        /// The argument.
        p: Box<DescrTree>,
    },
    /// `ParserDescr.binary alias p q`: the 2-ary alias applied to `p` and `q` (`andthen` is
    /// sequence, `orelse` is `<|>`).
    #[serde(rename = "binary")]
    Binary {
        /// The alias name.
        alias: Name,
        /// The first argument.
        p: Box<DescrTree>,
        /// The second argument.
        q: Box<DescrTree>,
    },
    /// `ParserDescr.node kind prec p`: compiles to `leadingNode kind prec p`.
    #[serde(rename = "node")]
    Node {
        /// The node kind.
        kind: Name,
        /// The precedence of the node.
        prec: Prec,
        /// The body.
        p: Box<DescrTree>,
    },
    /// `ParserDescr.trailingNode kind prec lhsPrec p`: compiles to
    /// `trailingNode kind prec lhsPrec p`; `p` parses what follows the left operand.
    #[serde(rename = "trailingNode")]
    TrailingNode {
        /// The node kind.
        kind: Name,
        /// The precedence of the node.
        prec: Prec,
        /// The minimal precedence of the left operand.
        #[serde(rename = "lhsPrec")]
        lhs_prec: Prec,
        /// The body.
        p: Box<DescrTree>,
    },
    /// `ParserDescr.symbol val`: compiles to `symbol val`; a reserved token (it enters the token
    /// table, without surrounding blanks).
    #[serde(rename = "symbol")]
    Symbol {
        /// The text as written, blanks included (they matter for pretty-printing only).
        val: String,
    },
    /// `ParserDescr.nonReservedSymbol val includeIdent`: compiles to
    /// `nonReservedSymbol val includeIdent`; an atom that does not enter the token table.
    #[serde(rename = "nonReservedSymbol")]
    NonReservedSymbol {
        /// The text.
        val: String,
        /// Whether `ident` is added to the first tokens.
        #[serde(rename = "includeIdent")]
        include_ident: bool,
    },
    /// `ParserDescr.unicodeSymbol val ascii preserveForPP`: compiles to
    /// `unicodeSymbol val ascii preserveForPP`; a token with an ASCII alternative.
    #[serde(rename = "unicodeSymbol")]
    UnicodeSymbol {
        /// The Unicode text.
        val: String,
        /// The ASCII text.
        ascii: String,
        /// Pretty-printing flag (no effect on parsing).
        #[serde(rename = "preserveForPP")]
        preserve_for_pp: bool,
    },
    /// `ParserDescr.cat cat prec`: compiles to `categoryParser cat prec` (`term:51`). The
    /// category must exist when the description is compiled; the reference is by name and is
    /// resolved again at every call.
    #[serde(rename = "cat")]
    Cat {
        /// The category.
        cat: Name,
        /// The precedence of the call.
        prec: Prec,
    },
    /// `ParserDescr.parser decl`: the parser constant `decl`, evaluated
    /// (`mkParserOfConstantAux`). `decl` may be a `parser` record instead of a `def` record (in
    /// core v2: `Lean.Parser.Term.ident`, `str`, `num`, which are registered in `term`).
    #[serde(rename = "parser")]
    Parser {
        /// The constant.
        decl: Name,
    },
    /// `ParserDescr.nodeWithAntiquot name kind p`: compiles to
    /// `withCache kind (nodeWithAntiquot name kind p (anonymous := true))`.
    #[serde(rename = "nodeWithAntiquot")]
    NodeWithAntiquot {
        /// The name used in antiquotations (`$x:name`).
        name: String,
        /// The node kind.
        kind: Name,
        /// The body.
        p: Box<DescrTree>,
    },
    /// `ParserDescr.sepBy p sep psep allowTrailingSep`: compiles to
    /// `sepBy p sep psep allowTrailingSep`.
    #[serde(rename = "sepBy")]
    SepBy {
        /// The element parser.
        p: Box<DescrTree>,
        /// The text of the separator.
        sep: String,
        /// The separator parser.
        psep: Box<DescrTree>,
        /// Whether a separator may follow the last element.
        #[serde(rename = "allowTrailingSep")]
        allow_trailing_sep: bool,
    },
    /// `ParserDescr.sepBy1 …`: as `sepBy`, at least one element.
    #[serde(rename = "sepBy1")]
    SepBy1 {
        /// The element parser.
        p: Box<DescrTree>,
        /// The text of the separator.
        sep: String,
        /// The separator parser.
        psep: Box<DescrTree>,
        /// Whether a separator may follow the last element.
        #[serde(rename = "allowTrailingSep")]
        allow_trailing_sep: bool,
    },
    /// Not a constructor of `ParserDescr`: a reference to another description constant (a
    /// `syntax … := …` abbreviation). The dump keeps the reference instead of inlining the
    /// value; the tree of `decl` is its `def` record (or, in three known cases, its `parser`
    /// record).
    #[serde(rename = "ref")]
    Ref {
        /// The referenced constant.
        decl: Name,
    },
}

/// A walked expression: the definition of a builtin parser or of a combinator, as the dump tool
/// read it from the Lean expression (instance wrappers and coercions unfolded until a
/// parser-typed constant is reached, as `Lean.ParserCompiler` does).
///
/// Nodes fall into three groups: applications of named things (`prim`, `call`, `ref`, `opaque`),
/// structure (`param`, `apply`, `lam`, `var`, `if`) and data. The data nodes marked **v2** do
/// not occur in v1 files; the node `expr` occurs in v1 files only.
///
/// ```
/// use oxilean_syntax::grammar::ExprTree;
/// // `checkPrec maxPrec >> ident`
/// let json = r#"{"t":"prim","name":"Lean.Parser.andthen","args":[
///   {"t":"prim","name":"Lean.Parser.checkPrec","args":[{"t":"nat","v":1024,"sym":"Lean.Parser.maxPrec"}]},
///   {"t":"ref","name":"Lean.Parser.ident"}]}"#;
/// let tree: ExprTree = serde_json::from_str(json).expect("an expression tree");
/// assert!(matches!(&tree, ExprTree::Prim { args, .. } if args.len() == 2));
///
/// // v2: the kind of an antiquotation, `(kind ++ if isPseudoKind then `pseudo else .anonymous) ++ `antiquot`
/// let json = r#"{"t":"nameAppend","args":[{"t":"param","i":1,"name":"kind"},
///   {"t":"if","on":{"t":"param","i":3,"name":"isPseudoKind"},
///    "then":{"t":"name","v":"pseudo"},"else":{"t":"name","v":"[anonymous]"}},
///   {"t":"name","v":"antiquot"}]}"#;
/// let tree: ExprTree = serde_json::from_str(json).expect("a name expression");
/// assert!(matches!(&tree, ExprTree::NameAppend { args } if args.len() == 3));
/// ```
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum ExprTree {
    /// A primitive combinator applied to arguments. Primitives are the constants that build a
    /// parser from an information and a function directly; there is no tree below them, each is
    /// native code ([`crate::native`], [`crate::engine`]). The list is `primitives.tsv`.
    #[serde(rename = "prim")]
    Prim {
        /// The primitive.
        name: Name,
        /// The arguments, in the order of the Lean parameters (proofs omitted, see `expr`).
        args: Vec<ExprTree>,
        /// The constant is applied to fewer arguments than it has parameters.
        #[serde(default, skip_serializing_if = "is_false")]
        partial: bool,
        /// With `partial`: the number of parameters of the constant.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arity: Option<u32>,
    },
    /// A combinator definition with parameters, applied; its body is the `def` record of `name`.
    #[serde(rename = "call")]
    Call {
        /// The definition.
        name: Name,
        /// The arguments.
        args: Vec<ExprTree>,
        /// As for `prim`.
        #[serde(default, skip_serializing_if = "is_false")]
        partial: bool,
        /// As for `prim`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arity: Option<u32>,
    },
    /// A definition without parameters; its tree is the `def` record of `name` (in three known
    /// cases a `parser` record).
    #[serde(rename = "ref")]
    Ref {
        /// The definition.
        name: Name,
    },
    /// A parser written by hand against parser functions (`opaque.tsv`), applied; not walked.
    /// Like a primitive it is native code, but outside the fixed list of primitives.
    #[serde(rename = "opaque")]
    Opaque {
        /// The constant.
        name: Name,
        /// The arguments.
        args: Vec<ExprTree>,
        /// As for `prim` (an alias value can be a hand-written parser applied to no argument).
        #[serde(default, skip_serializing_if = "is_false")]
        partial: bool,
        /// As for `prim`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        arity: Option<u32>,
    },
    /// A parameter of the definition being described: the `i`-th entry of its `params`.
    #[serde(rename = "param")]
    Param {
        /// Index into `params`.
        i: u32,
        /// The parameter's name (informative).
        name: String,
    },
    /// A parameter of function type applied to arguments.
    #[serde(rename = "apply")]
    Apply {
        /// The function.
        #[serde(rename = "fn")]
        func: Box<ExprTree>,
        /// The arguments.
        args: Vec<ExprTree>,
    },
    /// A lambda in parser position.
    #[serde(rename = "lam")]
    Lam {
        /// The bound variables (Lean's internal names).
        vars: Vec<String>,
        /// The body.
        body: Box<ExprTree>,
    },
    /// A variable bound by an enclosing `lam`.
    #[serde(rename = "var")]
    Var {
        /// The variable.
        name: String,
    },
    /// A conditional whose condition depends on a parameter (conditions that reduce are reduced
    /// by the dump tool, and only the taken branch is kept).
    ///
    /// **v2**: `on` is the condition as a tree of type `Bool` (a `param` in all known cases); the
    /// node means `if on = true then … else …`. `cond` (pretty-printed text) is informative.
    /// A v1 file has no `on`; its condition is always `<parameter> = true` with that parameter
    /// as the single element of `uses`, and a reader takes `uses[0]` for `on`.
    #[serde(rename = "if")]
    If {
        /// The condition (v2).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        on: Option<Box<ExprTree>>,
        /// The condition as Lean prints it (informative; the only form in v1).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cond: Option<String>,
        /// The parameters the condition mentions.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        uses: Vec<ExprTree>,
        /// The branch taken when the condition is true.
        then: Box<ExprTree>,
        /// The branch taken when it is false.
        #[serde(rename = "else")]
        otherwise: Box<ExprTree>,
    },
    /// A string literal.
    #[serde(rename = "str")]
    Str {
        /// The value.
        v: String,
        /// The constant the value came from, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sym: Option<Name>,
    },
    /// A natural number literal (`1024` with `sym` `Lean.Parser.maxPrec`).
    #[serde(rename = "nat")]
    Nat {
        /// The value.
        v: u64,
        /// The constant the value came from, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sym: Option<Name>,
    },
    /// A name literal.
    #[serde(rename = "name")]
    Name {
        /// The value.
        v: Name,
        /// The constant the value came from, if any (`null` with `sym` `Lean.nullKind`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sym: Option<Name>,
    },
    /// A Boolean literal.
    #[serde(rename = "bool")]
    Bool {
        /// The value.
        v: bool,
        /// The constant the value came from, if any (`Bool.true`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sym: Option<Name>,
    },
    /// An optional string (`Option String`).
    #[serde(rename = "opt_str")]
    OptStr {
        /// The value; absent for `none`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        v: Option<String>,
    },
    /// An optional natural number (`Option Nat`).
    #[serde(rename = "opt_nat")]
    OptNat {
        /// The value; absent for `none`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        v: Option<u64>,
    },
    /// **v2.** An integer literal (`Int`; the two cases are `1` and `-1`, the change of the
    /// quotation depth).
    #[serde(rename = "int")]
    Int {
        /// The value.
        v: i64,
        /// The constant the value came from, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sym: Option<Name>,
    },
    /// **v2.** A character literal, written as a string of one character.
    #[serde(rename = "char")]
    Char {
        /// The value.
        v: char,
        /// The constant the value came from, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sym: Option<Name>,
    },
    /// **v2.** A list or array of strings (`List String`: expected-messages; `Array Token`: the
    /// forbidden tokens of `withForbiddens`).
    #[serde(rename = "strs")]
    Strs {
        /// The elements in order.
        v: Vec<String>,
        /// The constant the value came from, if any.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sym: Option<Name>,
    },
    /// **v2.** `Name.append` of the arguments, left to right (`a ++ b ++ c`). The arguments are
    /// name-valued trees: `name`, `param`, `if`, `nameAppend`.
    #[serde(rename = "nameAppend")]
    NameAppend {
        /// The names to append.
        args: Vec<ExprTree>,
    },
    /// **v2.** Concatenation of strings, left to right. The arguments are string-valued trees:
    /// `str`, `param`, `trimAscii`, `strAppend`, `if`.
    #[serde(rename = "strAppend")]
    StrAppend {
        /// The strings to concatenate.
        args: Vec<ExprTree>,
    },
    /// **v2.** `String.trimAscii` of a string-valued tree: the string without leading and
    /// trailing ASCII whitespace.
    #[serde(rename = "trimAscii")]
    TrimAscii {
        /// The string.
        arg: Box<ExprTree>,
    },
    /// **v2 (W9).** `Name.toString arg escape` (Lean's `Name.toString`, `Init/Data/ToString/Name.lean`):
    /// the text of a name-valued tree, escaped with `«»` when `escape` (a Boolean-valued tree) is
    /// true. The one occurrence is `kind.toString` in `Lean.Parser.mkCategoryAntiquotParser`.
    #[serde(rename = "nameToString")]
    NameToString {
        /// The name.
        arg: Box<ExprTree>,
        /// Whether to escape.
        escape: Box<ExprTree>,
    },
    /// **v2 (W9).** A list of strings whose elements are string-valued trees (`[name]`,
    /// `[s!"'{openSym}'"]`), for lists that depend on parameters; a closed list is a
    /// [`ExprTree::Strs`] literal.
    #[serde(rename = "strList")]
    StrList {
        /// The elements in order.
        args: Vec<ExprTree>,
    },
    /// **v2.** A character mapping given as data: the `mapping` record of this name (the
    /// superscript and subscript tables of `Mathlib.Util.Superscript`).
    #[serde(rename = "mapping")]
    Mapping {
        /// The name of the mapping record.
        name: Name,
    },
    /// **v2.** A value that is a function and cannot be data (`Syntax → Bool`,
    /// `Syntax → Syntax`, `Char → Bool`): it is native code, found by `id`.
    ///
    /// `id` is the name of the constant when the value is a constant
    /// (`Lean.Parser.Term.isIdent`); otherwise `<owner>#<k>`, where `<owner>` is the `def` or
    /// `parser` record the leaf is in (its name; for an alias value, the alias) and `k` counts
    /// the non-constant `native` leaves of that record from 0 in a pre-order walk
    /// (`Lean.Parser.many1Unbox#0`). The walk visits the fields of a node in the order `on`,
    /// `fn`, `args`, `arg`, `body`, `then`, `else`, `p`, `q`, `psep`, `tree`, then the remaining
    /// fields in alphabetical order, so that every writer numbers the same way.
    #[serde(rename = "native")]
    Native {
        /// The identifier of the native function.
        id: String,
        /// The Lean type, as printed.
        #[serde(rename = "type")]
        ty: String,
        /// The Lean text of the value (for the person who writes the native function).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pp: Option<String>,
        /// **W9.** The parameters (`param`) and bound variables (`var`) the value closes over
        /// (`fun x => x.isOfKind kind` uses the parameter `kind`), parameters by index, then
        /// variables by name; empty for a closed value. The native function receives their
        /// values ([`crate::grammar::Value::NativeClosure`]).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        uses: Vec<ExprTree>,
    },
    /// **v1 only.** Data that did not reduce to a literal, as pretty-printed text. A v2 file has
    /// none: each of the 34 occurrences of v1 becomes `int`, `char`, `strs`, `nameAppend`,
    /// `strAppend`, `trimAscii`, `mapping` or `native`, and the seven that are proofs (the
    /// `Nodup` arguments of `withForbiddens`) are **omitted** from the argument list. A tree with
    /// an `expr` node can be loaded but not compiled
    /// ([`crate::grammar::CompileError::UnevaluatedExpr`]).
    #[serde(rename = "expr")]
    Expr {
        /// The pretty-printed expression.
        pp: String,
        /// Its type, as printed.
        #[serde(rename = "type")]
        ty: String,
        /// The parameters it mentions.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        uses: Vec<ExprTree>,
    },
}

/// The tree of a `parser` record: a description (`tree_form` `descr`) or a walked expression
/// (`tree_form` `expr`). The two are told apart by their tag field (`c` or `t`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Tree {
    /// A "c" tree.
    Descr(DescrTree),
    /// A "t" tree.
    Expr(ExprTree),
}

/// Lean's `FirstTokens` as the dump writes it: `{"k":"tokens","toks":[…]}`,
/// `{"k":"optTokens","toks":[…]}`, `{"k":"epsilon"}`, `{"k":"unknown"}`. The token list is in
/// Lean's own order and may contain duplicates.
///
/// ```
/// use oxilean_syntax::grammar::FirstTokensRecord;
/// use oxilean_syntax::parser::FirstTokens;
/// let first: FirstTokensRecord = serde_json::from_str(r#"{"k":"tokens","toks":["fun","λ"]}"#).expect("first tokens");
/// assert_eq!(FirstTokens::from(&first).to_string(), "[fun, λ]");
/// let unknown: FirstTokensRecord = serde_json::from_str(r#"{"k":"unknown"}"#).expect("first tokens");
/// assert_eq!(FirstTokens::from(&unknown), FirstTokens::Unknown);
/// ```
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "k")]
pub enum FirstTokensRecord {
    /// `FirstTokens.tokens`.
    #[serde(rename = "tokens")]
    Tokens {
        /// The tokens.
        toks: Vec<String>,
    },
    /// `FirstTokens.optTokens`.
    #[serde(rename = "optTokens")]
    OptTokens {
        /// The tokens.
        toks: Vec<String>,
    },
    /// `FirstTokens.epsilon`.
    #[serde(rename = "epsilon")]
    Epsilon,
    /// `FirstTokens.unknown`.
    #[serde(rename = "unknown")]
    Unknown,
}

impl From<&FirstTokensRecord> for FirstTokens {
    fn from(record: &FirstTokensRecord) -> FirstTokens {
        let tokens = |toks: &[String]| toks.iter().map(|t| Token::from(t.as_str())).collect();
        match record {
            FirstTokensRecord::Tokens { toks } => FirstTokens::Tokens(tokens(toks)),
            FirstTokensRecord::OptTokens { toks } => FirstTokens::OptTokens(tokens(toks)),
            FirstTokensRecord::Epsilon => FirstTokens::Epsilon,
            FirstTokensRecord::Unknown => FirstTokens::Unknown,
        }
    }
}

impl From<&FirstTokens> for FirstTokensRecord {
    fn from(first: &FirstTokens) -> FirstTokensRecord {
        let strings = |toks: &[Token]| toks.iter().map(|t| t.to_string()).collect();
        match first {
            FirstTokens::Tokens(toks) => FirstTokensRecord::Tokens {
                toks: strings(toks),
            },
            FirstTokens::OptTokens(toks) => FirstTokensRecord::OptTokens {
                toks: strings(toks),
            },
            FirstTokens::Epsilon => FirstTokensRecord::Epsilon,
            FirstTokens::Unknown => FirstTokensRecord::Unknown,
        }
    }
}
