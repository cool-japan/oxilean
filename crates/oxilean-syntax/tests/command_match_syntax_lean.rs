//! **`match` on syntax quotations against real Lean** (wave W11, step S4e, entry 1 (a)):
//! [`SyntaxMatch`] ports `getHeadInfo`, `compileStxMatch` and `deduplicate`
//! (`Lean/Elab/Quotation.lean`, lines 262-590), and these fixtures show, command by command,
//! which alternative of a file's own `macro_rules` real Lean ran.
//!
//! The fixtures (`tests/fixtures/command/match_syntax/`, toolchain imports only; generator
//! `handover/w11-s4e-work/match1/gen-match1.sh` of the corpus directory): every alternative
//! of a `macro_rules` expands to `#print "armK"` for its position K, so Lean's output names
//! the alternative that ran; a use that no alternative matches ends in Lean's "elaboration
//! function for `k` has not been implemented". They cover identifier and literal patterns
//! (exact checks), typed antiquotations of node kinds (`$x:ident`, `$x:num`, `$x:str`: kind
//! checks) and of categories (`$x`, `$x:term`: unconditional), a node shape (`($x)`), a null
//! node by arity (`pb $x, $y, $z`), suffix splices (`$xs,*`, `$xs*`, `$(b?)?`), slices
//! (`$x $ys* $z`, `$x, $ys,*`), antiquotation splices (`$[$xs:num],*`, `$[!]?`), overlapping
//! alternatives, inputs that fall through every alternative, a redundant alternative
//! (`mp_redundant`: Lean's "redundant alternative #2", the macro still added) and two
//! definitions Lean refuses because the appended `| _ => throw unsupportedSyntax` is floated
//! and never called (`mp_seq`, the first `macro_rules` of `mp_many`: "typeclass instance
//! problem is stuck", no macro), and the five declaration shapes and the notation shape of
//! Mathlib's `Mathlib/Tactic/SuppressCompilation.lean` written as a `macro_rules` of the file
//! (`mp_decl`: `def`, `noncomputable def`, a documented private `def` with an attribute,
//! `def A.b`, `partial def`, `def … deriving`, two `instance`s, `example`, `abbrev`, a
//! `def` with equations, and `theorem` and `structure`, which fall through; `notation` and
//! `local notation`; every use followed by `#print "next"`), an optional splice around a node
//! with a variable (`$[[$n]]?`), a token antiquotation (`[%$tk`) and an explicit category
//! antiquotation (`$x:term`, `mp_more`), and two macros written as `def f : Macro := fun …`
//! with their own `| _ => Macro.throwUnsupported` (`mp_fun`: the second is refused by Lean,
//! "don't know how to synthesize implicit argument", because that arm is floated and never
//! called), and a `macro_rules` whose third alternative (a quotation) is floated and never
//! called (`mp_float`: refused, "typeclass instance problem is stuck"). The gate parses each file in mode N (its trees are compared
//! with the gold dump), compiles each `macro_rules` from the port's own trees, runs it on the
//! uses of its kind, and compares the alternatives and the definition verdicts with Lean's
//! messages. [`match_fixtures_regenerate`] runs `lean` again when `OXILEAN_LEAN_BIN` is set.

#[path = "common/mod.rs"]
mod common;

use oxilean_syntax::canon::print;
use oxilean_syntax::command::match_syntax::{
    macro_rules_patterns, quotation_kind, AltRhs, MatchRun, MatchVerdict, SyntaxMatch,
};
use oxilean_syntax::frontend::{FileConfig, Frontend};
use oxilean_syntax::name::Name;
use oxilean_syntax::syntax::Syntax;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/command/match_syntax")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

const FILES: &[&str] = &[
    "mp_kinds",
    "mp_seq",
    "mp_many",
    "mp_opt",
    "mp_redundant",
    "mp_splice",
    "mp_decl",
    "mp_more",
    "mp_fun",
    "mp_float",
];

/// What a definition or a use gave: `Some(k)` = alternative k (1-based) ran, `None` = no
/// alternative (Lean's "has not been implemented").
type Uses = Vec<Option<usize>>;

/// A `macro_rules` verdict in the terms of Lean's messages: refused, or added with the
/// 1-based numbers of its redundant alternatives.
#[derive(Debug, PartialEq, Eq)]
enum Def {
    Refused,
    Added(Vec<usize>),
    /// The port's named outcome (never Lean's answer: a difference).
    NotDecided(String),
}

/// Lean's side: the alternatives the uses ran, in order, and the verdict of each
/// `macro_rules` (by its first line).
fn lean_side(id: &str, rules_lines: &[(usize, usize)]) -> (Uses, Vec<Def>) {
    let text = read(&dir().join("lean").join(format!("{id}.txt")));
    let mut uses = Vec::new();
    let mut stuck = Vec::new();
    let mut redundant: Vec<(usize, usize)> = Vec::new();
    let prefix = format!("{id}.lean:");
    // A file whose uses can fall through silently (a declaration elaborated by the builtin
    // elaborator) prints `next` after every use: a use is the alternative printed since the
    // previous `next`, or none.
    let separated = text.lines().any(|l| l == "next");
    let mut pending = None;
    for line in text.lines() {
        if let Some(k) = line
            .strip_prefix("arm")
            .and_then(|k| k.parse::<usize>().ok())
        {
            if separated {
                pending = Some(k);
            } else {
                uses.push(Some(k));
            }
            continue;
        }
        if separated && line == "next" {
            uses.push(pending.take());
            continue;
        }
        let Some(rest) = line.strip_prefix(&prefix) else {
            continue;
        };
        let mut parts = rest.splitn(3, ':');
        let row: usize = parts.next().and_then(|r| r.parse().ok()).unwrap_or(0);
        let _col = parts.next();
        let msg = parts.next().unwrap_or_default();
        if msg.contains("has not been implemented") && !separated {
            uses.push(None);
        } else if msg.contains("typeclass instance problem is stuck")
            || msg.contains("don't know how to synthesize implicit argument")
        {
            stuck.push(row);
        } else if let Some(i) = msg.split("redundant alternative #").nth(1) {
            redundant.push((row, i.trim().parse().unwrap_or(0)));
        }
    }
    let defs = rules_lines
        .iter()
        .map(|&(first, last)| {
            if stuck.iter().any(|r| (first..=last).contains(r)) {
                Def::Refused
            } else {
                Def::Added(
                    redundant
                        .iter()
                        .filter(|(r, _)| (first..=last).contains(r))
                        .map(|(_, i)| *i)
                        .collect(),
                )
            }
        })
        .collect();
    (uses, defs)
}

/// Compiles alternatives: the patterns, which of them throw "unsupported syntax", and
/// whether `macro_rules`' fall-through alternative is appended.
type Compile = dyn Fn(&[Syntax], &[AltRhs], bool) -> SyntaxMatch;

/// What a right-hand side is: a quotation, Lean's "unsupported syntax" throw, or other.
fn alt_rhs(rhs: &Syntax) -> AltRhs {
    if rhs.get_kind().last_str() == Some("quot") {
        AltRhs::Quotation
    } else if print(rhs).contains("throwUnsupported") {
        AltRhs::Throw
    } else {
        AltRhs::Other
    }
}

/// The alternatives of the first `fun` with `matchAlts` in a declaration (`def f : Macro :=
/// fun | … => …`): each pattern, and whether its right-hand side is Lean's "unsupported
/// syntax" throw (`Macro.throwUnsupported`, `throwUnsupportedSyntax`).
fn fun_alternatives(stx: &Syntax) -> Option<Vec<(Syntax, AltRhs)>> {
    let fun_kind = Name::dotted("Lean.Parser.Term.fun");
    let alts_kind = Name::dotted("Lean.Parser.Term.matchAlts");
    let mut todo = vec![stx];
    while let Some(s) = todo.pop() {
        if s.is_of_kind(&fun_kind) && s.get_arg(1).is_of_kind(&alts_kind) {
            let mut out = Vec::new();
            for alt in s.get_arg(1).get_arg(0).get_args() {
                let throw = alt_rhs(alt.get_arg(3));
                for group in alt.get_arg(1).get_args().iter().step_by(2) {
                    out.push((group.get_arg(0).clone(), throw));
                }
            }
            return Some(out);
        }
        todo.extend(s.get_args().iter().rev());
    }
    None
}

/// The port's side of one file.
struct PortSide {
    uses: Uses,
    defs: Vec<Def>,
    /// The first and last line of each `macro_rules`.
    lines: Vec<(usize, usize)>,
    /// Trees that differ from the gold dump.
    tree_diffs: Vec<String>,
}

/// The port's side, and the differences of its trees from the gold dump.
fn port_side(id: &str, compile: &Compile) -> PortSide {
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let text = read(&dir().join("use").join(format!("{id}.lean")));
    let mut config = FileConfig::plain(&format!("{id}.lean"));
    config.main_module = Name::mk_simple(id);
    let out = frontend.parse_file(&text, &config);
    let gold: Vec<serde_json::Value> = read(&dir().join("gold").join(format!("{id}.jsonl")))
        .lines()
        .map(|l| serde_json::from_str(l).expect("a gold record"))
        .collect();
    let commands: Vec<_> = out
        .commands
        .iter()
        .filter(|c| !c.output.syntax.is_of_kind(oxilean_syntax::api::eoi_kind()))
        .collect();
    let mut tree_diffs = Vec::new();
    let records = gold.get(1..).unwrap_or_default();
    if records.len() != commands.len() {
        tree_diffs.push(format!(
            "commands: lean {}, ours {}",
            records.len(),
            commands.len()
        ));
    }
    let macro_rules = Name::dotted("Lean.Parser.Command.macro_rules");
    let separated = text.contains("#print \"next\"");
    let mut rules: HashMap<Name, SyntaxMatch> = HashMap::new();
    let mut uses = Vec::new();
    let mut defs = Vec::new();
    let mut lines = Vec::new();
    for (i, (c, rec)) in commands.iter().zip(records).enumerate() {
        let stx = &c.output.syntax;
        if print(stx) != rec["tree"].as_str().unwrap_or_default() {
            tree_diffs.push(format!("c{i}: tree differs"));
        }
        // The driver does not run a file's own `macro_rules` yet (entry 2): its state after
        // one is carried as a named gap; the trees are still compared.
        if stx.is_of_kind(&macro_rules) {
            let pats: Vec<(usize, Syntax)> = macro_rules_patterns(stx);
            let kind = pats
                .first()
                .and_then(|(_, p)| quotation_kind(p))
                .unwrap_or_else(Name::anonymous);
            let rhs_of: Vec<AltRhs> = stx
                .get_arg(5)
                .get_arg(0)
                .get_args()
                .iter()
                .map(|alt| alt_rhs(alt.get_arg(3)))
                .collect();
            let rhs: Vec<AltRhs> = pats
                .iter()
                .map(|(a, _)| rhs_of.get(*a).copied().unwrap_or(AltRhs::Other))
                .collect();
            let patterns: Vec<Syntax> = pats.into_iter().map(|(_, p)| p).collect();
            let m = compile(&patterns, &rhs, true);
            defs.push(match m.verdict() {
                MatchVerdict::Refused(_) => Def::Refused,
                MatchVerdict::Added { redundant } => {
                    Def::Added(redundant.iter().map(|i| i + 1).collect())
                }
                MatchVerdict::NotDecided(why) => Def::NotDecided(why.clone()),
            });
            let first = rec["line"].as_u64().unwrap_or(0) as usize;
            let last = rec["end_line"].as_u64().unwrap_or(0) as usize;
            lines.push((first, last));
            rules.insert(kind, m);
            continue;
        }
        if let Some(alts) = fun_alternatives(stx) {
            let kind = alts
                .iter()
                .find_map(|(p, _)| quotation_kind(p))
                .unwrap_or_else(Name::anonymous);
            let patterns: Vec<Syntax> = alts.iter().map(|(p, _)| p.clone()).collect();
            let throws: Vec<AltRhs> = alts.iter().map(|(_, t)| *t).collect();
            let m = compile(&patterns, &throws, false);
            defs.push(match m.verdict() {
                MatchVerdict::Refused(_) => Def::Refused,
                MatchVerdict::Added { redundant } => {
                    Def::Added(redundant.iter().map(|i| i + 1).collect())
                }
                MatchVerdict::NotDecided(why) => Def::NotDecided(why.clone()),
            });
            let first = rec["line"].as_u64().unwrap_or(0) as usize;
            let last = rec["end_line"].as_u64().unwrap_or(0) as usize;
            lines.push((first, last));
            rules.insert(kind, m);
            continue;
        }
        let next_is_separator = commands
            .get(i + 1)
            .is_some_and(|n| print(&n.output.syntax).contains("(str \"\\\"next\\\"\")"));
        if separated && !next_is_separator {
            continue;
        }
        if separated && !rules.contains_key(&stx.get_kind()) {
            uses.push(None);
            continue;
        }
        if let Some(m) = rules.get(&stx.get_kind()) {
            uses.push(match m.verdict() {
                MatchVerdict::Added { .. } => match m.run(stx) {
                    MatchRun::Alt { index, .. } => Some(index + 1),
                    MatchRun::Unsupported | MatchRun::NoMatch => None,
                },
                _ => None,
            });
        }
    }
    PortSide {
        uses,
        defs,
        lines,
        tree_diffs,
    }
}

fn differences(compile: &Compile) -> Vec<String> {
    let mut out = Vec::new();
    for id in FILES {
        let PortSide {
            uses,
            defs,
            lines,
            tree_diffs: trees,
        } = port_side(id, compile);
        out.extend(trees.into_iter().map(|t| format!("{id}: {t}")));
        let (lean_uses, lean_defs) = lean_side(id, &lines);
        if uses != lean_uses {
            out.push(format!("{id}: uses ours {uses:?}, lean {lean_uses:?}"));
        }
        if defs != lean_defs {
            out.push(format!(
                "{id}: definitions ours {defs:?}, lean {lean_defs:?}"
            ));
        }
    }
    out
}

/// **The gate**: every use runs the alternative real Lean ran, and every `macro_rules` gets
/// Lean's verdict (added, redundant alternatives, refused).
#[test]
fn syntax_match_equals_real_lean() {
    let d = differences(&|p, t, a| SyntaxMatch::compile_alternatives(p, t, a));
    assert!(d.is_empty(), "{d:#?}");
}

/// The bindings of a splice and of a suffix splice (`mp_splice`'s `pq 1, 2` and `ps 1, 2, 3`).
#[test]
fn splice_bindings() {
    use oxilean_syntax::command::match_syntax::Bound;
    let frontend = Frontend::toolchain().expect("the shipped toolchain builds");
    let text = read(&dir().join("use").join("mp_splice.lean"));
    let mut config = FileConfig::plain("mp_splice.lean");
    config.main_module = Name::mk_simple("mp_splice");
    let out = frontend.parse_file(&text, &config);
    let stx: Vec<&Syntax> = out.commands.iter().map(|c| &c.output.syntax).collect();
    let pq = SyntaxMatch::compile(
        &macro_rules_patterns(stx[1])
            .into_iter()
            .map(|(_, p)| p)
            .collect::<Vec<_>>(),
        true,
    );
    let MatchRun::Alt { index: 0, bindings } = pq.run(stx[2]) else {
        panic!("pq 1, 2 runs the first alternative");
    };
    let xs = bindings
        .iter()
        .find(|(n, _)| *n == Name::mk_simple("xs"))
        .map(|(_, b)| b.clone());
    let Some(Bound::SpliceArray(items)) = xs else {
        panic!("xs is bound to an array: {bindings:?}");
    };
    let printed: Vec<String> = items
        .iter()
        .map(|b| match b {
            Bound::Syntax(s) => print(s),
            other => format!("{other:?}"),
        })
        .collect();
    assert_eq!(printed, vec!["(num \"1\")", "(num \"2\")"]);
    let ps = SyntaxMatch::compile(
        &macro_rules_patterns(stx[8])
            .into_iter()
            .map(|(_, p)| p)
            .collect::<Vec<_>>(),
        true,
    );
    let MatchRun::Alt { index: 0, bindings } = ps.run(stx[9]) else {
        panic!("ps 1, 2, 3 runs the first alternative");
    };
    let ys = bindings
        .iter()
        .find(|(n, _)| *n == Name::mk_simple("ys"))
        .map(|(_, b)| b.clone());
    let Some(Bound::SepBy(items)) = ys else {
        panic!("ys is bound to a separated array: {bindings:?}");
    };
    assert_eq!(items.len(), 3, "2 , 3: elements and the separator");
}

/// The planted fault `TypedKindUnchecked`: `$x:ident` no longer checks the kind, so it is
/// unconditional; the later alternatives of `mp_kinds` then hang behind it, and the tree
/// differs from Lean's (measured: the definition is not decided, every use a difference).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_typed_kind_unchecked_is_caught() {
    use oxilean_syntax::command::match_syntax::MatchFault;
    let d = differences(&|p, t, a| {
        SyntaxMatch::compile_with_fault(p, t, a, MatchFault::TypedKindUnchecked)
    });
    eprintln!("TypedKindUnchecked: {d:#?}");
    assert!(d.iter().any(|t| t.starts_with("mp_kinds: uses")), "{d:#?}");
    assert!(
        d.iter().any(|t| t.starts_with("mp_kinds: definitions")),
        "{d:#?}"
    );
}

/// The regeneration: real Lean answers every file with the recorded output.
#[test]
fn match_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    for id in FILES {
        let output = std::process::Command::new(&lean)
            .arg(format!("{id}.lean"))
            .current_dir(dir().join("use"))
            .output()
            .expect("the Lean binary can be started");
        let text = String::from_utf8_lossy(&output.stdout).into_owned();
        let recorded = read(&dir().join("lean").join(format!("{id}.txt")));
        let recorded = recorded
            .lines()
            .filter(|l| !l.starts_with("rc="))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(
            text.trim_end(),
            recorded.trim_end(),
            "{id}: lean's answer changed"
        );
    }
}
