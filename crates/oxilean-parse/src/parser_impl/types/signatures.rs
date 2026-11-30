//! Declaration signatures, shared by every declaration kind.
//!
//! ```text
//! theorem | lemma  name[.{u, v}] binder* : type := proof
//! axiom            name[.{u, v}] binder* : type
//! def | abbrev     name[.{u, v}] binder* [: type] := value
//! opaque           name[.{u, v}] binder* : type [:= value]
//! example                        binder* [: type] := value
//! instance [(priority := p)] [name[.{u, v}]] binder* : type [:= value | where …]
//! ```
//!
//! The headers of `structure`, `class` and `inductive` use the same name,
//! universe and binder parsers (see `decl_blocks`); the binders themselves
//! are read by the binder parser of the whole grammar (see `binders`).
//!
//! **Names** ([`Parser::parse_decl_name`]) may be dotted (`Foo.bar.baz`),
//! start with `_root_.`, and have components quoted with `«…»` (the lexer
//! reads `«a b»` as the identifier `a b`). After a dot a keyword written as
//! a word is a name component (`Monic.def`, `Prop.forall`), and so is the
//! first component when a dot and more of the name follow, as in Lean 4.
//! A component that contains a dot is kept quoted in the joined name, so
//! the components can be told apart again.
//!
//! **Universe parameters** are written as in Lean 4, `name.{u, v}`. A `{`
//! after the name always opens a binder group (`theorem foo {α : Type}`).

use super::*;

/// The part of a signature after the name: universe parameters, binders
/// and the type.
pub(super) struct Signature {
    /// Universe parameters (`.{u, v}`).
    pub(super) univ_params: Vec<String>,
    /// Binders before the colon, as written.
    pub(super) binders: Vec<Binder>,
    /// The type after the colon, when written.
    pub(super) ty: Option<Located<SurfaceExpr>>,
}

impl Parser {
    // ------------------------------------------------------------- names

    /// Parse a declaration name: dotted (`Foo.bar`), possibly starting with
    /// `_root_`, with `«…»`-quoted components; the parts are joined with
    /// `.`. A `.{` after the name is left for the universe parameters.
    pub(super) fn parse_decl_name(&mut self) -> Result<String, ParseError> {
        // A keyword written as a word is also a first component when more
        // of the name follows (`Prop.forall`): Lean reads the whole dotted
        // name as one identifier.
        let mut name = match self.word_keyword_at(self.pos) {
            Some(word) if self.keyword_led_name_at(self.pos) => {
                self.advance();
                word.to_string()
            }
            _ => self.parse_name_component()?,
        };
        while self.check(&TokenKind::Dot) && self.name_component_at(self.pos + 1) {
            self.advance();
            name.push('.');
            match self.word_keyword_at(self.pos) {
                Some(word) => {
                    self.advance();
                    name.push_str(word);
                }
                None => name.push_str(&self.parse_name_component()?),
            }
        }
        Ok(name)
    }
    /// One identifier of a name; a component that contains a dot (only a
    /// quoted one can) is kept quoted.
    fn parse_name_component(&mut self) -> Result<String, ParseError> {
        let part = self.parse_ident()?;
        Ok(if part.contains('.') {
            format!("\u{AB}{}\u{BB}", part)
        } else {
            part
        })
    }
    /// Whether a dotted name starts at `i` with a keyword written as a word
    /// (`Prop.forall`, `Type.adhesive`); see [`Parser::parse_decl_name`].
    pub(super) fn keyword_led_name_at(&self, i: usize) -> bool {
        self.word_keyword_at(i).is_some()
            && self.token_at(i + 1).kind == TokenKind::Dot
            && self.name_component_at(i + 2)
    }
    /// Whether the token at `i` can be a name component after a dot: an
    /// identifier or a keyword written as a word.
    pub(super) fn name_component_at(&self, i: usize) -> bool {
        matches!(self.token_at(i).kind, TokenKind::Ident(_)) || self.word_keyword_at(i).is_some()
    }
    /// The spelling of the token at `i` when it is a keyword written as a
    /// word (`def`, `forall`, `Prop`, …); `None` for other tokens and for a
    /// keyword written as a symbol (`∀`, `λ`).
    pub(super) fn word_keyword_at(&self, i: usize) -> Option<&'static str> {
        let token = self.token_at(i);
        let words: &[&'static str] = match token.kind {
            TokenKind::Axiom => &["axiom"],
            TokenKind::Definition => &["def", "definition"],
            TokenKind::Theorem => &["theorem"],
            TokenKind::Lemma => &["lemma"],
            TokenKind::Opaque => &["opaque"],
            TokenKind::Inductive => &["inductive"],
            TokenKind::Structure => &["structure"],
            TokenKind::Class => &["class"],
            TokenKind::Instance => &["instance"],
            TokenKind::Namespace => &["namespace"],
            TokenKind::Section => &["section"],
            TokenKind::Variable => &["variable"],
            TokenKind::Variables => &["variables"],
            TokenKind::Parameter => &["parameter"],
            TokenKind::Parameters => &["parameters"],
            TokenKind::Constant => &["constant"],
            TokenKind::Constants => &["constants"],
            TokenKind::End => &["end"],
            TokenKind::Import => &["import"],
            TokenKind::Export => &["export"],
            TokenKind::Open => &["open"],
            TokenKind::Attribute => &["attribute"],
            TokenKind::Return => &["return"],
            TokenKind::Type => &["Type"],
            TokenKind::Prop => &["Prop"],
            TokenKind::Sort => &["Sort"],
            TokenKind::Fun => &["fun"],
            TokenKind::Forall => &["forall"],
            TokenKind::Let => &["let"],
            TokenKind::In => &["in"],
            TokenKind::If => &["if"],
            TokenKind::Then => &["then"],
            TokenKind::Else => &["else"],
            TokenKind::Match => &["match"],
            TokenKind::With => &["with"],
            TokenKind::Do => &["do"],
            TokenKind::Have => &["have"],
            TokenKind::Suffices => &["suffices"],
            TokenKind::Show => &["show"],
            TokenKind::Where => &["where"],
            TokenKind::From => &["from"],
            TokenKind::By => &["by"],
            TokenKind::Exists => &["exists"],
            _ => return None,
        };
        let len = token.span.end.saturating_sub(token.span.start);
        words
            .iter()
            .copied()
            .find(|word| word.chars().count() == len)
    }

    // -------------------------------------------------- universe params

    /// Universe parameters written as in Lean 4, `.{u, v}` right after the
    /// name; empty when there are none. A `{` without the dot is a binder.
    pub(super) fn parse_decl_univ_params(&mut self) -> Result<Vec<String>, ParseError> {
        if self.check(&TokenKind::Dot) && self.peek().kind == TokenKind::LBrace {
            self.advance();
            return self.parse_univ_params();
        }
        Ok(Vec::new())
    }

    // -------------------------------------------------------- signatures

    /// The part of a signature after the name (or after the keyword, for a
    /// declaration without a name): `[.{u, v}] binder* [: type]`.
    /// `indent` is the column of the first token on the line of the
    /// keyword (see [`Parser::ends_item_at`]); `univ` says whether
    /// universe parameters may be written (only right after a name);
    /// `type_required` whether the colon and the type must be there.
    pub(super) fn parse_signature_rest(
        &mut self,
        indent: usize,
        univ: bool,
        type_required: bool,
    ) -> Result<Signature, ParseError> {
        let univ_params = if univ {
            self.parse_decl_univ_params()?
        } else {
            Vec::new()
        };
        let binders = self.parse_block_binders(indent)?;
        let ty = if type_required {
            self.expect(TokenKind::Colon)?;
            Some(self.parse_expr()?)
        } else if self.consume(TokenKind::Colon) {
            Some(self.parse_expr()?)
        } else {
            None
        };
        Ok(Signature {
            univ_params,
            binders,
            ty,
        })
    }
    /// Parse an axiom: `axiom name[.{u, v}] binder* : type`.
    pub(super) fn parse_axiom_decl(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let indent = self.line_indent_at(self.pos);
        self.expect(TokenKind::Axiom)?;
        let name = self.parse_decl_name()?;
        let sig = self.parse_signature_rest(indent, true, true)?;
        let ty = self.required_type(sig.ty)?;
        let end = ty.span.clone();
        Ok(Located::new(
            Decl::Axiom {
                name,
                univ_params: sig.univ_params,
                binders: sig.binders,
                ty,
                attrs: vec![],
            },
            start.merge(&end),
        ))
    }
    /// Parse a theorem or lemma:
    /// `theorem name[.{u, v}] binder* : type := proof`.
    pub(super) fn parse_theorem_decl(&mut self) -> Result<Located<Decl>, ParseError> {
        let start = self.current().span.clone();
        let indent = self.line_indent_at(self.pos);
        if !self.consume(TokenKind::Theorem) {
            self.expect(TokenKind::Lemma)?;
        }
        let name = self.parse_decl_name()?;
        let sig = self.parse_signature_rest(indent, true, true)?;
        let ty = self.required_type(sig.ty)?;
        self.expect(TokenKind::Assign)?;
        let proof = self.parse_expr()?;
        let end = proof.span.clone();
        Ok(Located::new(
            Decl::Theorem {
                name,
                univ_params: sig.univ_params,
                binders: sig.binders,
                ty,
                proof,
                where_clauses: vec![],
                attrs: vec![],
            },
            start.merge(&end),
        ))
    }
    /// The type of a signature whose type is required (always present
    /// after [`Parser::parse_signature_rest`] with `type_required`).
    pub(super) fn required_type(
        &self,
        ty: Option<Located<SurfaceExpr>>,
    ) -> Result<Located<SurfaceExpr>, ParseError> {
        ty.ok_or_else(|| {
            ParseError::unexpected(
                vec![":".to_string()],
                self.current().kind.clone(),
                self.current().span.clone(),
            )
        })
    }

    // ------------------------------------------------- lookahead helpers

    /// Whether a signature without a name starts at `i`: binder groups and
    /// bare names up to a `:` or `:=` (`example (x : A) : P := v`,
    /// `example x : P := v`).
    pub(super) fn signature_follows_at(&self, mut i: usize) -> bool {
        loop {
            match self.token_at(i).kind {
                TokenKind::Colon | TokenKind::Assign => return true,
                TokenKind::Ident(_) | TokenKind::Underscore => i += 1,
                TokenKind::LParen
                | TokenKind::LBrace
                | TokenKind::LBracket
                | TokenKind::LStrictBrace => match self.group_end_at(i) {
                    Some(end) => i = end + 1,
                    None => return false,
                },
                _ => return false,
            }
        }
    }
    /// Index of the token that closes the bracket opened at `i`.
    fn group_end_at(&self, i: usize) -> Option<usize> {
        let mut depth = 0usize;
        let mut j = i;
        loop {
            match self.token_at(j).kind {
                TokenKind::LParen
                | TokenKind::LBrace
                | TokenKind::LBracket
                | TokenKind::LAngle
                | TokenKind::LStrictBrace => depth += 1,
                TokenKind::RParen
                | TokenKind::RBrace
                | TokenKind::RBracket
                | TokenKind::RAngle
                | TokenKind::RStrictBrace => {
                    depth = depth.checked_sub(1)?;
                    if depth == 0 {
                        return Some(j);
                    }
                }
                TokenKind::Eof => return None,
                _ => {}
            }
            j += 1;
        }
    }
    /// Whether the token at `i` may follow a declaration name: `:`, a dot
    /// (more of the name, or `.{u}`) or the start of a binder.
    pub(super) fn after_decl_name_at(&self, i: usize) -> bool {
        matches!(
            self.token_at(i).kind,
            TokenKind::Colon
                | TokenKind::Dot
                | TokenKind::LParen
                | TokenKind::LBrace
                | TokenKind::LBracket
                | TokenKind::LStrictBrace
                | TokenKind::Ident(_)
                | TokenKind::Underscore
        )
    }
}
