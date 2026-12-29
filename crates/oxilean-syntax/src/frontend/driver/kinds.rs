//! **Which names are node kinds for Lean** (`Parser.isValidSyntaxNodeKind`,
//! `Lean/Parser/Extension.lean`, lines 512-516), and to which kind the rule of a definer goes:
//! step S4w, part B, entries S4w-73, 77, 86, 87 and 89.
//!
//! `ParserAttribute.add` (lines 612-633) enters the kinds of a parser with
//! `addSyntaxNodeKind`, that is `parserExtension.addEntry` (lines 509-510), a GLOBAL entry
//! whatever the kind of the attribute: the kinds inside a `scoped` parser are valid in every file
//! that imports it, and those of a `local` one behind its section and in the importers, while the
//! parser itself is not active. `checkSyntaxNodeKindAtNamespaces` (`Lean/Elab/Util.lean`, lines
//! 90-93) therefore finds `N.N.k` before `N.k` though nobody opened `N.N` (real Lean:
//! `p11_kind_closed`, `p11_kind_closed_rule`).
//!
//! What enters is `parser.info.collectKinds {}`, every kind INSIDE the parser, and not the name of
//! its declaration: `declare_syntax_cat N.N.Y` in `N` declares the parser `N.N.N.Y.quot`, whose
//! node is `N.N.Y.quot` (`p11_kind_category`), and `node ``N.N.c`` ..` in the closed parser `Q.p` makes
//! `N.N.c` valid, a name no declaration has (`p11_kind_node_closed`). [`ValidKinds`] collects them:
//!
//! | the parser | where its kinds are |
//! |---|---|
//! | active | the counts of [`crate::env::OrderedState`], the declarations taken off |
//! | of the file, whatever became of its scope | `FrontendState::own_node_kinds` |
//! | scoped, of an import | the parser built once for the file ([`ImportedKinds`]) |
//! | `local`, of an import | in doubt: the summary holds the constant and not that it was registered |
//! | none (`registerBuiltinNodeKind`) | [`BUILTIN_NODE_KINDS`]: a rule for one is not followed |

use super::effects::Effects;
use crate::env::scoped::{EntrySpec, ScopedItem};
use crate::env::ParserBuilder;
use crate::frontend::state::{FrontendState, StateGapCause};
use crate::grammar::{ConstDef, DescrTree};
use crate::name::Name;
use crate::syntax::Syntax;
use std::collections::HashSet;

/// The kinds inside the parsers of the imports that are not active, collected at the first
/// question of a file.
#[derive(Debug, Default)]
pub(crate) struct ImportedKinds {
    /// Inside a `scoped` parser: valid.
    scoped: HashSet<Name>,
    /// Inside a constant of a summary that no exported registration names: valid where the module
    /// registered it with a `local` attribute.
    unregistered: HashSet<Name>,
}

/// Adds the node kinds written in a description the port cannot build. The constants it names are
/// not followed: each is in the table of constants itself.
fn kinds_of_descr(tree: &DescrTree, out: &mut HashSet<Name>) {
    match tree {
        DescrTree::Node { kind, p, .. }
        | DescrTree::TrailingNode { kind, p, .. }
        | DescrTree::NodeWithAntiquot { kind, p, .. } => {
            out.insert(kind.clone());
            kinds_of_descr(p, out);
        }
        DescrTree::Unary { p, .. } => kinds_of_descr(p, out),
        DescrTree::Binary { p, q, .. } => {
            kinds_of_descr(p, out);
            kinds_of_descr(q, out);
        }
        DescrTree::SepBy { p, psep, .. } | DescrTree::SepBy1 { p, psep, .. } => {
            kinds_of_descr(p, out);
            kinds_of_descr(psep, out);
        }
        DescrTree::Const { .. }
        | DescrTree::Symbol { .. }
        | DescrTree::NonReservedSymbol { .. }
        | DescrTree::UnicodeSymbol { .. }
        | DescrTree::Cat { .. }
        | DescrTree::Parser { .. }
        | DescrTree::Ref { .. } => {}
    }
}

impl ImportedKinds {
    fn of(state: &FrontendState, is_toolchain: &dyn Fn(&Name) -> bool) -> ImportedKinds {
        let mut out = ImportedKinds::default();
        let index = state.parser_ext.scoped();
        let mut registered: HashSet<&Name> = HashSet::new();
        for ns in index.namespaces() {
            for placed in index.entries(ns) {
                let ScopedItem::Parser(spec) = &placed.item else {
                    continue;
                };
                registered.insert(&spec.decl);
                if spec.reg_module == state.main_module {
                    continue;
                }
                match state.parsers.entry_parser(spec) {
                    Ok(p) => out.scoped.extend(p.info.kinds()),
                    // A parser the port could not build: its own kind is what is known of it.
                    Err(_) => {
                        out.unregistered.insert(spec.decl.clone());
                    }
                }
            }
        }
        // A constant of the toolchain is asked for itself (`ValidKinds::in_doubt`): the grammar
        // data say which are registered.
        for (name, info) in state.consts.every_parser_constant() {
            if registered.contains(name) || info.module.as_ref().is_none_or(is_toolchain) {
                continue;
            }
            let def = state.parsers.const_def(name);
            if matches!(&def, Some(ConstDef::Expr { params, .. }) if !params.is_empty()) {
                // A combinator is no parser and is registered nowhere.
                continue;
            }
            // Built, a description too: the nodes inside the parser of an alias it names are
            // written nowhere in it (entry S4w-86; real Lean: `p11_kind_in_alias`).
            match state.parsers.eval_parser_const(name) {
                Ok(p) => out.unregistered.extend(p.parser.info.kinds()),
                Err(_) => {
                    out.unregistered.insert(name.clone());
                    if let Some(ConstDef::Descr { tree, .. }) = def {
                        kinds_of_descr(&tree, &mut out.unregistered);
                    }
                }
            }
        }
        out
    }
}

/// The kinds Lean enters without a parser (`registerBuiltinNodeKind`, a node kind of every
/// environment: `Lean/Parser/Extension.lean`, lines 28-38, and `Lean/Parser/Command.lean`, line
/// 1070; [`tests::the_built_in_kinds_are_those_of_the_toolchain`] reads them there).
const BUILTIN_NODE_KINDS: [&str; 11] = [
    "choice",
    "ident",
    "str",
    "num",
    "scientific",
    "char",
    "name",
    "fieldIdx",
    "hexnum",
    "interpolatedStrKind",
    "Lean.Parser.Command.eoi",
];

fn is_builtin_node_kind(kind: &Name) -> bool {
    BUILTIN_NODE_KINDS.iter().any(|k| *kind == Name::dotted(k))
}

/// The node kinds of a state, active or not.
pub(super) struct ValidKinds<'s> {
    state: &'s FrontendState,
    is_toolchain: &'s dyn Fn(&Name) -> bool,
}

/// What Lean makes of the rule a definer (`macro`, `elab`, `notation`, a mixfix command) writes
/// for the kind of its syntax ([`ValidKinds::definer_rule`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum DefinerRule {
    /// It stands for the kind, and a node of the kind is matched by its shape.
    Stands,
    /// It stands for the kind, or whether it does is in doubt, and the port does not follow how
    /// Lean matches the node.
    NotFollowed,
    /// Lean refuses it with this message: no rule.
    Refused(String),
    /// It stands, or may stand, for ANOTHER kind.
    Elsewhere(Name),
}

/// The kinds a node of which Lean's `match` does not compare by kind and arguments
/// (`getHeadInfo`, `Lean/Elab/Quotation.lean`, lines 326-520): the literals (`isLitKind`,
/// `Lean/Syntax.lean`, lines 92-93; `Syntax.matchesLit`, line 495), `null` (`matchesNull`, line
/// 499; and `elabCommand` takes a null node apart before it asks a rule, `Lean/Elab/Command.lean`,
/// line 783), `ident` (`matchesIdent`, line 500), and `patternIgnore` (line 340) and
/// `token_antiquot` (`isTokenAntiquot`, line 343), which match everything.
fn matched_otherwise(kind: &Name) -> bool {
    LITERAL_KINDS
        .iter()
        .chain(&["ident", "null", "patternIgnore", "token_antiquot"])
        .any(|k| kind.eq_str(k))
}

/// `isLitKind`.
const LITERAL_KINDS: [&str; 5] = ["str", "num", "char", "name", "scientific"];

impl<'s> ValidKinds<'s> {
    pub(super) fn of(
        state: &'s FrontendState,
        is_toolchain: &'s dyn Fn(&Name) -> bool,
    ) -> ValidKinds<'s> {
        ValidKinds {
            state,
            is_toolchain,
        }
    }

    fn imported(&self) -> &ImportedKinds {
        self.state
            .imported_kinds
            .get_or_init(|| ImportedKinds::of(self.state, self.is_toolchain))
    }

    /// Inside an active parser. The state counts the declaration of an entry with its kinds, once
    /// for each category it is registered in: more than these is a node.
    fn active(&self, kind: &Name) -> bool {
        let top = self.state.parser_ext.top();
        let counted = top.kind_counts().get(kind).copied().unwrap_or(0);
        if counted == 0 {
            return false;
        }
        let declared = top
            .categories()
            .keys()
            .filter(|cat| top.contains(cat, kind))
            .count();
        usize::try_from(counted).unwrap_or(usize::MAX) > declared
    }

    /// The name is a node kind for certain.
    fn certain(&self, kind: &Name) -> bool {
        self.active(kind)
            || self.state.own_node_kinds.contains(kind)
            || self.imported().scoped.contains(kind)
    }

    fn doubtful(&self, kind: &Name) -> bool {
        // A kind Lean has without a parser is a node kind for certain; "in doubt" is what a rule
        // for it is: no parser of the port shows its nodes, so what the rule matches is not
        // followed (entry S4w-87).
        if is_builtin_node_kind(kind) || self.imported().unregistered.contains(kind) {
            return true;
        }
        // A parser of the toolchain that is registered nowhere the data show: a `local` one, or
        // none at all.
        self.state.consts.get(kind).is_some_and(|c| {
            c.module.as_ref().is_some_and(self.is_toolchain)
                && self
                    .state
                    .parsers
                    .eval_parser_const(kind)
                    .map_or(true, |p| p.parser.info.kinds().contains(kind))
        })
    }

    /// The name may be a node kind and is not shown to be one: it is inside a parser an import
    /// declares, which that module may have registered with a `local` attribute.
    pub(super) fn in_doubt(&self, kind: &Name) -> bool {
        !self.certain(kind) && self.doubtful(kind)
    }

    /// The name is a node kind, or may be one ([`ValidKinds::in_doubt`]).
    pub(super) fn may_hold(&self, kind: &Name) -> bool {
        self.certain(kind) || self.doubtful(kind)
    }

    /// `resolveSyntaxKind` of a full kind, written once more in the namespace `curr`.
    fn written_again(&self, kind: &Name, curr: &Name) -> Option<Name> {
        crate::command::cmd_macro::resolve_syntax_kind_in(
            &self.state.main_module,
            kind,
            curr,
            None,
            &|n| self.may_hold(n),
        )
    }

    /// What becomes of the rule a definer writes for its kind `kind` in the namespace `curr`.
    ///
    /// The definer writes `macro_rules` (`elab_rules`: `command`) without a kind.
    /// `expandNoKindMacroRulesAux` (`Lean/Elab/Syntax.lean`, lines 541-558) takes the kind of the
    /// pattern and writes the command again with it:
    ///
    /// * of `X.antiquot` the rule is written for `X` (lines 543-544);
    /// * `choice` is refused, "multiple interpretations" (lines 545-547);
    /// * the name is resolved in the current namespace once more: inside `N` a kind `N.N.k` goes
    ///   before `N.k`, and `checkRuleAltKind` refuses the rule, "unexpected syntax node kind"
    ///   (lines 517-536; real Lean: `p11_kind_inner`, `p11_kind_inner_local`,
    ///   `p11_kind_node_closed`).
    ///
    /// Then the pattern is read as a pattern (`getHeadInfo`): a node of a kind `X.antiquot_scope`
    /// or `X.antiquot_suffix_splice` is a splice and refused (`Lean/Elab/Quotation.lean`, lines
    /// 374-375; real Lean: `p11_kind_splice_sep`, `p11_kind_splice`), and see
    /// [`matched_otherwise`].
    pub(super) fn definer_rule(&self, kind: &Name, curr: &Name, command: &str) -> DefinerRule {
        let last = kind.last_str();
        let target = match last {
            Some("antiquot") => kind.get_prefix(),
            _ => kind.clone(),
        };
        if target == *crate::syntax::kinds::choice() {
            return DefinerRule::Refused(format!(
                "invalid {command} alternative, multiple interpretations for pattern (solution: specify node kind using `{command} (kind := ...) ...`)"
            ));
        }
        let Some(found) = self.written_again(&target, curr) else {
            return DefinerRule::Refused(format!("invalid syntax node kind `{target}`"));
        };
        if self.in_doubt(&found) {
            return if found == target && last != Some("antiquot") {
                DefinerRule::NotFollowed
            } else {
                DefinerRule::Elsewhere(found)
            };
        }
        if found != target {
            return DefinerRule::Refused(format!(
                "invalid {command} alternative, unexpected syntax node kind `{kind}`"
            ));
        }
        match last {
            Some("antiquot") => DefinerRule::Elsewhere(found),
            Some("antiquot_scope" | "antiquot_suffix_splice") => {
                DefinerRule::Refused("unexpected antiquotation splice".to_owned())
            }
            _ if matched_otherwise(kind) => DefinerRule::NotFollowed,
            _ => DefinerRule::Stands,
        }
    }
}

impl Effects<'_> {
    /// A definer whose parser Lean refuses (its name is taken), or leaves out (`scoped` outside a
    /// namespace), writes its rule for the kind of that name all the same: `elabSyntax` returns
    /// the kind behind the definition (`Lean/Elab/Syntax.lean`, lines 481-484; step S4w, part B,
    /// entries S4w-89, S4w-92; [`crate::command::macro_cmd::kind_without_parser`]). Where the
    /// name is a node kind, the rule may run for the commands of ANOTHER parser; where it is
    /// none, Lean refuses the rule too. `env` is the environment before the command.
    pub(super) fn note_rule_without_parser(
        &mut self,
        env: &dyn crate::command::env::CommandEnv,
        definer: &Syntax,
        curr: &Name,
    ) {
        let Some(kind) = crate::command::macro_cmd::kind_without_parser(env, definer) else {
            return;
        };
        let elab = definer.is_of_kind(crate::command::macro_cmd::elab_kind());
        let command = if elab { "elab_rules" } else { "macro_rules" };
        let made = {
            let source = &self.frontend.source;
            let is_toolchain = |m: &Name| source.is_toolchain_module(m);
            ValidKinds::of(self.state, &is_toolchain).definer_rule(&kind, curr, command)
        };
        match made {
            DefinerRule::Refused(error) => self.texts.push(error),
            DefinerRule::Elsewhere(other) => {
                self.set_gap(StateGapCause::ElabCommandEffectUnknown(other));
            }
            DefinerRule::Stands | DefinerRule::NotFollowed => {
                self.set_gap(StateGapCause::ElabCommandEffectUnknown(kind));
            }
        }
    }
}

/// The kinds a registration of the file enters (`FrontendState::own_node_kinds`):
/// `parser.info.collectKinds {}` of `ParserAttribute.add`, whatever the kind of the attribute.
/// None where the parser is not built (the registration is then a gap of its own).
pub(super) fn kinds_of_registration(
    parsers: &dyn ParserBuilder,
    spec: &EntrySpec,
) -> impl Iterator<Item = Name> {
    let parser = parsers.entry_parser(spec).ok();
    parser.into_iter().flat_map(|p| p.info.kinds())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every node of a description, at whatever depth, and no constant it names.
    #[test]
    fn the_kinds_of_a_description_are_those_of_its_nodes() {
        let name = Name::dotted;
        let node = |kind: &str, p: DescrTree| DescrTree::Node {
            kind: name(kind),
            prec: 1024,
            p: Box::new(p),
        };
        let leaf = || DescrTree::Parser { decl: name("A.p") };
        let tree = node(
            "A.outer",
            DescrTree::Binary {
                alias: name("andthen"),
                p: Box::new(DescrTree::Unary {
                    alias: name("many"),
                    p: Box::new(node("A.left", leaf())),
                }),
                q: Box::new(node("A.right", leaf())),
            },
        );
        let mut out = HashSet::new();
        kinds_of_descr(&tree, &mut out);
        let expected = ["A.outer", "A.left", "A.right"].map(name);
        assert_eq!(out, HashSet::from(expected));
    }

    /// The kinds Lean's `match` reads in a way of their own are the whole names.
    #[test]
    fn a_kind_matched_otherwise_is_one_name() {
        for kind in ["str", "num", "null", "ident", "token_antiquot"] {
            assert!(matched_otherwise(&Name::dotted(kind)), "{kind}");
            assert!(
                !matched_otherwise(&Name::dotted(&format!("N.{kind}"))),
                "{kind}"
            );
        }
        assert!(!matched_otherwise(&Name::dotted("missing")));
    }

    /// Every Lean source below `dir`, with its path from `root`.
    fn sources(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).expect("a directory of the sources") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                sources(root, &path, out);
            } else if path.extension().is_some_and(|e| e == "lean") {
                let name = path.strip_prefix(root).expect("below the root");
                let text = std::fs::read_to_string(&path).expect("a source file");
                out.push((name.to_string_lossy().into_owned(), text));
            }
        }
    }

    /// The lists written by hand here are the toolchain's: [`BUILTIN_NODE_KINDS`] every
    /// `registerBuiltinNodeKind` of its sources, [`LITERAL_KINDS`] its `isLitKind`; and nothing
    /// but a parser's registration calls `addSyntaxNodeKind`, except five kinds of the HTML
    /// syntax, each of which is a parser constant of the toolchain (and so in doubt:
    /// [`ValidKinds::in_doubt`]).
    #[test]
    #[ignore = "reads the toolchain's sources (OXILEAN_LEAN_SYSROOT)"]
    fn the_built_in_kinds_are_those_of_the_toolchain() {
        let sysroot = std::env::var_os("OXILEAN_LEAN_SYSROOT").expect("OXILEAN_LEAN_SYSROOT");
        let root = std::path::Path::new(&sysroot).join("src/lean");
        let mut files = Vec::new();
        sources(&root, &root, &mut files);
        let text_of = |path: &str| {
            let found = files.iter().find(|(p, _)| p == path);
            found.map(|(_, text)| text.as_str()).expect("a source file")
        };
        // `abbrev numLitKind : SyntaxNodeKind := `num`.
        let prelude = text_of("Init/Prelude.lean");
        let value = |constant: &str| {
            let head = format!("abbrev {constant} : SyntaxNodeKind := `");
            let line = prelude.lines().find_map(|l| l.strip_prefix(&head));
            line.expect("a kind of the prelude").trim().to_owned()
        };
        // The lines of the sources that call `function`, in the order of their files.
        let calls = |function: &str| -> Vec<(&str, &str)> {
            let lines = files
                .iter()
                .flat_map(|(path, text)| text.lines().map(move |l| (path.as_str(), l.trim())));
            let is_call = |(_, l): &(&str, &str)| l.contains(function) && !l.starts_with("def ");
            let mut found: Vec<_> = lines.filter(is_call).collect();
            found.sort_unstable();
            found
        };
        let mut built_in: Vec<String> = calls("registerBuiltinNodeKind")
            .into_iter()
            .map(|(path, line)| {
                let kind = line
                    .strip_prefix("registerBuiltinNodeKind ")
                    .expect("a call on a line of its own");
                match kind.strip_prefix("``") {
                    // A constant of the namespace that has the name of the module.
                    Some(name) => {
                        let module = path.trim_end_matches(".lean").replace('/', ".");
                        format!("{module}.{name}")
                    }
                    None => value(kind),
                }
            })
            .collect();
        built_in.sort_unstable();
        let mut listed = BUILTIN_NODE_KINDS.map(str::to_owned);
        listed.sort_unstable();
        assert_eq!(built_in, listed);

        let (_, body) = text_of("Lean/Syntax.lean")
            .split_once("def isLitKind (k : SyntaxNodeKind) : Bool :=")
            .expect("isLitKind");
        let body = body.trim_start().lines().next().expect("a line");
        let tests: Vec<String> = body
            .split("||")
            .map(|t| value(t.trim().strip_prefix("k == ").expect("a comparison")))
            .collect();
        assert_eq!(tests, LITERAL_KINDS);

        let entered: Vec<(&str, &str)> = calls("addSyntaxNodeKind");
        let html = "modifyEnv (addSyntaxNodeKind · (`Lean.Html.Syntax ++ k))";
        assert_eq!(
            entered,
            [
                ("Lean/Data/Html/Syntax.lean", html),
                (
                    "Lean/Parser/Extension.lean",
                    "kinds.forM fun kind _ => modifyEnv fun env => addSyntaxNodeKind env kind"
                ),
            ]
        );
        let kinds = "for k in [`text, `comment, `attrVal, `attr, `content] do";
        assert!(text_of("Lean/Data/Html/Syntax.lean").contains(kinds));
    }
}
