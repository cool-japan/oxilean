//! The core tables (D5): OxiLean's builtin tokens and Lean core's term-level
//! notation commands, read from `core_notations.lean` (verbatim Lean source,
//! Apache-2.0, see the header of that file) through the command reader when
//! the core environment is first built.

use std::sync::{Arc, OnceLock};

use super::env::SyntaxEnv;
use super::reader::read_command;
use super::types::{
    prio, Atom, Expansion, NotationDef, NotationError, NotationItem, NotationKind, NotationScope,
    Origin, ReadCommand, TreeShape,
};
use crate::tokens::keys::FIXED_LEXEMES;

/// Lean core's term-level notation commands (Lean v4.37.0-rc1).
pub const CORE_NOTATIONS: &str = include_str!("core_notations.lean");

/// The core notations that produce the tree OxiLean's parser built for its
/// operators before notations were table-driven, with the head name of that
/// tree: `App(App(Var(head), a), b)` for the binary ones, `App(Var(head), a)`
/// for the prefix ones. Every other notation produces a
/// `SurfaceExpr::Notation` node. The heads are OxiLean's, not Lean's
/// expansions: `!=` and `!` keep the heads `Ne` and `Not` that the old parser
/// gave them (Lean expands them to `bne` and `not`).
pub const LEGACY_HEADS: &[(&str, &str)] = &[
    ("term_+_", "+"),
    ("term_-_", "-"),
    ("term_*_", "*"),
    ("term_/_", "/"),
    ("term_%_", "%"),
    ("term_^_", "^"),
    ("term_&&_", "&&"),
    ("term_||_", "||"),
    ("term_\u{2227}_", "And"),
    ("term_\u{2228}_", "Or"),
    ("term_\u{2194}_", "Iff"),
    ("term_=_", "Eq"),
    ("term_\u{2260}_", "Ne"),
    ("term_!=_", "Ne"),
    ("term_<_", "Lt"),
    ("term_\u{2264}_", "Le"),
    ("term_<=_", "Le"),
    ("term_>_", "Gt"),
    ("term_\u{2265}_", "Ge"),
    ("term_>=_", "Ge"),
    ("term\u{00AC}_", "Not"),
    ("term!_", "Not"),
    ("term-_", "Neg"),
];

/// Tokens of Lean's builtin term forms and core macros that OxiLean's term parser reads by
/// hand (not through a notation command): `Σ` / `Σ'` (`Init/NotationExtra.lean:91-92`, read
/// by `parser_impl::types::quantifiers`).
pub const BUILTIN_FORM_TOKENS: &[&str] = &["\u{03A3}", "\u{03A3}'"];

/// A core command the reader did not register.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// `file:line` of the command in Lean's sources.
    pub at: String,
    /// Why it was not registered.
    pub error: NotationError,
}

struct CoreBuild {
    env: SyntaxEnv,
    skipped: Vec<Skipped>,
}

fn build() -> CoreBuild {
    let mut env = SyntaxEnv::empty();
    for (lexeme, _) in FIXED_LEXEMES {
        env.add_builtin_token(lexeme);
    }
    for token in BUILTIN_FORM_TOKENS {
        env.add_builtin_token(token);
    }
    let mut skipped = Vec::new();
    // The number of scope levels each open `namespace` line pushed (one per
    // component of its name).
    let mut opened: Vec<usize> = Vec::new();
    for block in core_blocks() {
        match block {
            CoreLine::Namespace(ns) => {
                opened.push(ns.split('.').count());
                env.enter_namespace(&ns);
            }
            CoreLine::End => env.exit_scopes(opened.pop().unwrap_or(1)),
            CoreLine::Command { file, line, text } => {
                let at = format!("{file}:{line}");
                match read_command(&text, Origin::Core { file, line }) {
                    Ok(ReadCommand::Notation(def)) => {
                        let mut def = (*def).clone();
                        if let Some((_, head)) = LEGACY_HEADS.iter().find(|(n, _)| *n == def.name) {
                            def.shape = TreeShape::Legacy((*head).to_string());
                        }
                        env.declare(Arc::new(def));
                    }
                    Err(error) => skipped.push(Skipped { at, error }),
                }
            }
        }
    }
    for def in builtin_forms() {
        env.declare(Arc::new(def));
    }
    CoreBuild {
        env: env.frozen(),
        skipped,
    }
}

/// Lean's builtin term forms that OxiLean's term parser reads through the notation tables
/// (with Lean's precedences), without an expansion ([`Expansion::Builtin`]):
///
/// - `subst` (`Lean/Parser/Term.lean:1110`): `trailing_parser:75 " ▸ " >> termParser 75`, the
///   left-hand side at any precedence (`h ▸ e`, right-nested: `h₁ ▸ h₂ ▸ e`).
fn builtin_forms() -> Vec<NotationDef> {
    vec![NotationDef::new(
        Some("subst".to_string()),
        NotationKind::Notation,
        75,
        vec![
            NotationItem::Term {
                name: "h".to_string(),
                prec: 0,
            },
            NotationItem::Atom(Atom::new(" \u{25B8} ")),
            NotationItem::Term {
                name: "e".to_string(),
                prec: 75,
            },
        ],
        Expansion::Builtin("Lean.Parser.Term.subst".to_string()),
        prio::DEFAULT,
        NotationScope::Global,
        Origin::Core {
            file: "Lean/Parser/Term.lean".to_string(),
            line: 1110,
        },
    )]
}

fn core_build() -> &'static CoreBuild {
    static CORE: OnceLock<CoreBuild> = OnceLock::new();
    CORE.get_or_init(build)
}

/// The core environment.
pub(crate) fn core_env() -> &'static SyntaxEnv {
    &core_build().env
}

/// The core commands that were not registered, with the reason.
pub fn core_skipped() -> &'static [Skipped] {
    &core_build().skipped
}

/// A unit of the core file.
enum CoreLine {
    Namespace(String),
    End,
    Command {
        file: String,
        line: usize,
        text: String,
    },
}

/// Split the core file: `namespace X` / `end X` lines, and commands, each
/// introduced by a `-- file:first-last` line and running to the next such
/// line, namespace line or end line.
fn core_blocks() -> Vec<CoreLine> {
    let mut out = Vec::new();
    let mut current: Option<(String, usize, String)> = None;
    let flush = |current: &mut Option<(String, usize, String)>, out: &mut Vec<CoreLine>| {
        if let Some((file, line, text)) = current.take() {
            out.push(CoreLine::Command {
                file,
                line,
                text: text.trim().to_string(),
            });
        }
    };
    for raw in CORE_NOTATIONS.lines() {
        if let Some(ns) = raw.strip_prefix("namespace ") {
            flush(&mut current, &mut out);
            out.push(CoreLine::Namespace(ns.trim().to_string()));
        } else if raw.starts_with("end ") || raw == "end" {
            flush(&mut current, &mut out);
            out.push(CoreLine::End);
        } else if let Some(pos) = raw.strip_prefix("-- ").and_then(source_position) {
            flush(&mut current, &mut out);
            current = Some((pos.0, pos.1, String::new()));
        } else if let Some((_, _, text)) = current.as_mut() {
            text.push_str(raw);
            text.push('\n');
        }
    }
    flush(&mut current, &mut out);
    out
}

/// `Init/Notation.lean:12-14` → (`Init/Notation.lean`, 12).
fn source_position(s: &str) -> Option<(String, usize)> {
    let (file, range) = s.rsplit_once(':')?;
    if !file.ends_with(".lean") {
        return None;
    }
    let first = range.split('-').next()?.parse().ok()?;
    Some((file.to_string(), first))
}
