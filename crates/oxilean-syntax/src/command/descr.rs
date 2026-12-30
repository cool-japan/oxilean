//! **`Lean.Elab.Term.toParserDescr`** (`Lean/Elab/Syntax.lean`, lines 121-285): from the items
//! of a `syntax` command (category `stx`) to the [`DescrTree`] the elaborated definition holds.
//!
//! The port follows `process` case by case: sequences (`processSeq`, with the left-recursion
//! check `checkLeftRec` that makes a parser trailing), `choice`, `paren`, categories and parser
//! names (`processNullaryOrCat`, `resolveParserName`), aliases (`processAlias`: arguments
//! grouped by `ensureUnaryOutput` when the alias's `stackSz?` asks for it, lone string
//! literals under `orelse` wrapped in a `token.<sym>` node), `sepBy`/`sepBy1`, atoms
//! (`processAtom`: the first atom of a category whose identifier behaviour is not `default`
//! is non-reserved), `&"…"`, `unicode(…)`. Any other kind is a macro: the core rules of
//! [`super::stx_macros`] are applied and the result is processed again.
//!
//! What the elaborator does besides computing the description (term info, deprecation checks,
//! `recordExtraModUse`) has no effect on parsing and is not ported.

use super::env::{AliasInfo, CommandEnv};
use super::lit::is_valid_atom;
use super::outcome::{elab_error, not_implemented, ElabMessage, HandlerResult};
use super::prec::expand_opt_precedence;
use super::stx_macros::{expand, stx_kinds};
use crate::grammar::DescrTree;
use crate::name::Name;
use crate::parser::{LeadingIdentBehavior, ParserResolution, Prec};
use crate::syntax::lit::is_str_lit;
use crate::syntax::{kinds, Syntax};

/// `ToParserDescrContext`.
#[derive(Clone, Copy)]
struct Ctx<'c> {
    cat_name: &'c Name,
    first: bool,
    left_rec: bool,
    behavior: LeadingIdentBehavior,
}

/// A processed item: the description and the number of nodes it pushes (`Term × Nat`).
struct Item {
    tree: DescrTree,
    stack_sz: usize,
}

/// The result of [`to_parser_descr`].
#[derive(Clone, Debug, PartialEq)]
pub struct ParserDescrResult {
    /// The description (without the outer `node`/`trailingNode`).
    pub tree: DescrTree,
    /// `some lhsPrec` when the syntax is left-recursive (a trailing parser).
    pub lhs_prec: Option<Prec>,
    /// The parser constants the description refers to (`ref` and `parser` nodes), in order.
    pub refs: Vec<Name>,
    /// Those of them that are descriptions (`ref` nodes): they stand in the definition as
    /// identifiers, which Lean reads again.
    pub idents: Vec<Name>,
}

/// The recursion bound of macro expansion (`maxRecDepth` default).
const MAX_DEPTH: usize = 512;

struct Process<'e> {
    env: &'e dyn CommandEnv,
    lhs_prec: Option<Prec>,
    refs: Vec<Name>,
    idents: Vec<Name>,
    depth: usize,
}

/// **`toParserDescr stx catName`**: the description of `stx` for the category `cat_name`
/// (anonymous for a syntax abbreviation).
pub fn to_parser_descr(
    env: &dyn CommandEnv,
    stx: &Syntax,
    cat_name: &Name,
) -> HandlerResult<ParserDescrResult> {
    // `Parser.leadingIdentBehavior env catName`: `default` for an unknown category.
    let behavior = env
        .category(cat_name)
        .map_or(LeadingIdentBehavior::Default, |c| c.behavior);
    let mut p = Process {
        env,
        lhs_prec: None,
        refs: Vec::new(),
        idents: Vec::new(),
        depth: 0,
    };
    let ctx = Ctx {
        cat_name,
        first: true,
        left_rec: true,
        behavior,
    };
    let item = p.process(stx, ctx)?;
    Ok(ParserDescrResult {
        tree: item.tree,
        lhs_prec: p.lhs_prec,
        refs: p.refs,
        idents: p.idents,
    })
}

/// `ensureUnaryOutput`: a description that pushes other than one node is wrapped in `group`.
fn ensure_unary_output(item: Item) -> DescrTree {
    if item.stack_sz != 1 {
        DescrTree::Unary {
            alias: Name::mk_simple("group"),
            p: Box::new(item.tree),
        }
    } else {
        item.tree
    }
}

/// `withNestedParser`.
fn nested(ctx: Ctx<'_>) -> Ctx<'_> {
    Ctx {
        left_rec: false,
        first: false,
        ..ctx
    }
}

/// `mkParserSeq`: left-nested `andthen`, stack sizes summed; an empty sequence is unsupported.
fn mk_parser_seq(items: Vec<Item>) -> HandlerResult<Item> {
    let mut iter = items.into_iter();
    let Some(first) = iter.next() else {
        return elab_error("unsupported syntax (empty sequence, `mkParserSeq`)");
    };
    Ok(iter.fold(first, |acc, d| Item {
        tree: DescrTree::Binary {
            alias: Name::mk_simple("andthen"),
            p: Box::new(acc.tree),
            q: Box::new(d.tree),
        },
        stack_sz: acc.stack_sz + d.stack_sz,
    }))
}

/// `getParserAliasInfo`: the registered information, or the default `{}` (`declName`
/// anonymous, `stackSz? := some 1`, `autoGroupArgs := true`).
fn alias_info(env: &dyn CommandEnv, alias: &Name) -> (AliasInfo, bool) {
    match env.alias_info(alias) {
        Some(info) => (info, true),
        None => (
            AliasInfo {
                decl_name: Name::anonymous(),
                arity: 0,
                stack_sz: Some(1),
                auto_group_args: true,
                kind: None,
            },
            false,
        ),
    }
}

impl Process<'_> {
    fn process(&mut self, stx: &Syntax, ctx: Ctx<'_>) -> HandlerResult<Item> {
        let k = stx_kinds();
        let kind = stx.get_kind();
        if kind == *kinds::null() {
            self.process_seq(stx, ctx)
        } else if kind == *kinds::choice() {
            self.process(stx.get_arg(0), ctx)
        } else if kind == k.paren {
            self.process(stx.get_arg(1), ctx)
        } else if kind == k.cat {
            self.process_nullary_or_cat(stx, ctx)
        } else if kind == k.unary {
            self.process_alias(stx.get_arg(0), &[stx.get_arg(2)], ctx)
        } else if kind == k.binary {
            self.process_alias(stx.get_arg(0), &[stx.get_arg(2), stx.get_arg(4)], ctx)
        } else if kind == k.sep_by {
            self.process_sep_by(stx, ctx, false)
        } else if kind == k.sep_by1 {
            self.process_sep_by(stx, ctx, true)
        } else if kind == k.atom {
            process_atom(stx, ctx)
        } else if kind == k.non_reserved {
            Ok(Item {
                tree: DescrTree::NonReservedSymbol {
                    val: valid_atom(stx.get_arg(1))?,
                    include_ident: false,
                },
                stack_sz: 1,
            })
        } else if kind == k.unicode_atom {
            Ok(Item {
                tree: DescrTree::UnicodeSymbol {
                    val: valid_atom(stx.get_arg(1))?,
                    ascii: valid_atom(stx.get_arg(3))?,
                    preserve_for_pp: !stx.get_arg(4).is_none(),
                },
                stack_sz: 1,
            })
        } else {
            // `Term.expandMacroReportingDeprecated?`, then `process` on the expansion.
            match expand(stx) {
                Some(expanded) => {
                    if self.depth >= MAX_DEPTH {
                        return not_implemented("maximum recursion depth in `stx` macros");
                    }
                    self.depth += 1;
                    let out = self.process(&expanded, ctx);
                    self.depth -= 1;
                    out
                }
                None => not_implemented(format!(
                    "syntax kind {kind} of category `stx`: no core macro rule (user-declared \
                     rules are not ported)"
                )),
            }
        }
    }

    /// `checkLeftRec`.
    fn check_left_rec(&mut self, stx: &Syntax, ctx: Ctx<'_>) -> HandlerResult<bool> {
        if !(ctx.first && stx.get_kind() == stx_kinds().cat) {
            return Ok(false);
        }
        let cat = stx.get_arg(0).get_id().erase_macro_scopes();
        if cat != *ctx.cat_name {
            return Ok(false);
        }
        let prec = expand_opt_precedence(stx.get_arg(1))?;
        if !ctx.left_rec {
            return elab_error(format!(
                "invalid occurrence of `{cat}`, parser algorithm does not allow this form of \
                 left recursion"
            ));
        }
        // `markAsTrailingParser (prec?.getD 0)`.
        #[allow(unused_mut)]
        let mut lhs_prec = prec.unwrap_or(0);
        #[cfg(feature = "instrument-faults")]
        if super::has_fault(self.env, super::CommandFault::DropLeftRecPrec) {
            lhs_prec = 0;
        }
        self.lhs_prec = Some(lhs_prec);
        Ok(true)
    }

    /// `processSeq`.
    fn process_seq(&mut self, stx: &Syntax, ctx: Ctx<'_>) -> HandlerResult<Item> {
        let args = stx.get_args();
        if self.check_left_rec(stx.get_arg(0), ctx)? {
            if args.len() == 1 {
                return elab_error("invalid atomic left recursive syntax");
            }
            let mut items = Vec::with_capacity(args.len() - 1);
            for arg in &args[1..] {
                items.push(self.process(arg, nested(ctx))?);
            }
            mk_parser_seq(items)
        } else {
            let mut items = Vec::with_capacity(args.len());
            for (i, arg) in args.iter().enumerate() {
                let inner = Ctx {
                    first: ctx.first && i == 0,
                    ..ctx
                };
                items.push(self.process(arg, inner)?);
            }
            mk_parser_seq(items)
        }
    }

    /// `processParserCategory`.
    fn process_parser_category(&mut self, stx: &Syntax, ctx: Ctx<'_>) -> HandlerResult<Item> {
        let cat_name = stx.get_arg(0).get_id().erase_macro_scopes();
        if ctx.first && cat_name == *ctx.cat_name {
            return elab_error("invalid atomic left recursive syntax");
        }
        let prec = expand_opt_precedence(stx.get_arg(1))?.unwrap_or(0);
        Ok(Item {
            tree: DescrTree::Cat {
                cat: cat_name,
                prec,
            },
            stack_sz: 1,
        })
    }

    /// `processAlias`.
    fn process_alias(
        &mut self,
        id: &Syntax,
        args: &[&Syntax],
        ctx: Ctx<'_>,
    ) -> HandlerResult<Item> {
        let alias_name = id.get_id().erase_macro_scopes();
        let (info, registered) = alias_info(self.env, &alias_name);
        let mut processed = Vec::with_capacity(args.len());
        for arg in args {
            processed.push(self.process(arg, nested(ctx))?);
        }
        // Wrap lone string literals in `<|>` in a dedicated node (#1275).
        if alias_name == Name::mk_simple("orelse") {
            processed = args
                .iter()
                .zip(processed)
                .map(|(arg, item)| wrap_lone_token(arg, item))
                .collect();
        }
        let (trees, stack_sz) = match info.stack_sz {
            Some(sz) if !info.auto_group_args => (
                processed.into_iter().map(|i| i.tree).collect::<Vec<_>>(),
                sz,
            ),
            Some(sz) => (processed.into_iter().map(ensure_unary_output).collect(), sz),
            None => {
                let sum = processed.iter().map(|i| i.stack_sz).sum();
                (processed.into_iter().map(|i| i.tree).collect(), sum)
            }
        };
        // `ensureConstantParserAlias` / `ensureUnaryParserAlias` / `ensureBinaryParserAlias`.
        let arity = u8::try_from(trees.len()).unwrap_or(u8::MAX);
        if !registered {
            return elab_error(format!("parser `{alias_name}` was not found"));
        }
        if info.arity != arity {
            return elab_error(format!(
                "parser `{alias_name}` takes {} arguments, {arity} given",
                info.arity
            ));
        }
        #[cfg(feature = "instrument-faults")]
        let trees: Vec<DescrTree> = if alias_name == Name::mk_simple("optional")
            && super::has_fault(self.env, super::CommandFault::DropOptionalToken)
        {
            trees.into_iter().map(drop_first_symbol).collect()
        } else {
            trees
        };
        let mut trees = trees.into_iter();
        let tree = match (trees.next(), trees.next()) {
            (None, _) => DescrTree::Const { alias: alias_name },
            (Some(p), None) => DescrTree::Unary {
                alias: alias_name,
                p: Box::new(p),
            },
            (Some(p), Some(q)) => DescrTree::Binary {
                alias: alias_name,
                p: Box::new(p),
                q: Box::new(q),
            },
        };
        Ok(Item { tree, stack_sz })
    }

    /// `processNullaryOrCat`.
    fn process_nullary_or_cat(&mut self, stx: &Syntax, ctx: Ctx<'_>) -> HandlerResult<Item> {
        let ident = stx.get_arg(0);
        let id = ident.get_id().erase_macro_scopes();
        let mut found = self.env.resolve_parser_name(ident);
        if found.len() > 1 {
            return elab_error(format!("ambiguous parser {id}"));
        }
        match found.pop() {
            Some(ParserResolution::Parser {
                decl_name,
                is_descr: true,
            }) => {
                // `elabParserName?`'s parser case (`Lean/Elab/Syntax.lean`, lines 99-101).
                super::env::check_parser_meta(self.env, &decl_name)?;
                ensure_no_prec(stx)?;
                self.refs.push(decl_name.clone());
                self.idents.push(decl_name.clone());
                Ok(Item {
                    tree: DescrTree::Ref { decl: decl_name },
                    stack_sz: 1,
                })
            }
            Some(ParserResolution::Parser {
                decl_name,
                is_descr: false,
            }) => {
                super::env::check_parser_meta(self.env, &decl_name)?;
                ensure_no_prec(stx)?;
                // Prefer the parser alias over the base declaration (#2249).
                if alias_info(self.env, &id).0.decl_name == decl_name {
                    return self.process_alias(ident, &[], ctx);
                }
                self.refs.push(decl_name.clone());
                Ok(Item {
                    tree: DescrTree::Parser { decl: decl_name },
                    stack_sz: 1,
                })
            }
            Some(ParserResolution::Category(cat)) => {
                // `elabParserName?`'s category case (`Lean/Elab/Syntax.lean`, lines 93-95).
                super::env::check_category_public(self.env, &cat)?;
                self.process_parser_category(stx, ctx)
            }
            Some(ParserResolution::Alias(_)) => {
                ensure_no_prec(stx)?;
                self.process_alias(ident, &[], ctx)
            }
            None => elab_error(ElabMessage::unknown_parser(ident, &id)),
        }
    }

    /// `processSepBy`, `processSepBy1`.
    fn process_sep_by(&mut self, stx: &Syntax, ctx: Ctx<'_>, one: bool) -> HandlerResult<Item> {
        let p = ensure_unary_output(self.process(stx.get_arg(1), nested(ctx))?);
        let Some(sep) = is_str_lit(stx.get_arg(3)) else {
            return elab_error("separator of `sepBy` is not a string literal");
        };
        let psep = if stx.get_arg(4).is_none() {
            DescrTree::Symbol { val: sep.clone() }
        } else {
            ensure_unary_output(self.process(stx.get_arg(4).get_arg(1), nested(ctx))?)
        };
        let allow_trailing_sep = !stx.get_arg(5).is_none();
        let (p, psep) = (Box::new(p), Box::new(psep));
        let tree = if one {
            DescrTree::SepBy1 {
                p,
                sep,
                psep,
                allow_trailing_sep,
            }
        } else {
            DescrTree::SepBy {
                p,
                sep,
                psep,
                allow_trailing_sep,
            }
        };
        Ok(Item { tree, stack_sz: 1 })
    }
}

/// `ensureNoPrec`.
fn ensure_no_prec(stx: &Syntax) -> HandlerResult<()> {
    if stx.get_arg(1).is_none() {
        Ok(())
    } else {
        elab_error("unexpected precedence")
    }
}

/// `validAtom`.
fn valid_atom(stx: &Syntax) -> HandlerResult<String> {
    let Some(atom) = is_str_lit(stx) else {
        return elab_error("unsupported syntax (atom is not a string literal)");
    };
    if !is_valid_atom(&atom) {
        return elab_error(format!("invalid atom {atom:?}"));
    }
    Ok(atom)
}

/// `processAtom`.
fn process_atom(stx: &Syntax, ctx: Ctx<'_>) -> HandlerResult<Item> {
    let atom = valid_atom(stx.get_arg(0))?;
    let tree = if ctx.behavior != LeadingIdentBehavior::Default && ctx.first {
        DescrTree::NonReservedSymbol {
            val: atom,
            include_ident: false,
        }
    } else {
        DescrTree::Symbol { val: atom }
    };
    Ok(Item { tree, stack_sz: 1 })
}

/// The `orelse` case of `processAlias`: an argument that is exactly one `&"sym"` or `"sym"`
/// item becomes `nodeWithAntiquot sym (token ++ sym) p`.
fn wrap_lone_token(arg: &Syntax, item: Item) -> Item {
    let k = stx_kinds();
    let [single] = arg.get_args() else {
        return item;
    };
    let sym = if single.is_of_kind(&k.non_reserved) {
        single.get_arg(1)
    } else if single.is_of_kind(&k.atom) {
        single.get_arg(0)
    } else {
        return item;
    };
    // `sym.getString`: the decoded value (the empty string when it does not decode).
    let sym = is_str_lit(sym).unwrap_or_default();
    Item {
        tree: DescrTree::NodeWithAntiquot {
            name: sym.clone(),
            kind: Name::mk_str(&Name::mk_simple("token"), &sym),
            p: Box::new(item.tree),
        },
        stack_sz: 1,
    }
}

/// FAULT (`DropOptionalToken`): the first symbol of a sequence is left out.
#[cfg(feature = "instrument-faults")]
fn drop_first_symbol(tree: DescrTree) -> DescrTree {
    match tree {
        DescrTree::Binary { alias, p, q } => match *p {
            DescrTree::Symbol { .. } => *q,
            p => DescrTree::Binary {
                alias,
                p: Box::new(drop_first_symbol(p)),
                q,
            },
        },
        DescrTree::Unary { alias, p } => DescrTree::Unary {
            alias,
            p: Box::new(drop_first_symbol(*p)),
        },
        other => other,
    }
}
