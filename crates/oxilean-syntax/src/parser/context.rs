//! What a parser function reads but cannot change: the input, the environment snapshot and the
//! positional parameters (`InputContext`, `ParserModuleContext`, `CacheableParserContext`,
//! `ParserContextCore`, `ParserContext`; `Lean/Parser/Types.lean`).

use super::env::EnvRef;
use super::Prec;
use crate::filemap::FileMap;
use crate::name::Name;
use crate::syntax::{BytePos, Span, Syntax};
use crate::token::{Token, TokenTable};
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

/// `Lean.Parser.InputContext`: the text being parsed.
///
/// The fields are private because of the invariant `end_pos ≤ input.len()`.
#[derive(Clone, Debug)]
pub struct InputContext {
    input_string: Arc<str>,
    file_name: Arc<str>,
    file_map: Arc<FileMap>,
    end_pos: BytePos,
}

impl InputContext {
    /// `InputContext.mk input fileName`: the whole text, with its [`FileMap`] built here.
    pub fn new(input: &str, file_name: &str) -> InputContext {
        let file_map = Arc::new(FileMap::of_string(input));
        InputContext {
            input_string: file_map.source_arc().clone(),
            file_name: Arc::from(file_name),
            end_pos: BytePos::new(input.len()),
            file_map,
        }
    }

    /// `Lean.Parser.mkInputContext input fileName normalizeLineEndings endPos`
    /// (`Lean/Parser/Extension.lean:527-545`): the input context Lean's frontend and language
    /// server build from the text of a file. With `normalize_line_endings` (Lean's default) the
    /// text the parsers see is `String.crlfToLf input` ([`crate::module::crlf_to_lf`]), and
    /// `end_pos` (`None` for the end of the text) is carried over as a line and column:
    /// `ofPosition` in the normalized text of `toPosition` in the given text (Lean's note: the
    /// translation keeps the logical line and column of every character). If the mapped end is
    /// past the normalized text (Lean's `else` branch) the context ends at the end of the text.
    ///
    /// Lean asks for a proof of `endPos ≤ input.rawEndPos`; here an `end_pos` past the text is
    /// clipped to its end.
    ///
    /// [`InputContext::new`] is Lean's constructor `InputContext.mk`, which normalizes nothing
    /// (a carriage return is then an error of the token reader); a caller that parses the text
    /// of a file as Lean does builds the context with this function.
    pub fn mk_input_context(
        input: &str,
        file_name: &str,
        normalize_line_endings: bool,
        end_pos: Option<BytePos>,
    ) -> InputContext {
        let whole = BytePos::new(input.len());
        let end_pos = end_pos.map_or(whole, |end| end.min(whole));
        if !normalize_line_endings {
            return InputContext::new(input, file_name).with_end_pos(end_pos);
        }
        // "Convert the stop position to a line/column position so crlf translation doesn't
        // invalidate it" (`Extension.lean:535-538`).
        let position = FileMap::of_string(input).to_position(end_pos);
        let normalized = crate::module::crlf_to_lf(input);
        let ictx = InputContext::new(&normalized, file_name);
        let mapped = ictx.file_map.of_position(position);
        if mapped <= BytePos::new(normalized.len()) {
            ictx.with_end_pos(mapped)
        } else {
            ictx
        }
    }

    /// The same input with another end position (clipped to the length of the text): parsers see
    /// the text as if it ended there (`endPos`; used to parse a part of a text in place, for
    /// example the body of a documentation comment).
    pub fn with_end_pos(&self, end_pos: BytePos) -> InputContext {
        let end_pos = end_pos.min(BytePos::new(self.input_string.len()));
        InputContext {
            end_pos,
            ..self.clone()
        }
    }

    /// `inputString`: the **whole** text, also past `end_pos`.
    pub fn input_string(&self) -> &str {
        &self.input_string
    }

    /// `fileName`, as it appears in messages.
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// `fileMap`.
    pub fn file_map(&self) -> &Arc<FileMap> {
        &self.file_map
    }

    /// `endPos`: where the input ends for the parsers.
    pub fn end_pos(&self) -> BytePos {
        self.end_pos
    }

    /// `InputContext.atEnd p`: `p ≥ endPos`.
    pub fn at_end(&self, pos: BytePos) -> bool {
        pos >= self.end_pos
    }

    /// The character that starts at `pos`, if `pos` is the start of a character of the text.
    /// The bound is the text, not `end_pos` (as in Lean; callers test [`InputContext::at_end`]).
    pub fn get_opt(&self, pos: BytePos) -> Option<char> {
        self.input_string.get(pos.byte_idx()..)?.chars().next()
    }

    /// `InputContext.get p`: the character at `pos`. When `pos` is not the start of a character
    /// (inside a character, or at or past the end of the text) the result is Lean's fallback, the
    /// default character **`'A'`**.
    pub fn get(&self, pos: BytePos) -> char {
        self.get_opt(pos).unwrap_or('A')
    }

    /// `InputContext.next p`: the position after the character at `pos`; one byte further when
    /// there is no character at `pos` (the width of the fallback character).
    pub fn next(&self, pos: BytePos) -> BytePos {
        pos.offset_by(self.get(pos).len_utf8())
    }

    /// `InputContext.getNext p`: the character after the one at `pos` (unchecked, as
    /// [`InputContext::get`]: `'A'` at or past the end of the text).
    pub fn get_next(&self, pos: BytePos) -> char {
        self.get(self.next(pos))
    }

    /// `c.extract start stop`: Lean's `String.Pos.Raw.extract` on the **whole** text (not
    /// clipped to [`InputContext::end_pos`]), as the runtime implements it
    /// (`lean_string_utf8_extract`): `""` when `start ≥ stop`, when `start` is at or past the end
    /// of the text, or when `start` is inside a character; **the rest of the text** when `stop`
    /// is inside a character or past the end.
    pub fn extract(&self, start: BytePos, stop: BytePos) -> &str {
        let text: &str = &self.input_string;
        let (b, e) = (start.byte_idx(), stop.byte_idx());
        if b >= e || b >= text.len() || !text.is_char_boundary(b) {
            return "";
        }
        let e = if e >= text.len() || !text.is_char_boundary(e) {
            text.len()
        } else {
            e
        };
        text.get(b..e).unwrap_or("")
    }

    /// `InputContext.substring startPos stopPos` as a span: Lean **clips the stop position to
    /// [`InputContext::end_pos`]** (`min stopPos c.endPos`). The trailing whitespace of a token
    /// read up to a shortened end, or past the end after an unterminated comment, is clipped
    /// this way; the span can then end before it starts.
    pub fn substring(&self, start: BytePos, stop: BytePos) -> Span {
        Span::new(start, stop.min(self.end_pos))
    }

    /// `(c.substring start stop).toString`: [`InputContext::extract`] up to the clipped stop
    /// position.
    pub fn substring_text(&self, start: BytePos, stop: BytePos) -> &str {
        self.extract(start, stop.min(self.end_pos))
    }
}

/// `Lean.DataValue`: the value of an option.
#[derive(Clone, Debug)]
pub enum DataValue {
    /// `ofString`.
    OfString(String),
    /// `ofBool`.
    OfBool(bool),
    /// `ofName`.
    OfName(Name),
    /// `ofNat`: a natural number of any size, as Lean's.
    OfNat(crate::syntax::lit::Nat),
    /// `ofInt`.
    OfInt(i64),
    /// `ofSyntax`.
    OfSyntax(Syntax),
}

impl PartialEq for DataValue {
    /// Lean's `BEq DataValue`; syntax is compared without source information.
    fn eq(&self, other: &DataValue) -> bool {
        match (self, other) {
            (DataValue::OfString(a), DataValue::OfString(b)) => a == b,
            (DataValue::OfBool(a), DataValue::OfBool(b)) => a == b,
            (DataValue::OfName(a), DataValue::OfName(b)) => a == b,
            (DataValue::OfNat(a), DataValue::OfNat(b)) => a == b,
            (DataValue::OfInt(a), DataValue::OfInt(b)) => a == b,
            (DataValue::OfSyntax(a), DataValue::OfSyntax(b)) => a.struct_eq(b),
            _ => false,
        }
    }
}

/// `Lean.Options`: the options in force (`set_option`), a map from option names to values.
///
/// Options are part of the parser context because parsers read them (rule E41: `doc.verso`,
/// `doc.verso.module` and the options of the `open … in`/`set_option … in` family change how the
/// rest of a command is parsed). Cloning is one reference-count increment; [`Options::set`]
/// copies the map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    entries: Arc<BTreeMap<Name, DataValue>>,
}

impl Options {
    /// No option set.
    pub fn new() -> Options {
        Options::default()
    }

    /// The value of an option, if it is set.
    pub fn get(&self, name: &Name) -> Option<&DataValue> {
        self.entries.get(name)
    }

    /// `Options.getBool name default`: the value if it is set to a Boolean, otherwise `default`.
    pub fn get_bool(&self, name: &Name, default: bool) -> bool {
        match self.entries.get(name) {
            Some(DataValue::OfBool(value)) => *value,
            _ => default,
        }
    }

    /// `Options.set`: these options with one option set.
    pub fn set(&self, name: Name, value: DataValue) -> Options {
        let mut entries = (*self.entries).clone();
        entries.insert(name, value);
        Options {
            entries: Arc::new(entries),
        }
    }

    /// The options that are set, in the order of [`Name`].
    pub fn iter(&self) -> impl Iterator<Item = (&Name, &DataValue)> {
        self.entries.iter()
    }

    /// `true` when no option is set.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// `Lean.OpenDecl`: one effect of an `open` command on name resolution.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenDecl {
    /// `OpenDecl.simple ns except`: `open ns` or `open ns hiding …`.
    Simple {
        /// The opened namespace (fully resolved).
        ns: Name,
        /// The names hidden by `hiding`.
        except: Vec<Name>,
    },
    /// `OpenDecl.explicit id declName`: `open ns (id)` or `open ns renaming … → id`.
    Explicit {
        /// The short name made available.
        id: Name,
        /// The declaration it stands for.
        decl_name: Name,
    },
}

impl fmt::Display for OpenDecl {
    /// Lean's `ToString OpenDecl`: `ns`, `ns hiding [a, b]`, `id → decl`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpenDecl::Explicit { id, decl_name } => write!(f, "{id} → {decl_name}"),
            OpenDecl::Simple { ns, except } => {
                write!(f, "{ns}")?;
                if !except.is_empty() {
                    f.write_str(" hiding [")?;
                    for (i, name) in except.iter().enumerate() {
                        if i > 0 {
                            f.write_str(", ")?;
                        }
                        write!(f, "{name}")?;
                    }
                    f.write_str("]")?;
                }
                Ok(())
            }
        }
    }
}

/// `Lean.Parser.ParserModuleContext`: **the environment snapshot** a command is parsed in.
///
/// These four values are what the module loop hands to the parser for each command and what
/// comes back changed after the command was elaborated (`open`, `namespace`, `set_option`,
/// `syntax`, `notation`, …). The first, `env`, is a view ([`crate::parser::ParserEnv`]); the
/// other three are plain values because Lean keeps them outside the environment too and changes
/// them **inside** a command without touching the environment (`open … in` prepends to
/// `open_decls`, `set_option … in` changes `options`).
///
/// Cloning is cheap (shared pointers); a clone is a snapshot.
#[derive(Clone)]
pub struct ParserModuleContext {
    /// `env`: the environment, as far as the parser reads it.
    pub env: EnvRef,
    /// `options`.
    pub options: Options,
    /// `currNamespace`: the current namespace (anonymous at the top level).
    pub curr_namespace: Name,
    /// `openDecls`: the open declarations in Lean's list order, **newest first**.
    pub open_decls: Arc<[OpenDecl]>,
}

impl ParserModuleContext {
    /// A context with no option, the root namespace and nothing opened.
    pub fn new(env: EnvRef) -> ParserModuleContext {
        ParserModuleContext {
            env,
            options: Options::new(),
            curr_namespace: Name::anonymous(),
            open_decls: Arc::from(Vec::new()),
        }
    }

    /// This context with `decl` put in front of the open declarations (`decl :: openDecls`).
    pub fn push_open_decl(&self, decl: OpenDecl) -> ParserModuleContext {
        let open_decls: Vec<OpenDecl> = std::iter::once(decl)
            .chain(self.open_decls.iter().cloned())
            .collect();
        ParserModuleContext {
            open_decls: Arc::from(open_decls),
            ..self.clone()
        }
    }
}

impl fmt::Debug for ParserModuleContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParserModuleContext")
            .field("options", &self.options)
            .field("curr_namespace", &self.curr_namespace)
            .field("open_decls", &self.open_decls)
            .finish_non_exhaustive()
    }
}

/// `Lean.Parser.CacheableParserContext` (`Lean/Parser/Types.lean:180-186`): the part of the
/// context that is part of the key of the parser cache. A cached result may be reused only under
/// an equal value of this structure; everything else in the context is "uncacheable" and empties
/// the cache when it changes.
#[derive(Clone, Debug)]
pub struct CacheableParserContext {
    /// `prec`: the precedence of the surrounding category parser call; trailing parsers and
    /// `checkPrec` compare against it.
    pub prec: Prec,
    /// `quotDepth` ("used for bootstrapping only"): the nesting depth of syntax quotations,
    /// raised by `incQuotDepth` (the builtin quotation parsers; not the quotation parser that
    /// `declare_syntax_cat` generates, which has none) and lowered by `decQuotDepth` (in
    /// `antiquotNestedExpr`). Antiquotations are parsed at **every** depth, also at 0
    /// (`mkAntiquot` and `withAntiquotFn` do not read it); the toolchain's readers are
    /// `evalInsideQuot` ([`crate::engine::quotation`]) and the native Html content parser of
    /// `Lean/Data/Html/Syntax.lean` ([`crate::native::html`], ported in W10).
    pub quot_depth: usize,
    /// `suppressInsideQuot`: set by `suppressInsideQuot` at depth 0 (`macro`, `elab`,
    /// `macro_rules`, `elab_rules`); it switches off `evalInsideQuot` inside the quotations that
    /// follow, nothing else (antiquotations are parsed as usual).
    pub suppress_inside_quot: bool,
    /// `savedPos?`: the position saved by `withPosition`, read by `checkColGe` and friends.
    pub saved_pos: Option<BytePos>,
    /// `forbiddenTks`: tokens the token reader refuses (`withForbidden`), for example `do`
    /// inside the condition of `for … in … do`.
    pub forbidden_tks: Arc<[Token]>,
}

impl Default for CacheableParserContext {
    fn default() -> CacheableParserContext {
        CacheableParserContext {
            prec: 0,
            quot_depth: 0,
            suppress_inside_quot: false,
            saved_pos: None,
            forbidden_tks: Arc::from(Vec::new()),
        }
    }
}

impl PartialEq for CacheableParserContext {
    /// Lean's `BEq CacheableParserContext`: all fields; the forbidden tokens are compared by
    /// pointer first and by content otherwise.
    fn eq(&self, other: &CacheableParserContext) -> bool {
        self.prec == other.prec
            && self.quot_depth == other.quot_depth
            && self.suppress_inside_quot == other.suppress_inside_quot
            && self.saved_pos == other.saved_pos
            && (Arc::ptr_eq(&self.forbidden_tks, &other.forbidden_tks)
                || self.forbidden_tks == other.forbidden_tks)
    }
}

impl Eq for CacheableParserContext {}

/// `Lean.Parser.ParserContextCore`: all parts of the context, freely readable and buildable.
///
/// This is the type the function given to [`crate::parser::adapt_uncacheable_context_fn`] maps;
/// a [`ParserContext`] is the same data behind a wall.
#[derive(Clone, Debug)]
pub struct ParserContextCore {
    /// `toInputContext`: the text.
    pub input: InputContext,
    /// `toParserModuleContext`: the environment snapshot.
    pub module: ParserModuleContext,
    /// `toCacheableParserContext`: the part that is a key of the parser cache.
    pub cacheable: CacheableParserContext,
    /// `tokens`: the token table the token reader uses.
    ///
    /// It is a value of the context, **not** read from `module.env` at each token: it is taken
    /// from the environment when a command starts and replaced, together with `module.env`,
    /// where a parser activates scoped entries (`open … in`, `withNamespaces`). Replacing one
    /// without the other is an error in the caller.
    pub tokens: TokenTable,
}

/// `Lean.Parser.ParserContext`: the context a parser function receives.
///
/// Reading is unrestricted (the type dereferences to [`ParserContextCore`]). **Changing** it is
/// possible in two ways only, as in Lean, where the constructor is private for this reason:
///
/// * [`crate::parser::adapt_cacheable_context_fn`] for the cacheable part, which is in the key
///   of the parser cache, and
/// * [`crate::parser::adapt_uncacheable_context_fn`] for anything else, which empties the parser
///   cache for the extent of the change.
///
/// A context changed in any other way would let the parser cache return results computed under
/// another token table, namespace or set of open declarations.
#[derive(Clone, Debug)]
pub struct ParserContext {
    core: ParserContextCore,
}

impl ParserContext {
    /// The context a run starts with (`ParserFn.run`): precedence 0, no quotation, no saved
    /// position, no forbidden token.
    pub fn for_run(
        input: InputContext,
        module: ParserModuleContext,
        tokens: TokenTable,
    ) -> ParserContext {
        ParserContext {
            core: ParserContextCore {
                input,
                module,
                cacheable: CacheableParserContext::default(),
                tokens,
            },
        }
    }

    /// `ParserContext.setEndPos`: the same context with another end of input (clipped to the
    /// text). The caches are not touched; the token cache is keyed by the start position only,
    /// so a caller that shortens the input around a position where a token was already read must
    /// see to it that the entry is not reused (Lean has the same obligation).
    pub fn set_end_pos(&self, end_pos: BytePos) -> ParserContext {
        let mut core = self.core.clone();
        core.input = core.input.with_end_pos(end_pos);
        ParserContext { core }
    }

    /// The context with its cacheable part mapped. Crate-private (the engine maps it with values
    /// read from the state, `withPosition`): the public way is
    /// [`crate::parser::adapt_cacheable_context_fn`].
    pub(crate) fn map_cacheable(
        &self,
        f: &dyn Fn(&CacheableParserContext) -> CacheableParserContext,
    ) -> ParserContext {
        let mut core = self.core.clone();
        core.cacheable = f(&self.core.cacheable);
        ParserContext { core }
    }

    /// The context rebuilt from a mapped core. Crate-private: the public way is
    /// [`crate::parser::adapt_uncacheable_context_fn`].
    pub(super) fn map_core(
        &self,
        f: &dyn Fn(&ParserContextCore) -> ParserContextCore,
    ) -> ParserContext {
        ParserContext {
            core: f(&self.core),
        }
    }
}

impl Deref for ParserContext {
    type Target = ParserContextCore;

    fn deref(&self) -> &ParserContextCore {
        &self.core
    }
}
