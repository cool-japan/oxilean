//! The interface to the rest of OxiLean: parsing a file command by command.
//!
//! Lean does not parse a file and then elaborate it: it parses **one command**, elaborates it,
//! and parses the next command in the environment the first one left behind, because a command
//! can change the grammar (`notation`, `syntax`, `open`, `namespace`, `set_option`, …). The
//! interface of this crate has the same shape (rule E30 of the engine study):
//!
//! * [`CommandParser`]: the parser proper. State and environment snapshot in; tree, new state
//!   and messages out. It has no memory, so parsing can be **resumed** from any command whose
//!   state and snapshot were kept.
//! * [`ModuleFrontend`]: what happens between two commands (the effect of a command on the
//!   snapshot), and with it the loop over a whole file, [`ModuleFrontend::parse_module`].
//!
//! Both are traits because their implementations are the work of the tracks `module` (the
//! command and header parsers on top of the engine), `command` (effects) and `env` (snapshots);
//! the loop itself is implemented here.
//!
//! The types of this module are what callers outside the crate see: [`Message`], the outputs,
//! and [`Leaf`] for consumers that want a flat stream of classified tokens.

use crate::filemap::{FileMap, Position};
use crate::name::Name;
use crate::parser::{EngineGap, InputContext, ParserModuleContext};
use crate::syntax::{BytePos, SourceInfo, Syntax, SyntaxNodeKind};
use std::fmt;
use std::sync::OnceLock;

#[cfg(test)]
mod tests;

/// `Lean.Parser.ModuleParserState`: where the module loop stands between two commands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ModuleParserState {
    /// `pos`: where the next command starts (after the trailing whitespace of the previous one).
    pub pos: BytePos,
    /// `recovering`: the previous command ended in a parse error; errors are not reported again
    /// until a command parses (Lean skips input token by token to the next command and stays
    /// silent meanwhile).
    pub recovering: bool,
    /// `leadingStartPos?`: set until the first token of the file has been given its leading
    /// whitespace: the first token of the header, or of the first command when the header is
    /// empty, gets everything from this position as leading whitespace (`setLeadingStart`).
    pub leading_start_pos: Option<BytePos>,
}

impl Default for ModuleParserState {
    /// The state at the start of a file: position 0, not recovering, leading start 0.
    fn default() -> ModuleParserState {
        ModuleParserState {
            pos: BytePos::ZERO,
            recovering: false,
            leading_start_pos: Some(BytePos::ZERO),
        }
    }
}

/// The severity of a message (`Lean.MessageSeverity`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Severity {
    /// `information`.
    Information,
    /// `warning`.
    Warning,
    /// `error`: all messages of the parser itself are errors.
    Error,
}

/// A message with positions (`Lean.Message`, as `mkErrorMessage` of `Lean/Parser/Module.lean`
/// builds it for a parse error).
///
/// Positions are given twice: as byte offsets, which is what this crate works with, and as
/// Lean's line and column, which is what Lean stores and prints.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Message {
    /// The file name of the input context.
    pub file_name: String,
    /// Where the message starts.
    pub pos: BytePos,
    /// Where it ends, if it has a range. For an unexpected token this is the end of the token,
    /// and `pos` is moved back over the whitespace before the token.
    pub end_pos: Option<BytePos>,
    /// `pos` as line and column.
    pub position: Position,
    /// `end_pos` as line and column.
    pub end_position: Option<Position>,
    /// The severity.
    pub severity: Severity,
    /// The text (for a parse error: `Error.toString`,
    /// [`crate::parser::ParserError`]'s `Display`).
    pub data: String,
}

impl Message {
    /// An error message for the range `pos .. end_pos` of the text of `file_map`.
    pub fn error(
        file_name: &str,
        file_map: &FileMap,
        pos: BytePos,
        end_pos: Option<BytePos>,
        data: String,
    ) -> Message {
        Message {
            file_name: file_name.to_owned(),
            pos,
            end_pos,
            position: file_map.to_position(pos),
            end_position: end_pos.map(|end| file_map.to_position(end)),
            severity: Severity::Error,
            data,
        }
    }
}

impl fmt::Display for Message {
    /// `file:line:column: error: text`, as Lean prints a message without its end position
    /// (`mkErrorStringWithPos` with the severity as label; information has no label).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let severity = match self.severity {
            Severity::Information => "",
            Severity::Warning => "warning: ",
            Severity::Error => "error: ",
        };
        write!(
            f,
            "{}:{}:{}: {}{}",
            self.file_name, self.position.line, self.position.column, severity, self.data
        )
    }
}

/// What parsing the header or one command gives.
#[derive(Clone, Debug)]
pub struct CommandOutput {
    /// The syntax tree. After a parse error it is a partial tree with `missing` nodes. At the
    /// end of the input it is the end-of-input command ([`eoi_kind`]).
    pub syntax: Syntax,
    /// The state to parse the next command with.
    pub state: ModuleParserState,
    /// The messages of this command, in the order Lean reports them.
    pub messages: Vec<Message>,
    /// **Not Lean's**: where the engine left Lean's behaviour while parsing this command (a
    /// primitive it does not implement, by name, or its depth limit; decisions (a) and (b) of
    /// [`crate::engine`]). A command with a gap is not a parse result: comparisons count it as
    /// not implemented, by [`EngineGap::name`].
    pub gap: Option<EngineGap>,
    /// **Not Lean's**: the deepest nesting of category parsers the runs for this command
    /// reached ([`crate::parser::ParserState::deepest`]); 0 for a parser that does not count.
    pub deepest: usize,
}

/// **The parser, one command at a time** (`Lean.Parser.parseHeader`, `Lean.Parser.parseCommand`).
///
/// Implementations are pure: the same arguments give the same output, and nothing is remembered
/// between calls. This is the interface both modes drive: mode N with the snapshots of
/// [`ModuleFrontend`], mode G with snapshots assembled from gold records.
pub trait CommandParser {
    /// `parseHeader`: parses the module header (`module`, `prelude`, `import …`) at the start of
    /// the input. The header parser is run directly, with its own tokens, not through a
    /// category. An input without header gives an empty header node.
    fn parse_header(&self, input: &InputContext) -> CommandOutput;

    /// `parseCommand`: parses the command at `state.pos` in the environment snapshot `context`
    /// (environment view, options, current namespace, open declarations).
    ///
    /// The contract is Lean's: the token table is taken from `context.env`; at the end of the
    /// input the result is the end-of-input command; after an error the position is advanced by
    /// at least one token so that parsing always terminates, and the error is reported unless
    /// `state.recovering`.
    fn parse_command(
        &self,
        input: &InputContext,
        context: &ParserModuleContext,
        state: &ModuleParserState,
    ) -> CommandOutput;
}

/// One command of a parsed module, with what is needed to parse again from it.
#[derive(Clone, Debug)]
pub struct ModuleCommand {
    /// The snapshot the command was parsed in.
    pub context: ParserModuleContext,
    /// The state the command was parsed from.
    pub start: ModuleParserState,
    /// What the parser gave.
    pub output: CommandOutput,
    /// Messages from applying the effect of the command (an `open` of an unknown namespace, a
    /// `syntax` that cannot be compiled, …).
    pub effect_messages: Vec<Message>,
}

/// A parsed module.
#[derive(Clone, Debug)]
pub struct ModuleOutput {
    /// The header.
    pub header: CommandOutput,
    /// Messages from setting up the environment of the header (unknown imports, …).
    pub header_messages: Vec<Message>,
    /// The commands in order; the last one is the terminal command ([`is_terminal_command`]).
    pub commands: Vec<ModuleCommand>,
}

impl ModuleOutput {
    /// All messages in the order of the file.
    pub fn messages(&self) -> impl Iterator<Item = &Message> {
        self.header
            .messages
            .iter()
            .chain(&self.header_messages)
            .chain(self.commands.iter().flat_map(|command| {
                command
                    .output
                    .messages
                    .iter()
                    .chain(&command.effect_messages)
            }))
    }
}

/// The snapshot after a step, with the messages of the step.
#[derive(Clone, Debug)]
pub struct Effect<S> {
    /// The snapshot for the next command.
    pub snapshot: S,
    /// Messages of the step.
    pub messages: Vec<Message>,
}

/// **The module loop** (mode N): a [`CommandParser`] plus the effects of commands on the
/// snapshot.
///
/// The snapshot ([`ModuleFrontend::Snapshot`]) is everything the parser of the next command
/// depends on (Lean's `ModuleParserState` with the elaborator's `Command.State`): an editor keeps
/// one per command and resumes from the one before an edit ([`crate::frontend::FrontendState`]
/// for the crate's driver). The parser itself reads only the context a snapshot gives
/// ([`ModuleFrontend::context`]).
pub trait ModuleFrontend: CommandParser {
    /// What is kept between two commands.
    type Snapshot: Clone + Send + Sync;

    /// The parser context of a snapshot (`pmctx`: environment, options, current namespace, open
    /// declarations).
    fn context(&self, snapshot: &Self::Snapshot) -> ParserModuleContext;

    /// The snapshot the first command is parsed in: the environment of the header's imports,
    /// the options given, root namespace, nothing open.
    fn after_header(&self, input: &InputContext, header: &CommandOutput) -> Effect<Self::Snapshot>;

    /// The snapshot after `command` (parsed in `snapshot`): the effect Lean's elaborator has on
    /// what the parser reads (rules C50-C57: scopes, namespaces, open declarations, options, new
    /// syntax, new namespaces). A command without such an effect gives the snapshot back
    /// unchanged.
    fn after_command(
        &self,
        input: &InputContext,
        snapshot: &Self::Snapshot,
        command: &CommandOutput,
    ) -> Effect<Self::Snapshot>;

    /// Parses a whole file: the header, then command after command, each in the snapshot the
    /// previous one left, up to and including the terminal command (the frontend loop of
    /// `Lean/Elab/Frontend.lean`).
    fn parse_module(&self, input: &InputContext) -> ModuleOutput {
        let header = self.parse_header(input);
        let Effect {
            mut snapshot,
            messages: header_messages,
        } = self.after_header(input, &header);
        let mut state = header.state;
        let mut commands = Vec::new();
        loop {
            let context = self.context(&snapshot);
            let output = self.parse_command(input, &context, &state);
            let terminal = is_terminal_command(&output.syntax);
            let next_state = output.state;
            let effect = if terminal {
                Effect {
                    snapshot: snapshot.clone(),
                    messages: Vec::new(),
                }
            } else {
                self.after_command(input, &snapshot, &output)
            };
            commands.push(ModuleCommand {
                context,
                start: state,
                output,
                effect_messages: effect.messages,
            });
            if terminal {
                break;
            }
            snapshot = effect.snapshot;
            state = next_state;
        }
        ModuleOutput {
            header,
            header_messages,
            commands,
        }
    }
}

/// The kind of the end-of-input command, `Lean.Parser.Command.eoi`.
pub fn eoi_kind() -> &'static Name {
    static KIND: OnceLock<Name> = OnceLock::new();
    KIND.get_or_init(|| Name::from_parts(&["Lean", "Parser", "Command", "eoi"]))
}

/// The kind of the `#exit` command, `Lean.Parser.Command.exit`.
pub fn exit_kind() -> &'static Name {
    static KIND: OnceLock<Name> = OnceLock::new();
    KIND.get_or_init(|| Name::from_parts(&["Lean", "Parser", "Command", "exit"]))
}

/// The kind of an `import` that is parsed as a command, `Lean.Parser.Command.import` (an
/// `import` after the header; Lean reports it and stops).
pub fn import_command_kind() -> &'static Name {
    static KIND: OnceLock<Name> = OnceLock::new();
    KIND.get_or_init(|| Name::from_parts(&["Lean", "Parser", "Command", "import"]))
}

/// `Lean.Parser.isTerminalCommand`: the command ends the file: `#exit`, a misplaced `import`,
/// or the end of input.
pub fn is_terminal_command(command: &Syntax) -> bool {
    command.is_of_kind(exit_kind())
        || command.is_of_kind(import_command_kind())
        || command.is_of_kind(eoi_kind())
}

/// `mkEOI pos` (`Lean/Parser/Module.lean`): the end-of-input command at `pos`: a node of kind
/// [`eoi_kind`] with one empty atom that has original source information with empty leading and
/// trailing whitespace at `pos`.
pub fn mk_eoi(pos: BytePos) -> Syntax {
    let atom = Syntax::atom(SourceInfo::original_token(pos, pos, pos), "");
    Syntax::mk_node(eoi_kind().clone(), vec![atom])
}

/// What kind of token a leaf of a syntax tree is, for consumers that want a classified token
/// stream (highlighting, the old pipeline's token-based passes).
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum LeafClass {
    /// An atom that reads like a word (`def`, `fun`, `at`): its text starts with a letter or
    /// `_`, possibly after `#` or `@`.
    Keyword,
    /// Any other atom (`:=`, `(`, `→`, `+`).
    Symbol,
    /// An identifier.
    Identifier,
    /// The atom of a literal node; the kind is that of the node (`num`, `str`, `char`,
    /// `scientific`, `name`, `interpolatedStrLitKind`, …).
    Literal(SyntaxNodeKind),
}

/// The item of a classified leaf iterator: one atom or identifier of a tree, in source order.
///
/// The iterator itself belongs to the consumers' side of the interface and is written with
/// [`Syntax::top_down`]; this type fixes what it yields. `missing` leaves and empty nodes yield
/// nothing; of a `choice` node only the first alternative is visited.
#[derive(Clone, Debug)]
pub struct Leaf<'a> {
    /// The classification.
    pub class: LeafClass,
    /// The text: the value of an atom, the raw text of an identifier.
    pub text: &'a str,
    /// The source information of the leaf.
    pub info: SourceInfo,
    /// The leaf itself.
    pub syntax: &'a Syntax,
}
