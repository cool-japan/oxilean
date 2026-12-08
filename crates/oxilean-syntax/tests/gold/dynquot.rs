//! The dynamic-quotation gate (W8 gatekeeper, R10 (1); W8 leftovers, L3).
//!
//! `` `(p| …) `` (`Lean.Parser.Term.dynamicQuot`, `Lean/Parser/Term.lean`) parses its body with
//! the parser its identifier names: `parserOfStackFn` (`Lean/Parser/Extension.lean`) calls
//! `resolveParserName` in the command's context (current namespace, open declarations) and
//! takes the one result: a category, a parser-typed constant, or a nullary alias; none is
//! "unknown parser", more than one "ambiguous parser name". The gate drives every file whose
//! trees hold such a node with the mode-G driver and, before each command with one, asks the
//! snapshot the driver hands the parser (`ParserEnv::resolve_parser_name`) for each node's
//! identifier.
//!
//! The parser-typed constants are the driver's ([`super::source`]): those of
//! `core.consts.jsonl` and `mathlib.consts.jsonl` of the modules the file imports (with data),
//! and the file's own `const` records (its per-file dump) from the command on before which the
//! context tracker has registered them from the earlier trees (`env.contains`).
//!
//! The pinned counts are nodes of gold's trees: 456 `dynamicQuot` nodes in 244 commands of 144
//! files (the files that hold nodes; a 145th file, `Batteries/Linter/UnreachableTactic.lean`,
//! only mentions the kind's name in its text).
//!
//! # Agreement with gold's quoted subtree (Lean's rule)
//!
//! The quoted subtree (the node's fourth argument) is what the resolved parser produced, so its
//! root kind is one of the kinds that parser can produce at its root, antiquotations included:
//! Lean files every antiquotation under the kind its parser gives `mkAntiquot`
//! (`<kind>.antiquot`, `<kind>.pseudo.antiquot` for a pseudo kind) or `mkAntiquotSplice`
//! (`<kind>.antiquot_scope`), and the information of a parser collects those kinds with its
//! node kinds. So the root kind must be, for
//! * a parser constant `p`: a kind of the information of `p` (`ParserEnv::eval_parser_const`,
//!   compiled by the crate's compiler);
//! * an alias: a kind of the information of the alias's parser (`ParserEnv::alias`);
//! * a category `c`: a kind of an active parser of `c` in the snapshot (the information of its
//!   entry), or `c.pseudo.antiquot`: the category parser's own antiquotation
//!   (`categoryParserFnImpl` runs `prattParser c … (mkAntiquot c.toString c (isPseudoKind :=
//!   true))`);
//!
//! with two forms of the root: an identifier agrees when the parser can produce one at its root
//! (its kinds hold `ident.antiquot`: `ident` is `withAntiquot (mkAntiquot "ident" identKind)
//! identNoAntiquot`, and an identifier leaf has no node kind), and a `choice` node agrees when
//! each alternative does. No other antiquotation is accepted.
//!
//! Every parser constant a quotation names is compiled from the grammar dump: since W9 the dump
//! has a definition for every parser-typed constant, including the two toolchain constants no
//! registered parser reaches (`Lean.Parser.Term.matchAltExpr`, `Lean.Parser.Term.bracketedBinderF`),
//! whose kinds until then were taken from `tests/fixtures/parser_const_kinds.out` (that fixture
//! now tests the dump: `tests/parser_info_lean.rs`). A constant without a definition is counted
//! under its own expectation (0).

use super::choice::is_open_decl;
use super::context::{finish_from, prepare_planted, read_tree_text, DriverFault, FileRecords};
use super::gates::{driver_state, Plant, Setup};
use super::reader::{corpus_files, GoldFile, SetCache};
use super::source::ConstPlant;
use super::table::{Gate, Table};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{
    parse_time_open, AliasValue, OpenDecl, ParserInfo, ParserModuleContext, ParserResolution,
};
use oxilean_syntax::syntax::Syntax;
use std::collections::{BTreeMap, BTreeSet};

/// The `dynamicQuot` nodes of a tree, outermost first, each with the open declarations its
/// parser sees: those of the command's context extended by every enclosing inner open
/// (`open … in` of a command, a term or a tactic: the arguments after an open declaration are
/// parsed under it, `withOpen`/`withOpenDecl`, see [`parse_time_open`]).
fn dynamic_quots<'t>(
    stx: &'t Syntax,
    is_namespace: &dyn Fn(&Name) -> bool,
    curr: &Name,
    opens: &[OpenDecl],
    out: &mut Vec<(&'t Syntax, Vec<OpenDecl>)>,
) {
    let Syntax::Node(n) = stx else { return };
    if n.kind == Name::dotted("Lean.Parser.Term.dynamicQuot") {
        out.push((stx, opens.to_vec()));
    }
    let mut opens = opens.to_vec();
    for a in n.args.iter() {
        dynamic_quots(a, is_namespace, curr, &opens, out);
        let decl = if is_open_decl(a) {
            Some(a)
        } else if a.is_of_kind(&Name::dotted("Lean.Parser.Command.open")) {
            Some(a.get_arg(1))
        } else {
            None
        };
        if let Some(d) = decl {
            opens = parse_time_open(d, is_namespace, curr, &opens).0;
        }
    }
}

/// The kind of a subtree's root as the gate compares it.
fn root_kind(stx: &Syntax) -> Name {
    match stx {
        Syntax::Node(n) => n.kind.clone(),
        Syntax::Ident(_) => Name::mk_simple("ident"),
        Syntax::Atom(_) => Name::mk_simple("atom"),
        Syntax::Missing => Name::mk_simple("missing"),
    }
}

/// Whether `quoted` agrees with the kinds `bases` (see the module documentation).
fn agrees(quoted: &Syntax, bases: &BTreeSet<Name>) -> bool {
    match quoted {
        Syntax::Ident(_) => bases.contains(&Name::dotted("ident.antiquot")),
        Syntax::Node(n) if n.kind == Name::mk_simple("choice") => {
            n.args.iter().all(|a| agrees(a, bases))
        }
        _ => bases.contains(&root_kind(quoted)),
    }
}

/// The kinds the information `info` collects.
fn info_kinds(info: &ParserInfo) -> BTreeSet<Name> {
    info.kinds().into_iter().collect()
}

/// The counts of the gate.
#[derive(Default)]
struct Counts {
    files: u64,
    commands: BTreeSet<(String, usize)>,
    nodes: u64,
    by: BTreeMap<&'static str, u64>,
    unresolved: u64,
    ambiguous: u64,
    agree: u64,
    disagree: u64,
    in_file_consts: u64,
}

/// A planted fault of the gate's driver.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynQuotFault {
    /// None.
    None,
    /// The command's open declarations only: the enclosing `open … in` forms are ignored.
    OuterOpensOnly,
    /// The file's own constants are known from the first command on (the driver's
    /// [`ConstPlant::OwnFromStart`]).
    OwnConstantsFromStart,
    /// The driver hands the parser an empty constant table ([`ConstPlant::Empty`], the driver
    /// before W8 leftovers L3).
    EmptyConstTable,
    /// The definition of `Lean.Parser.Term.matchAltExpr` is unavailable (the grammar dump
    /// before W9).
    NoMatchAltExprDefinition,
}

/// The names of the gate's expectations (shared with the planted-fault tests).
pub mod check {
    /// Files whose trees hold a node.
    pub const FILES: &str = "files whose trees hold a dynamic quotation node";
    /// Commands with a node.
    pub const COMMANDS: &str = "commands with dynamic quotations";
    /// Nodes.
    pub const NODES: &str = "dynamic quotation nodes";
    /// The file's own constants known at the quotation commands.
    pub const IN_FILE_CONSTS: &str =
        "file constants known from earlier commands (summed over the commands)";
    /// Unknown parser.
    pub const UNRESOLVED: &str = "unresolved (unknown parser)";
    /// Ambiguous parser name.
    pub const AMBIGUOUS: &str = "ambiguous parser name";
    /// Agreement.
    pub const AGREE: &str = "resolutions that agree with the quoted subtree";
    /// Disagreement.
    pub const DISAGREE: &str = "resolutions that disagree";
    /// Resolved to a parser constant compiled from the dump.
    pub const PARSER: &str = "resolved to a parser";
    /// Resolved to a category.
    pub const CATEGORY: &str = "resolved to a category";
    /// Resolved to an alias.
    pub const ALIAS: &str = "resolved to an alias";
    /// Resolved to a parser constant the dump has no definition of (W9: none).
    pub const NO_DEFINITION: &str = "resolved to a parser without a definition";
    /// Resolved to an alias without a parser value.
    pub const ALIAS_WITHOUT_PARSER: &str = "resolved to an alias without a parser";
}

/// Runs the gate: see the module documentation.
pub fn gate(s: &Setup, name: &str, fault: DynQuotFault) -> Gate {
    let mut gate = Gate::start(&s.out, name);
    let mut rows = Table::create(
        &s.out,
        &format!("{name}-nodes"),
        &[
            "file",
            "command",
            "ident",
            "resolution",
            "quoted_kind",
            "verdict",
        ],
    );
    let mut sets = SetCache::new(&s.gold_root, 16);
    let mut n = Counts::default();
    let plant = Plant {
        consts: match fault {
            DynQuotFault::OwnConstantsFromStart => ConstPlant::OwnFromStart,
            DynQuotFault::EmptyConstTable => ConstPlant::Empty,
            _ => ConstPlant::None,
        },
        ..Plant::NONE
    };
    for path in corpus_files(&s.gold_root) {
        let records = FileRecords::load(GoldFile::open(&s.gold_root, &path));
        if records.header.import_failed {
            continue;
        }
        // Comparison side: the commands whose trees hold a node.
        let trees: Vec<(usize, Syntax)> = (0..records.len())
            .filter(|&k| {
                records
                    .oracle(k)
                    .tree
                    .contains("Lean.Parser.Term.dynamicQuot")
            })
            .map(|k| (k, read_tree_text(&records.key, k, &records.oracle(k).tree)))
            .collect();
        if trees.is_empty() {
            continue;
        }
        let key = records.key.clone();
        let order = s.data.order(&records.header);
        let mut st = driver_state(&s.data, &s.dump, &records, &order, &mut sets, &plant);
        let input = s.data.input(&key);
        let view = records.view();
        let mut next = trees.iter().peekable();
        let nodes_before = n.nodes;
        for k in 0..records.len() {
            let p = prepare_planted(&mut st, &view, k, &input, DriverFault::None);
            if next.peek().is_some_and(|(j, _)| *j == k) {
                let (_, tree) = next.next().expect("peeked");
                n.in_file_consts += st.source.own_consts_known;
                let mut nodes = Vec::new();
                let env = p.context.env.clone();
                dynamic_quots(
                    tree,
                    &|x| env.is_namespace(x),
                    &p.context.curr_namespace,
                    &p.context.open_decls,
                    &mut nodes,
                );
                for (node, mut opens) in nodes {
                    if fault == DynQuotFault::OuterOpensOnly {
                        opens = p.context.open_decls.to_vec();
                    }
                    check(
                        node,
                        &p.context,
                        &opens,
                        (&key, k),
                        &mut n,
                        (&mut rows, &mut gate),
                        fault,
                    );
                }
            }
            finish_from(&mut st, &view, p);
        }
        if n.nodes > nodes_before {
            n.files += 1;
        }
    }
    gate.expect(check::FILES, 144, n.files);
    gate.expect(check::COMMANDS, 244, n.commands.len() as u64);
    gate.expect(check::NODES, 456, n.nodes);
    // By resolution (W9: before the dump held every parser-typed constant, 23 of the parser
    // resolutions took their kinds from real Lean's output instead).
    for (what, expected) in [
        (check::PARSER, 247),
        (check::CATEGORY, 198),
        (check::ALIAS, 11),
        (check::NO_DEFINITION, 0),
        (check::ALIAS_WITHOUT_PARSER, 0),
    ] {
        gate.expect(what, expected, n.by.get(what).copied().unwrap_or(0));
    }
    for (what, count) in &n.by {
        if ![
            check::PARSER,
            check::CATEGORY,
            check::ALIAS,
            check::NO_DEFINITION,
            check::ALIAS_WITHOUT_PARSER,
        ]
        .contains(what)
        {
            // W9 instrument, I4: no other cause is reported in the pinned runs.
            gate.pin(what, 0, *count);
        }
    }
    gate.expect(check::IN_FILE_CONSTS, 552, n.in_file_consts);
    gate.expect(check::UNRESOLVED, 0, n.unresolved);
    gate.expect(check::AMBIGUOUS, 0, n.ambiguous);
    gate.expect(check::AGREE, 456, n.agree);
    gate.expect(check::DISAGREE, 0, n.disagree);
    gate
}

/// Checks one `dynamicQuot` node.
fn check(
    node: &Syntax,
    context: &ParserModuleContext,
    opens: &[OpenDecl],
    (key, k): (&str, usize),
    n: &mut Counts,
    (rows, gate): (&mut Table, &mut Gate),
    fault: DynQuotFault,
) {
    let Syntax::Node(q) = node else {
        return;
    };
    let (Some(ident), Some(quoted)) = (q.args.get(1), q.args.get(3)) else {
        return;
    };
    n.nodes += 1;
    n.commands.insert((key.to_owned(), k));
    let resolved = context
        .env
        .resolve_parser_name(&context.curr_namespace, opens, ident);
    let ident_text = match ident {
        Syntax::Ident(i) => i.val.to_string(),
        _ => String::from("?"),
    };
    let quoted_kind = root_kind(quoted);
    let (what, verdict) = match resolved.as_slice() {
        [] => {
            n.unresolved += 1;
            ("-", "unknown parser")
        }
        [one] => {
            let (what, bases) = bases_of(one, context, fault);
            *n.by.entry(what).or_insert(0) += 1;
            if agrees(quoted, &bases) {
                n.agree += 1;
                (what, "agrees")
            } else {
                n.disagree += 1;
                gate.sample(format!(
                    "{key} command {k}: the kinds {:?}",
                    bases
                        .iter()
                        .take(12)
                        .map(Name::to_string)
                        .collect::<Vec<_>>()
                ));
                (what, "disagrees")
            }
        }
        _ => {
            n.ambiguous += 1;
            ("-", "ambiguous")
        }
    };
    if verdict != "agrees" {
        gate.sample(format!(
            "{key} command {k}: `({ident_text}| …): {resolved:?}, quoted {quoted_kind}: {verdict}"
        ));
    }
    rows.row(&[
        key.to_owned(),
        k.to_string(),
        ident_text,
        format!("{what} {resolved:?}"),
        quoted_kind.to_string(),
        verdict.to_owned(),
    ]);
}

/// The kinds a resolution may produce at the root of the quoted subtree, read from the snapshot
/// the parser receives.
fn bases_of(
    r: &ParserResolution,
    context: &ParserModuleContext,
    fault: DynQuotFault,
) -> (&'static str, BTreeSet<Name>) {
    let env = &context.env;
    match r {
        ParserResolution::Category(c) => {
            let mut bases: BTreeSet<Name> =
                BTreeSet::from([c.append(&Name::dotted("pseudo.antiquot"))]);
            if let Some(cat) = env.category(c) {
                let t = &cat.tables;
                let lists = t
                    .leading_table
                    .iter()
                    .flat_map(|(_, l)| l.iter())
                    .chain(t.leading_parsers.iter())
                    .chain(t.trailing_table.iter().flat_map(|(_, l)| l.iter()))
                    .chain(t.trailing_parsers.iter());
                for e in lists {
                    bases.extend(info_kinds(&e.parser.info));
                }
            }
            (check::CATEGORY, bases)
        }
        ParserResolution::Parser { decl_name, .. } => {
            if fault == DynQuotFault::NoMatchAltExprDefinition
                && *decl_name == Name::dotted("Lean.Parser.Term.matchAltExpr")
            {
                return (check::NO_DEFINITION, BTreeSet::new());
            }
            match env.eval_parser_const(decl_name) {
                Ok(c) => (check::PARSER, info_kinds(&c.parser.info)),
                Err(_) => (check::NO_DEFINITION, BTreeSet::new()),
            }
        }
        ParserResolution::Alias(a) => match env.alias(a).map(|e| &e.value) {
            Some(AliasValue::Const(p)) => (check::ALIAS, info_kinds(&p.info)),
            _ => (check::ALIAS_WITHOUT_PARSER, BTreeSet::new()),
        },
    }
}
