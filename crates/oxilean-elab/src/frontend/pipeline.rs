//! [`elaborate_source`]: parse, elaborate and check one source text.

use super::admitted::{name_bytes, push_admitted_diagnostics, DependencyCache};
use super::guards::{own_names, GuardState, Guards};
use super::kernel::pending_to_declaration;
use super::scopes::{context_variables, with_variables, ScopeKind, Scopes};
use super::tactics::{explained_by_steps, push_step_diagnostics, push_tactic_infos};
use super::timing::Stopwatch;
use super::types::{
    CommandKind, DeclElab, DeclStatus, DiagnosticCause, FileElab, FrontendOptions, LegacyPipeline,
    ParseErrorPolicy, Severity,
};
use crate::admit::{AdmitReason, AdmitReasons, AdmittedPart};
use crate::elab_decl::functions::prefix_name;
use crate::elab_decl::{
    elaborate_decl_located, elaborate_decl_traced_timed, is_tactic_failure, DeclElabError,
    PendingDecl,
};
use crate::info_tree::InfoTreeBuilder;
use crate::tactic::trace::faults::{self, TraceFault};
use oxilean_kernel::{check_declaration, Environment, Name};
use oxilean_parse::{
    Decl, Located, ParseError, ParseErrorKind, ParsedCommand, Parser, PositionMap, ScopeEvent,
    SortKind, Span, SurfaceExpr,
};

/// One item of the parsed file, in source order.
enum Item {
    /// A parsed command (boxed: a declaration is much larger than a parse error), with the
    /// reading guards that hold for it.
    Command(Box<Located<Decl>>, Guards),
    /// A parse error the run reports.
    ParseError(ParseError),
    /// The start of a `namespace` / `section` block (final pipeline only).
    Open(ScopeKind, String),
    /// The end of the innermost block.
    Close,
}

/// The items of the final pipeline: a `namespace` or `section` block becomes its opening, its
/// commands one by one (recursively) and its end. The legacy pipelines keep the block as one
/// command.
fn expand_blocks(items: Vec<Item>) -> Vec<Item> {
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        push_expanded(&mut out, item);
    }
    out
}

fn push_expanded(out: &mut Vec<Item>, item: Item) {
    let Item::Command(cmd, guards) = item else {
        out.push(item);
        return;
    };
    let Located { value, span } = *cmd;
    let (kind, name, decls) = match value {
        Decl::Namespace { name, decls } => (ScopeKind::Namespace, name, decls),
        Decl::SectionDecl { name, decls } => (ScopeKind::Section, name, decls),
        other => {
            out.push(Item::Command(
                Box::new(Located { value: other, span }),
                guards,
            ));
            return;
        }
    };
    out.push(Item::Open(kind, name));
    for inner in decls {
        push_expanded(out, Item::Command(Box::new(inner), guards));
    }
    out.push(Item::Close);
}

/// Parses, elaborates and kernel-checks every command of `source` in `env`.
///
/// - Every command is parsed with [`Parser::from_source`], so notation commands apply to the
///   rest of the file and every span is an offset into `source`.
/// - A parse error is reported and the parser skips one token and goes on (unless
///   [`FrontendOptions::stop_at_first_error`]).
/// - Every command is elaborated with [`elaborate_decl_located`]; an elaboration error is reported
///   at the expression it came from when the elaborator knows it, else at the command.
/// - With [`FrontendOptions::kernel_check`], every elaborated command goes through
///   [`check_declaration`]; with [`FrontendOptions::add_to_environment`] the accepted ones stay
///   in `env` for the commands after them.
/// - The info tree gets one `CommandInfo` root per command, at its byte range.
/// - Proofs that are not there are admitted as Lean admits them (see [`crate::admit`]): the
///   user's `sorry`, a failed proof after its errors are reported, and a tactic proof without a
///   proof term are `sorryAx` terms; the declaration is kernel-checked and added
///   ([`DeclStatus::Admitted`]) with Lean's warning or OxiLean's own diagnostic
///   ([`DiagnosticCause::UsesSorry`], [`DiagnosticCause::Unverified`]). An admitted declaration
///   does not stop a run that stops at the first error: it is no error, and it exists for the
///   commands after it. The legacy pipelines ([`FrontendOptions::legacy`]) keep their old
///   behaviour (no admitting session).
///
/// `env` is the caller's: build it with [`super::environment`] (the prelude and the std
/// helpers), or bring one. The function reads no file and writes nothing but `env`.
pub fn elaborate_source(source: &str, env: &mut Environment, opts: &FrontendOptions) -> FileElab {
    let total = Stopwatch::start(opts.timing);
    let positions = PositionMap::new(source);
    let _session = opts
        .legacy
        .is_none()
        .then(|| crate::admit::session::begin(opts.module_name.clone(), positions.clone()));
    let mut deps = DependencyCache::default();
    let mut out = FileElab {
        decls: Vec::new(),
        diagnostics: Vec::new(),
        info_trees: Vec::new(),
        positions,
        stopped_early: false,
        elapsed: None,
        term_info: opts.info_tree && opts.term_info,
    };
    crate::elaborate::missing_core::clear_file_gaps();
    crate::elaborate::resolve::clear_file_protected();
    let items = parse_items(source, opts);
    let items = if opts.legacy.is_none() {
        expand_blocks(items)
    } else {
        items
    };
    let mut scopes = Scopes::new();
    let mut builder = if opts.info_tree {
        InfoTreeBuilder::new()
    } else {
        InfoTreeBuilder::disabled()
    };
    if opts.info_tree && opts.term_info {
        builder.record_terms(source);
    }
    // The build executor parsed the whole file first and failed on its first parse error
    // before elaborating anything.
    let parse_first = opts.legacy == Some(LegacyPipeline::BuildStep)
        && items.iter().any(|i| matches!(i, Item::ParseError(_)));
    for item in items {
        if out.stopped_early {
            if let Item::Command(cmd, _) = item {
                let mut decl = new_decl(&out.positions, *cmd);
                decl.status = DeclStatus::NotReached;
                out.decls.push(decl);
            }
            continue;
        }
        match item {
            Item::Open(kind, name) => scopes.open(kind, &name),
            Item::Close => scopes.close(),
            Item::ParseError(err) => {
                push_parse_error(&mut out, err);
                if opts.stop_at_first_error {
                    out.stopped_early = true;
                }
            }
            Item::Command(cmd, guards) => {
                let mut decl = new_decl(&out.positions, *cmd);
                if parse_first {
                    decl.status = DeclStatus::NotReached;
                    out.decls.push(decl);
                    continue;
                }
                let index = out.decls.len();
                let watch = Stopwatch::start(opts.timing);
                if opts.info_tree {
                    builder.push_command_info(
                        decl.bytes.start,
                        decl.bytes.end,
                        decl.kind.keyword().to_string(),
                        decl.name.as_deref().map(Name::str),
                    );
                }
                let terms = builder.records_terms();
                if terms {
                    super::term_tree::begin_command(&mut builder, &decl, &out.positions);
                    crate::elaborate::term_info::install(std::mem::replace(
                        &mut builder,
                        InfoTreeBuilder::disabled(),
                    ));
                }
                // What the certificates of this command may rely on (see `crate::verdict`).
                let namespace = scopes.namespace();
                crate::verdict::install(crate::verdict::VerdictCx {
                    decl_names: own_names(&decl.surface, namespace.as_deref()),
                    body_namespace: body_namespace(&decl.surface, namespace.as_deref()),
                    namespace,
                    opened: scopes.opened(),
                    open_decls: scopes.open_decls(),
                    tail_unread: guards.tail_unread,
                    names_open: guards.names_open,
                    syntax_changed: guards.syntax_changed,
                });
                let failed = if opts.legacy.is_none() {
                    elaborate_scoped(
                        &mut out,
                        &mut decl,
                        index,
                        env,
                        opts,
                        &mut scopes,
                        &mut deps,
                    )
                } else {
                    let surface = decl.surface.clone();
                    let mut run = Run {
                        out: &mut out,
                        env,
                        opts,
                        deps: &mut deps,
                        unused_variables: Vec::new(),
                    };
                    run.elaborate_one(&mut decl, &surface, None, index)
                };
                if terms {
                    if let Some(b) = crate::elaborate::term_info::uninstall() {
                        builder = b;
                    }
                }
                if opts.info_tree {
                    if let Some(trace) = &decl.trace {
                        push_tactic_infos(&mut builder, &out.positions, trace);
                    }
                    if terms {
                        let first_error = out
                            .diagnostics
                            .iter()
                            .filter(|d| d.decl == Some(index) && d.severity == Severity::Error)
                            .min_by_key(|d| d.bytes.start)
                            .map(|d| &d.blame);
                        super::term_tree::end_command(
                            &mut builder,
                            &decl,
                            &out.positions,
                            env,
                            first_error,
                        );
                    }
                    builder.close_frame();
                }
                decl.elapsed = watch.elapsed();
                note_gap(&decl, &out.positions);
                note_protected(&decl, &out.positions, scopes.namespace().as_deref());
                out.decls.push(decl);
                if failed && opts.stop_at_first_error {
                    out.stopped_early = true;
                }
            }
        }
    }
    if parse_first {
        out.stopped_early = true;
    }
    crate::verdict::clear();
    out.info_trees = builder.finish();
    out.elapsed = total.elapsed();
    out
}

/// Notes a declaration written `protected` (Lean's name resolution does not reach it by an
/// atomic name through a namespace: `crate::elaborate::resolve`).
fn note_protected(decl: &DeclElab, positions: &PositionMap, namespace: Option<&str>) {
    let (Some(name), Some(at)) = (&decl.name, decl.name_bytes) else {
        return;
    };
    let Some(head) = positions.text().get(decl.bytes.start..at.start) else {
        return;
    };
    let protected = oxilean_parse::Lexer::new(head)
        .tokenize()
        .iter()
        .any(|t| matches!(&t.kind, oxilean_parse::tokens::TokenKind::Ident(m) if m == "protected"));
    if protected {
        let full = match (&decl.kernel_name, namespace) {
            (Some(k), _) => k.to_string(),
            (None, Some(ns)) => format!("{ns}.{name}"),
            (None, None) => name.clone(),
        };
        crate::elaborate::resolve::note_file_protected(&full);
    }
}

/// The namespace Lean elaborates a declaration in: the current one, extended by the prefix of
/// the declaration's written name (`def A.f` is `namespace A def f`; `_root_.f` keeps the current
/// one).
fn body_namespace(surface: &Decl, current: Option<&str>) -> Option<String> {
    let written = super::types::inner_decl(surface).name().unwrap_or_default();
    if written.starts_with("_root_.") {
        return current.map(str::to_string);
    }
    let prefix = written.rsplit_once('.').map(|(p, _)| p);
    match (current, prefix) {
        (Some(c), Some(p)) => Some(format!("{c}.{p}")),
        (Some(c), None) => Some(c.to_string()),
        (None, Some(p)) => Some(p.to_string()),
        (None, None) => None,
    }
}

/// Notes a declaration OxiLean did not add to the environment, so a later use of its name is
/// reported as the use of a declaration OxiLean did not elaborate, not as an unknown identifier
/// (see [`crate::elaborate::missing_core`]).
fn note_gap(decl: &DeclElab, positions: &PositionMap) {
    // An unsupported declaration is a gap even when its failed term was recovered as a sorry
    // and it was added: a name OxiLean does not find through it (`o.x` for its field) is
    // OxiLean's limit, not an unknown name (rule c of the names verdict).
    let added = matches!(
        decl.status,
        DeclStatus::Checked
            | DeclStatus::Admitted(_)
            | DeclStatus::Elaborated
            | DeclStatus::NoDeclaration
    );
    if added {
        // A checked declaration's type is Lean's: a certificate of distinct types may rest on
        // it (section 2.6 of the design).
        if let (DeclStatus::Checked, Some(name)) = (&decl.status, &decl.name) {
            crate::elaborate::missing_core::note_file_checked(name);
            // Its full name too (a declaration of a namespace), which the duplicate check asks.
            if let Some(full) = &decl.kernel_name {
                crate::elaborate::missing_core::note_file_checked(&full.to_string());
            }
        }
        return;
    }
    if let Some(name) = &decl.name {
        // The line of the declaration's own name (a doc comment or an attribute before it is
        // part of the command, but not where a reader looks for the declaration).
        let at = decl.name_bytes.map_or(decl.bytes.start, |b| b.start);
        let line = positions.byte_to_lsp(at).line as usize + 1;
        crate::elaborate::missing_core::note_file_gap(name, line);
    }
}

/// Parses the whole source into commands and the parse errors to report.
fn parse_items(source: &str, opts: &FrontendOptions) -> Vec<Item> {
    let mut items = Vec::new();
    let eof_markers = opts.legacy.map(LegacyPipeline::eof_markers).unwrap_or(&[]);
    let mut parser = Parser::from_source(source);
    // The final pipeline reads `namespace`, `section` and `end` as commands of their own, as
    // Lean does: a command of a scope that does not parse leaves the others in the scope.
    let flat = opts.legacy.is_none();
    parser.set_flat_scopes(flat);
    let mut guards = GuardState::default();
    // The scopes open at the parser's position (namespace component or `None` for a section),
    // so a command that does not parse is noted as a gap under its full name.
    let mut open_scopes: Vec<Option<String>> = Vec::new();
    while !parser.is_eof() {
        let mut declared: Vec<(String, Span)> = parser.peek_declared_name().into_iter().collect();
        declared.extend(parser.peek_mutual_names());
        let start = parser.peek_command_start();
        match parser.parse_command() {
            Ok(ParsedCommand::Decl(cmd)) => {
                let held = guards.command_parsed(&cmd);
                items.push(Item::Command(cmd, held));
            }
            Ok(ParsedCommand::Scope(ScopeEvent::Open { namespace, headers }, _)) => {
                guards.scope_parsed();
                let kind = if namespace {
                    ScopeKind::Namespace
                } else {
                    ScopeKind::Section
                };
                for header in headers {
                    open_scopes.push(namespace.then(|| header.clone()));
                    items.push(Item::Open(kind, header));
                }
            }
            Ok(ParsedCommand::Scope(ScopeEvent::Close { count }, _)) => {
                guards.scope_parsed();
                for _ in 0..count {
                    open_scopes.pop();
                }
                items.extend((0..count).map(|_| Item::Close));
            }
            Err(err) => {
                // The reading guards: R1 for the command before a failed text that is no
                // command, R2 and R3 for the rest of the file.
                if guards.attempt_failed(&start, !declared.is_empty(), err.span.line) {
                    let before = items.iter_mut().rev().find_map(|i| match i {
                        Item::Command(_, held) => Some(held),
                        _ => None,
                    });
                    if let Some(held) = before {
                        held.tail_unread.get_or_insert(err.span.line);
                    }
                }
                // A command that does not parse declares nothing; a later use of its name is
                // the use of a declaration OxiLean did not read, not an unknown identifier.
                let namespace: Vec<&str> =
                    open_scopes.iter().flatten().map(String::as_str).collect();
                for (name, span) in declared {
                    let full = match (namespace.is_empty(), name.strip_prefix("_root_.")) {
                        (_, Some(root)) => root.to_string(),
                        (true, None) => name,
                        (false, None) => format!("{}.{name}", namespace.join(".")),
                    };
                    crate::elaborate::missing_core::note_file_gap(&full, span.line);
                }
                let text = err.to_string();
                if eof_markers.iter().any(|m| text.contains(m)) {
                    break;
                }
                match opts.parse_error_policy() {
                    ParseErrorPolicy::SilentStop => break,
                    ParseErrorPolicy::ReportAndSkip => {
                        items.push(Item::ParseError(err));
                        // The command parsers stop at the offending token: skip it so the
                        // next attempt starts after it.
                        parser.advance();
                    }
                }
            }
        }
    }
    // A block comment that never ends stops the parser (`Parser::is_eof`); Lean reports
    // "unterminated comment" at the end of the input.
    if opts.legacy.is_none() && parser.at_unterminated_comment() {
        items.push(Item::ParseError(ParseError::new(
            ParseErrorKind::Other("unterminated comment".to_string()),
            end_of_input(source),
        )));
    }
    items
}

/// The empty span at the end of `source` (character offset, 1-based line and column).
fn end_of_input(source: &str) -> Span {
    let chars = source.chars().count();
    let line = 1 + source.matches('\n').count();
    let column = 1 + source.rsplit('\n').next().map_or(0, |l| l.chars().count());
    Span::new(chars, chars, line, column)
}

/// A [`DeclElab`] for a parsed command, before elaboration.
fn new_decl(positions: &PositionMap, cmd: Located<Decl>) -> DeclElab {
    let span = cmd.span.clone();
    let bytes = positions.span_to_bytes(&span);
    let range = positions.bytes_to_lsp(bytes);
    let tactic_blocks = cmd.value.tactic_blocks().into_iter().cloned().collect();
    let name_bytes = if faults::active(TraceFault::SelectionAtCommand) {
        Some(positions.span_to_bytes(&span))
    } else {
        name_bytes(positions, &span)
    };
    // An `example` has no name on any surface: the parser's key `_example_N` stays internal
    // (it names the kernel declaration and the trace).
    let name = if super::types::inner_decl(&cmd.value).is_example() {
        None
    } else {
        cmd.value.name().map(str::to_string)
    };
    DeclElab {
        name,
        kernel_name: None,
        kind: CommandKind::of(&cmd.value),
        span,
        bytes,
        range,
        ty: None,
        status: DeclStatus::NoDeclaration,
        tactic_blocks,
        surface: cmd.value,
        trace: None,
        name_bytes,
        admitted: Vec::new(),
        unverified_deps: Vec::new(),
        elapsed: None,
        left_out: false,
    }
}

/// Reports a parse error at the parser's position.
fn push_parse_error(out: &mut FileElab, err: ParseError) {
    let span = err.span.clone();
    let bytes = out.positions.span_to_bytes(&span);
    let range = out.positions.bytes_to_lsp(bytes);
    // The place is the diagnostic's range: the text carries no position of its own (Lean's
    // messages do not; `oxilean check` prints `file:line:col`, an editor the range).
    let body = err.message();
    out.diagnostics.push(crate::verdict::present_cause(
        DiagnosticCause::Parse(err),
        &body,
        crate::verdict::Place {
            decl: None,
            span,
            bytes,
            range,
            precise: true,
        },
    ));
}

/// Reports an error of the command `index` at `span` (or at the command when `None`): the
/// blame and the surface text come from [`crate::verdict::present_cause`]; `message` is the
/// error's own text.
pub(super) fn push_decl_error(
    out: &mut FileElab,
    decl: &DeclElab,
    index: usize,
    cause: DiagnosticCause,
    message: String,
    span: Option<Span>,
) {
    let precise = span.is_some();
    let span = span.unwrap_or_else(|| decl.span.clone());
    let bytes = out.positions.span_to_bytes(&span);
    let range = out.positions.bytes_to_lsp(bytes);
    out.diagnostics.push(crate::verdict::present_cause(
        cause,
        &message,
        crate::verdict::Place {
            decl: Some(index),
            span,
            bytes,
            range,
            precise,
        },
    ));
}

/// Elaborates one command of the final pipeline in `scopes`: `variable` and `open` add nothing
/// to the environment; any other command takes the section variables it uses and is declared
/// in the current namespace. Returns whether it raised an error.
fn elaborate_scoped(
    out: &mut FileElab,
    decl: &mut DeclElab,
    index: usize,
    env: &mut Environment,
    opts: &FrontendOptions,
    scopes: &mut Scopes,
    deps: &mut DependencyCache,
) -> bool {
    match &decl.surface {
        Decl::Variable { binders } => {
            let binders = binders.clone();
            check_variables(out, decl, index, env, scopes, &binders)
        }
        // `open` declares nothing; name resolution reads its open declarations (Lean's
        // `resolveGlobalName`, `crate::elaborate::resolve`).
        Decl::Open { path, names, extra } => {
            let mut opened = vec![path.join(".")];
            opened.extend(extra.more.iter().map(|p| p.join(".")));
            scopes.add_opens(&opened);
            scopes.add_open_decls(&opened, names, &extra.hiding, &extra.renaming, extra.scoped);
            decl.status = DeclStatus::NoDeclaration;
            false
        }
        // `universe u`: declares universe variables, no constant.
        Decl::Universe { .. } => {
            decl.status = DeclStatus::NoDeclaration;
            false
        }
        Decl::Include { omit, targets } => {
            let (omit, targets) = (*omit, targets.clone());
            super::commands::include_omit(out, decl, index, scopes, omit, &targets)
        }
        Decl::HashCmd { cmd, arg } => {
            let (cmd, arg) = (cmd.clone(), arg.clone());
            super::hash_commands::hash_command(out, decl, index, env, &cmd, &arg)
        }
        Decl::AttributeCommand { attrs, names } => {
            let (attrs, names) = (attrs.clone(), names.clone());
            super::commands::attribute_command(out, decl, index, env, scopes, &attrs, &names)
        }
        surface => {
            let (taken, keep) =
                context_variables(&scopes.variables(), &scopes.inclusions(), surface);
            crate::elaborate::term_info::set_section_context(scopes.section_context(&taken));
            let effective = with_variables(surface, taken);
            let namespace = scopes.namespace();
            if let (Some(ns), Some(name)) = (&namespace, &decl.name) {
                decl.name = Some(format!("{ns}.{name}"));
            }
            let mut run = Run {
                out,
                env,
                opts,
                deps,
                unused_variables: keep,
            };
            run.elaborate_one(decl, &effective, namespace.as_deref(), index)
        }
    }
}

/// A `variable` command: its binder types must elaborate (after the variables before them);
/// then they are in scope for the rest of the block. Nothing is added to the environment.
///
/// A binder without a type (`variable (p)`) is accepted, as Lean accepts it: its type is left
/// to the declarations that take it, which report it when they cannot determine it (Lean:
/// "Failed to infer type of binder `p`" at the use). While the types after it are checked here,
/// it stands for a type (`Type`).
fn check_variables(
    out: &mut FileElab,
    decl: &mut DeclElab,
    index: usize,
    env: &Environment,
    scopes: &mut Scopes,
    binders: &[oxilean_parse::Binder],
) -> bool {
    let mut telescope = scopes.variables();
    // The probe takes every variable before it: Lean's context holds them all.
    crate::elaborate::term_info::set_section_context(scopes.section_context(&telescope));
    telescope.extend(binders.iter().cloned());
    for binder in &mut telescope {
        if binder.ty.is_none() {
            binder.ty = Some(Box::new(Located::new(
                SurfaceExpr::Sort(SortKind::Type),
                decl.span.clone(),
            )));
        }
    }
    let probe = Decl::Axiom {
        name: "variable".to_string(),
        univ_params: Vec::new(),
        binders: telescope,
        ty: Located::new(SurfaceExpr::Sort(SortKind::Prop), decl.span.clone()),
        attrs: Vec::new(),
    };
    match crate::elaborate::term_info::armed(|| elaborate_decl_located(env, &probe)) {
        Ok(_) => {
            scopes.add_variables(binders);
            decl.status = DeclStatus::NoDeclaration;
            false
        }
        Err(located) => {
            // The variables of a `variable` command OxiLean did not elaborate are not in scope:
            // a later use of one is the use of a variable OxiLean did not elaborate, not an
            // unknown name (nor one Lean binds as an auto-bound implicit argument).
            let line = out.positions.byte_to_lsp(decl.bytes.start).line as usize + 1;
            for b in binders.iter().filter(|b| b.name != "_") {
                crate::elaborate::missing_core::note_file_gap(&b.name, line);
            }
            scopes.add_unelaborated_variables(binders);
            decl.status = if located.error.is_unsupported() {
                DeclStatus::Unsupported
            } else {
                DeclStatus::ElabError
            };
            let message = located.error.to_string();
            push_decl_error(
                out,
                decl,
                index,
                DiagnosticCause::Elaboration(located.error),
                message,
                located.span,
            );
            true
        }
    }
}

/// The duplicate-name error of `decl` (Lean's "`full` has already been declared", at the
/// name) when an earlier declaration of this file with the name `full` was checked, which
/// certifies it; returns whether it was reported. Otherwise the name in the environment is
/// OxiLean's (the environment may hold a constant Lean does not have) and nothing is
/// reported here.
fn duplicate_error(out: &mut FileElab, decl: &mut DeclElab, index: usize, full: &str) -> bool {
    let declared_here = crate::elaborate::missing_core::file_checked(full);
    let Ok(cert) = crate::verdict::certify_duplicate(declared_here) else {
        return false;
    };
    decl.status = DeclStatus::ElabError;
    let message = format!("`{full}` has already been declared");
    let error = DeclElabError::User(crate::verdict::UserError {
        cert,
        message: message.clone(),
        subject: None,
    });
    let span = decl.name_bytes.map(|b| out.positions.bytes_to_span(b));
    push_decl_error(
        out,
        decl,
        index,
        DiagnosticCause::Elaboration(error),
        message,
        span,
    );
    true
}

/// What one command's elaboration works with: the output so far, the environment, the
/// options, and the cache of the constants whose proofs were admitted.
struct Run<'a> {
    out: &'a mut FileElab,
    env: &'a mut Environment,
    opts: &'a FrontendOptions,
    deps: &'a mut DependencyCache,
    /// For each leading section variable of the command, whether its signature keeps it
    /// ([`context_variables`]); the others are removed after elaboration when the elaborated
    /// terms do not use them. Empty: nothing to remove.
    unused_variables: Vec<bool>,
}

impl Run<'_> {
    /// Elaborates `surface` (the command of `decl`, possibly with section variables added) and
    /// checks it, declaring it in `namespace` when given; returns whether it raised an error.
    fn elaborate_one(
        &mut self,
        decl: &mut DeclElab,
        surface: &Decl,
        namespace: Option<&str>,
        index: usize,
    ) -> bool {
        // A notation command has no kernel declaration: the parser has applied it to the rest
        // of the file.
        if matches!(surface, Decl::NotationDecl { .. }) {
            decl.status = DeclStatus::NoDeclaration;
            return false;
        }
        // Lean's `checkNotAlreadyDeclared` runs before the header is elaborated: a name an
        // earlier declaration of this file declared is the user's error at the name, and
        // nothing of the declaration is elaborated (no binder, no step, no goal).
        if self.opts.kernel_check {
            if let Some(full) = decl.name.clone() {
                let known = self.env.contains(&oxilean_kernel::Name::str(full.as_str()))
                    || self.env.contains(&oxilean_kernel::Name::from_str(&full));
                if known && duplicate_error(self.out, decl, index, &full) {
                    return true;
                }
            }
        }
        // D3: a `structure`, `class`, `inductive`, `instance`, `deriving instance` or `mutual`
        // block is a named outcome at its name, and nothing of it is elaborated or added.
        if let Some(error) = structure_like_error(surface, decl.name.as_deref()) {
            decl.status = DeclStatus::Unsupported;
            let message = error.to_string();
            let span = decl.name_bytes.map(|b| self.out.positions.bytes_to_span(b));
            push_decl_error(
                self.out,
                decl,
                index,
                DiagnosticCause::Elaboration(error),
                message,
                span,
            );
            return true;
        }
        let (out, env, opts) = (&mut *self.out, &mut *self.env, self.opts);
        // A note left by an earlier command does not belong to this one.
        let _ = crate::admit::session::take_orphaned();
        let result = if opts.trace_tactics {
            let trace_name = decl
                .name
                .clone()
                .or_else(|| decl.surface.name().map(str::to_string))
                .unwrap_or_else(|| format!("_{}_{index}", decl.kind.keyword()));
            let (result, trace) = crate::elaborate::term_info::armed(|| {
                elaborate_decl_traced_timed(env, surface, &trace_name, opts.timing)
            });
            if trace.steps.is_empty() {
                result
            } else {
                // Statement first (R3-E8): no step and no goal on a statement OxiLean could
                // not elaborate or its kernel rejects.
                match super::recover::statement_check(env, surface) {
                    Ok(()) => {
                        push_step_diagnostics(out, index, &trace);
                        decl.trace = Some(trace);
                        result
                    }
                    Err(statement) => Err(statement),
                }
            }
        } else {
            crate::elaborate::term_info::armed(|| elaborate_decl_located(env, surface))
        };
        let mut recovered_here = false;
        // Stopped by a construct OxiLean does not elaborate yet (the missing elaborator core, a
        // constant of Lean's library, a notation the prelude lacks): the status is
        // `unsupported`, with the sentence that names the construct, never the user's error.
        let mut unsupported_here = false;
        let pending = match result {
            Ok(p) => p,
            Err(mut located) => {
                if let Some(e) = super::recover::auto_bound_implicit(surface, &located) {
                    located.error = DeclElabError::Elab(e);
                }
                // Planted fault: a named outcome charged to the user without evidence.
                if located.error.is_unsupported()
                    && faults::active(TraceFault::UnsupportedDeclAsError)
                {
                    if let Some(cert) = crate::verdict::forged_certificate() {
                        located.error = DeclElabError::User(crate::verdict::UserError {
                            cert,
                            message: located.error.to_string(),
                            subject: None,
                        });
                    }
                }
                unsupported_here = located.error.is_unsupported();
                decl.status = if unsupported_here {
                    DeclStatus::Unsupported
                } else {
                    DeclStatus::ElabError
                };
                // A proof whose `by` blocks failed: the failing steps are its diagnostics
                // already.
                let explained = decl.trace.as_ref().is_some_and(explained_by_steps);
                let fault = faults::active(TraceFault::ExplainedErrorReportedAgain);
                if explained && is_tactic_failure(&located.error) && !fault {
                    return true;
                }
                let message = located.error.to_string();
                let recovered = super::recover::recover(env, surface, &located, &out.positions);
                let further = if unsupported_here {
                    Vec::new()
                } else {
                    super::recover::further_header_errors(env, surface, &located)
                };
                push_decl_error(
                    out,
                    decl,
                    index,
                    DiagnosticCause::Elaboration(located.error),
                    message,
                    located.span,
                );
                for more in further {
                    let message = more.error.to_string();
                    push_decl_error(
                        out,
                        decl,
                        index,
                        DiagnosticCause::Elaboration(more.error),
                        message,
                        more.span,
                    );
                }
                // Lean's `exceptionToSorry`: the failed term is a synthetic sorry and the
                // declaration is still added (see `super::recover`).
                match recovered {
                    Some(p) => {
                        recovered_here = true;
                        p
                    }
                    None => return true,
                }
            }
        };
        let pending = match namespace {
            Some(ns) => prefix_name(pending, ns),
            None => pending,
        };
        let pending = super::scopes::drop_unused_variables(pending, &self.unused_variables);
        decl.kernel_name = Some(pending.name().clone());
        decl.ty = Some(pending_type(&pending).clone());
        // Without an admitting session (the legacy pipelines) a placeholder is an error: the
        // command fails, as it did when a placeholder was the bare constant `sorry` the kernel
        // rejected.
        if !crate::admit::session::is_open() {
            let mut what: Vec<crate::admit::Placeholder> = std::iter::once(pending_type(&pending))
                .chain(pending_value(&pending))
                .flat_map(crate::admit::sorries_in)
                .filter_map(|v| v.placeholder)
                .collect();
            what.sort();
            what.dedup();
            if !what.is_empty() {
                decl.status = DeclStatus::Unsupported;
                let cause = super::admitted::UnimplementedPart {
                    what,
                    at: Vec::new(),
                };
                let message = cause.to_string();
                push_decl_error(
                    out,
                    decl,
                    index,
                    DiagnosticCause::Unimplemented(cause),
                    message,
                    None,
                );
                return true;
            }
        }
        // The type or value holds the failed-term sorry of an earlier declaration that is
        // OxiLean's named outcome (`def p0 : Pair2 := …` after a `structure Pair2` OxiLean did
        // not elaborate, added as `p0 : sorry`): Lean has no error there, so the copy is not
        // the user's `sorry` but the use of a declaration OxiLean did not elaborate.
        if !recovered_here {
            if let Some(limit) = copied_gap_sorry(out, &pending) {
                decl.status = DeclStatus::Unsupported;
                let error = DeclElabError::Limit(limit);
                let message = error.to_string();
                let span = decl.name_bytes.map(|b| out.positions.bytes_to_span(b));
                push_decl_error(
                    out,
                    decl,
                    index,
                    DiagnosticCause::Elaboration(error),
                    message,
                    span,
                );
                return true;
            }
        }
        let (reasons, parts) = admitted_parts(&pending, recovered_here);
        if !opts.kernel_check {
            decl.status = if unsupported_here {
                DeclStatus::Unsupported
            } else {
                DeclStatus::Elaborated
            };
            return unsupported_here;
        }
        let used = pending_value(&pending)
            .into_iter()
            .chain(std::iter::once(pending_type(&pending)))
            .cloned()
            .collect::<Vec<_>>();
        let own = pending.name().clone();
        // A name already in the environment (`checkNotAlreadyDeclared`): the user's error when
        // an earlier declaration of this file with that name was checked (Lean has it too),
        // reported as Lean reports it, at the name; otherwise the kernel's rejection below is
        // OxiLean's limit (the environment may hold a constant Lean does not have).
        if env.contains(&own) && duplicate_error(out, decl, index, &own.to_string()) {
            return true;
        }
        // An aborted `all_goals` dropped goals an earlier run left, and nothing proves them:
        // Lean's kernel rejects the declaration ("declaration has metavariables") and does not
        // add it. The steps' errors stand; the declaration is a named outcome, left out.
        if crate::admit::session::take_orphaned() {
            decl.status = DeclStatus::Unsupported;
            decl.left_out = true;
            let what = match decl.name.as_deref() {
                Some(n) => format!("`{}`", oxilean_parse::lean_name::to_lean_string(n)),
                None => "this declaration".to_string(),
            };
            let error = DeclElabError::Limit(crate::verdict::Limit::new(
                crate::verdict::LimitKind::CouldNotCheck,
                format!(
                    "OxiLean could not check {what}: an `all_goals` that failed dropped the \
                     goals an earlier run of it left, and nothing proves them; Lean's kernel \
                     rejects such a declaration (\"declaration has metavariables\")"
                ),
            ));
            let message = error.to_string();
            let span = decl.name_bytes.map(|b| out.positions.bytes_to_span(b));
            push_decl_error(
                out,
                decl,
                index,
                DiagnosticCause::Elaboration(error),
                message,
                span,
            );
            return true;
        }
        // Lean's compiler, which OxiLean does not have, rejects a definition not written
        // `noncomputable` whose code needs a constant without executable code: such a
        // declaration is a named outcome, never `checked`, and it stays out of the environment
        // as Lean leaves it out.
        if !unsupported_here && reasons.is_empty() {
            let text = out.positions.text();
            if let Some(constant) =
                super::compiler::codeless_use(env, &out.decls, text, decl, &pending)
            {
                decl.status = DeclStatus::Unsupported;
                decl.left_out = true;
                let sentence = super::compiler::codeless_sentence(decl.name.as_deref(), &constant);
                let error = DeclElabError::Limit(crate::verdict::Limit::new(
                    crate::verdict::LimitKind::CouldNotCheck,
                    sentence,
                ));
                let message = error.to_string();
                let span = decl.name_bytes.map(|b| out.positions.bytes_to_span(b));
                push_decl_error(
                    out,
                    decl,
                    index,
                    DiagnosticCause::Elaboration(error),
                    message,
                    span,
                );
                return true;
            }
        }
        let kernel_decl = pending_to_declaration(pending);
        // Planted faults: an admitted declaration (or one whose term failed) is checked but not
        // added.
        let keep_out = (!reasons.is_empty() && faults::active(TraceFault::AdmittedNotAdded))
            || (reasons.elab_error && faults::active(TraceFault::FailedDeclNotAdded));
        let result = if opts.add_to_environment && !keep_out {
            check_declaration(env, kernel_decl)
        } else {
            // Check against a copy, so the command does not stay in the environment.
            let mut scratch = env.clone();
            check_declaration(&mut scratch, kernel_decl)
        };
        match result {
            Ok(()) => {
                let refs: Vec<&oxilean_kernel::Expr> = used.iter().collect();
                decl.unverified_deps = self.deps.unverified_uses(self.env, &own, &refs);
                let out = &mut *self.out;
                if unsupported_here {
                    // Declared (its failed term is a synthetic sorry, so later commands can use
                    // it), but not elaborated: the status says so.
                    decl.status = DeclStatus::Unsupported;
                } else if reasons.is_empty() {
                    decl.status = DeclStatus::Checked;
                } else {
                    decl.status = DeclStatus::Admitted(reasons);
                    decl.admitted = parts.clone();
                    push_admitted_diagnostics(out, decl, index, reasons, &parts);
                    if reasons.proof_failed
                        && faults::active(TraceFault::ExplainedErrorReportedAgain)
                    {
                        let message = format!(
                            "the proof of '{}' has tactic errors",
                            decl.name.as_deref().unwrap_or_default()
                        );
                        let error = match crate::verdict::forged_certificate() {
                            Some(cert) => DeclElabError::User(crate::verdict::UserError {
                                cert,
                                message: message.clone(),
                                subject: None,
                            }),
                            None => DeclElabError::not_elaborated(message.clone()),
                        };
                        push_decl_error(
                            out,
                            decl,
                            index,
                            DiagnosticCause::Elaboration(error),
                            message,
                            None,
                        );
                    }
                }
                out.diagnostics
                    .iter()
                    .any(|d| d.decl == Some(index) && d.severity == Severity::Error)
            }
            // The kernel boundary (D4 of the design): OxiLean's kernel rejected the term the
            // legacy elaborator built, and no certificate was found on the way. Lean may
            // accept the declaration: a named outcome at its name, in words, without any
            // expression of the kernel.
            Err(err) => {
                let out = &mut *self.out;
                decl.status = DeclStatus::Unsupported;
                let limit = crate::verdict::kernel::kernel_rejected(decl.name.as_deref(), &err);
                let span = decl.name_bytes.map(|b| out.positions.bytes_to_span(b));
                push_decl_error(
                    out,
                    decl,
                    index,
                    DiagnosticCause::Kernel(err),
                    limit.what,
                    span,
                );
                true
            }
        }
    }
}

/// The named outcome "uses `X` (line N)" when the type or value of `pending` holds the
/// failed-term sorry ([`AdmitReason::ElabError`]) of an earlier declaration `X` of `out` that is
/// `unsupported` (OxiLean's limit, not an error of Lean).
fn copied_gap_sorry(out: &FileElab, pending: &PendingDecl) -> Option<crate::verdict::Limit> {
    if !crate::admit::session::is_open() {
        return None;
    }
    std::iter::once(pending_type(pending))
        .chain(pending_value(pending))
        .flat_map(|e| crate::admit::reasons_of(e).1)
        .filter(|p| p.reason == AdmitReason::ElabError)
        .filter_map(|p| p.bytes)
        .find_map(|b| {
            let origin = out
                .decls
                .iter()
                .find(|d| d.bytes.start <= b.start && b.end <= d.bytes.end)?;
            if origin.status != DeclStatus::Unsupported {
                return None;
            }
            crate::verdict::names::gap_use(origin.name.as_deref()?)
        })
}

/// The admitted parts of an elaborated declaration (its type and value), with the planted
/// faults of the admitted gates applied.
/// The admitted parts of `pending` and their reasons. `recovered`: the declaration is the one
/// [`super::recover`] made after its own term failed. Otherwise a failed-term sorry in it was
/// copied from another declaration (`theorem uses_h : h = h` after `def h (x : BarType)`, whose
/// type is the sorry): Lean warns "declaration uses `sorry`" there (checked with real Lean
/// 4.37, `j3b_binder.out`), so it counts as a use of `sorry`, not as this declaration's error.
fn admitted_parts(pending: &PendingDecl, recovered: bool) -> (AdmitReasons, Vec<AdmittedPart>) {
    if !crate::admit::session::is_open() {
        return (AdmitReasons::default(), Vec::new());
    }
    let mut reasons = AdmitReasons::default();
    let mut parts = Vec::new();
    for e in std::iter::once(pending_type(pending)).chain(pending_value(pending)) {
        let (_, p) = crate::admit::reasons_of(e);
        parts.extend(p);
    }
    for p in &mut parts {
        if p.reason == AdmitReason::ElabError && !recovered {
            p.reason = AdmitReason::UserSorry;
        }
        reasons.insert(p.reason);
    }
    // Planted faults: the user's `sorry` taken for an unverified proof; an unverified proof
    // taken for a checked one.
    if faults::active(TraceFault::UserSorryAsUnverified) && reasons.user_sorry {
        reasons.user_sorry = false;
        reasons.without_term = true;
        for p in &mut parts {
            if p.reason == AdmitReason::UserSorry {
                p.reason = AdmitReason::TacticWithoutTerm;
            }
        }
    }
    if faults::active(TraceFault::UnverifiedAsChecked) {
        reasons.without_term = false;
        parts.retain(|p| p.reason != AdmitReason::TacticWithoutTerm);
    }
    (reasons, parts)
}

/// The value (proof, body) of a pending declaration, when it has one.
fn pending_value(pending: &PendingDecl) -> Option<&oxilean_kernel::Expr> {
    match pending {
        PendingDecl::Definition { val, .. } | PendingDecl::Opaque { val, .. } => Some(val),
        PendingDecl::Theorem { proof, .. } => Some(proof),
        PendingDecl::Axiom { .. } | PendingDecl::Inductive { .. } => None,
    }
}

/// The elaborated type of a pending declaration.
fn pending_type(pending: &PendingDecl) -> &oxilean_kernel::Expr {
    match pending {
        PendingDecl::Definition { ty, .. }
        | PendingDecl::Theorem { ty, .. }
        | PendingDecl::Axiom { ty, .. }
        | PendingDecl::Inductive { ty, .. }
        | PendingDecl::Opaque { ty, .. } => ty,
    }
}

/// The named outcome of a declaration OxiLean does not elaborate at all (decision D3, see
/// [`crate::elab_decl::structure_like_outcome`]), declared under the full name `full`. An
/// `instance` of a class this file declares says that it uses the class, at the class's own
/// line, as every other use of a declaration OxiLean did not elaborate does.
fn structure_like_error(surface: &Decl, full: Option<&str>) -> Option<DeclElabError> {
    let inner = match surface {
        Decl::Attribute { decl, .. } => &decl.value,
        other => other,
    };
    if let Decl::InstanceDecl { class_name, .. } = inner {
        if let Some(limit) = crate::verdict::names::gap_use(class_name) {
            return Some(DeclElabError::Limit(limit));
        }
    }
    crate::elab_decl::structure_like_outcome(surface, full)
}
