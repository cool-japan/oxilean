//! Unit tests of the `api` module: the module loop over a stand-in parser, and the small types.

use super::*;
use crate::parser::EmptyEnv;
use std::sync::Arc;

/// A stand-in for the parser: a "command" is one line; a line `namespace X` changes the current
/// namespace of the snapshot; `#exit` ends the file.
struct Lines;

fn line_at(input: &InputContext, pos: BytePos) -> (&str, BytePos) {
    let rest = input.extract(pos, input.end_pos());
    match rest.find('\n') {
        Some(len) => (&rest[..len], pos.offset_by(len + 1)),
        None => (rest, input.end_pos()),
    }
}

impl CommandParser for Lines {
    fn parse_header(&self, _input: &InputContext) -> CommandOutput {
        let header = Syntax::mk_node(Name::dotted("Lean.Parser.Module.header"), Vec::new());
        CommandOutput {
            syntax: header,
            state: ModuleParserState::default(),
            messages: Vec::new(),
            gap: None,
            deepest: 0,
        }
    }

    fn parse_command(
        &self,
        input: &InputContext,
        context: &ParserModuleContext,
        state: &ModuleParserState,
    ) -> CommandOutput {
        if input.at_end(state.pos) {
            return CommandOutput {
                syntax: mk_eoi(state.pos),
                state: *state,
                messages: Vec::new(),
                gap: None,
                deepest: 0,
            };
        }
        let (line, next) = line_at(input, state.pos);
        let info = SourceInfo::original_token(state.pos, state.pos.offset_by(line.len()), next);
        let kind = if line == "#exit" {
            exit_kind().clone()
        } else {
            Name::mk_simple("line")
        };
        let mut messages = Vec::new();
        if line.starts_with('!') {
            let text = format!("bad line in '{}'", context.curr_namespace);
            messages.push(Message::error(
                input.file_name(),
                input.file_map(),
                state.pos,
                Some(next),
                text,
            ));
        }
        let syntax = Syntax::mk_node(kind, vec![Syntax::atom(info, line)]);
        let state = ModuleParserState {
            pos: next,
            recovering: !messages.is_empty(),
            leading_start_pos: None,
        };
        CommandOutput {
            syntax,
            state,
            messages,
            gap: None,
            deepest: 0,
        }
    }
}

impl ModuleFrontend for Lines {
    type Snapshot = ParserModuleContext;

    fn context(&self, snapshot: &ParserModuleContext) -> ParserModuleContext {
        snapshot.clone()
    }

    fn after_header(
        &self,
        _input: &InputContext,
        _header: &CommandOutput,
    ) -> Effect<ParserModuleContext> {
        Effect {
            snapshot: ParserModuleContext::new(Arc::new(EmptyEnv)),
            messages: Vec::new(),
        }
    }

    fn after_command(
        &self,
        _input: &InputContext,
        context: &ParserModuleContext,
        command: &CommandOutput,
    ) -> Effect<ParserModuleContext> {
        let text = command.syntax.get_arg(0).get_atom_val();
        match text.strip_prefix("namespace ") {
            Some(ns) => Effect {
                snapshot: ParserModuleContext {
                    curr_namespace: Name::dotted(ns),
                    ..context.clone()
                },
                messages: Vec::new(),
            },
            None => Effect {
                snapshot: context.clone(),
                messages: Vec::new(),
            },
        }
    }
}

#[test]
fn module_loop_threads_state_and_snapshots() {
    let input = InputContext::new("a\nnamespace N\n!b\nc", "m.lean");
    let module = Lines.parse_module(&input);
    let texts: Vec<&str> = module
        .commands
        .iter()
        .map(|c| c.output.syntax.get_arg(0).get_atom_val())
        .collect();
    assert_eq!(texts, ["a", "namespace N", "!b", "c", ""]);
    assert!(module
        .commands
        .last()
        .is_some_and(|c| c.output.syntax.is_of_kind(eoi_kind())));
    // Each command is parsed in the snapshot its predecessor left.
    let namespaces: Vec<String> = module
        .commands
        .iter()
        .map(|c| c.context.curr_namespace.to_string())
        .collect();
    assert_eq!(namespaces, ["[anonymous]", "[anonymous]", "N", "N", "N"]);
    let starts: Vec<usize> = module
        .commands
        .iter()
        .map(|c| c.start.pos.byte_idx())
        .collect();
    assert_eq!(starts, [0, 2, 14, 17, 18]);
    assert!(module.commands[3].start.recovering && !module.commands[2].start.recovering);
    // Messages come out in file order, with Lean's positions.
    let messages: Vec<String> = module.messages().map(ToString::to_string).collect();
    assert_eq!(messages, ["m.lean:3:0: error: bad line in 'N'"]);
    let message = module.messages().next().expect("one message");
    assert_eq!(message.end_position, Some(Position { line: 4, column: 0 }));
    // Resuming: the third command again, from its stored state and snapshot.
    let again = Lines.parse_command(
        &input,
        &module.commands[2].context,
        &module.commands[2].start,
    );
    assert!(again.syntax.struct_eq(&module.commands[2].output.syntax));
    assert_eq!(again.messages, module.commands[2].output.messages);
}

#[test]
fn terminal_commands_end_the_loop() {
    let input = InputContext::new("a\n#exit\nnamespace N\n", "m.lean");
    let module = Lines.parse_module(&input);
    assert_eq!(module.commands.len(), 2, "nothing after #exit is parsed");
    assert!(is_terminal_command(&module.commands[1].output.syntax));
    assert!(module.commands[1].effect_messages.is_empty());
    assert!(
        Lines
            .parse_module(&InputContext::new("", "e.lean"))
            .commands
            .len()
            == 1
    );
    assert!(is_terminal_command(&Syntax::mk_node(
        import_command_kind().clone(),
        Vec::new()
    )));
    assert!(!is_terminal_command(&Syntax::mk_node(
        Name::mk_simple("line"),
        Vec::new()
    )));
    assert!(!is_terminal_command(&Syntax::Missing));
}

#[test]
fn small_types() {
    let eoi = mk_eoi(BytePos::new(7));
    assert_eq!(eoi.get_kind().to_string(), "Lean.Parser.Command.eoi");
    assert_eq!(eoi.get_arg(0).get_atom_val(), "");
    assert_eq!(eoi.get_pos(false), Some(BytePos::new(7)));
    assert_eq!(eoi.get_trailing_size(), 0);
    assert_eq!(
        ModuleParserState::default().leading_start_pos,
        Some(BytePos::ZERO)
    );
    let map = FileMap::of_string("ab\ncd");
    let mut message = Message::error(
        "f.lean",
        &map,
        BytePos::new(4),
        None,
        "expected term".to_owned(),
    );
    assert_eq!(message.to_string(), "f.lean:2:1: error: expected term");
    message.severity = Severity::Warning;
    assert_eq!(message.to_string(), "f.lean:2:1: warning: expected term");
    message.severity = Severity::Information;
    assert_eq!(message.to_string(), "f.lean:2:1: expected term");
    let atom = Syntax::mk_atom("def");
    let leaf = Leaf {
        class: LeafClass::Keyword,
        text: atom.get_atom_val(),
        info: SourceInfo::None,
        syntax: &atom,
    };
    assert_eq!((leaf.class.clone(), leaf.text), (LeafClass::Keyword, "def"));
    assert_ne!(
        LeafClass::Literal(crate::syntax::kinds::num_lit().clone()),
        LeafClass::Symbol
    );
    assert_ne!(LeafClass::Identifier, LeafClass::Symbol);
}
