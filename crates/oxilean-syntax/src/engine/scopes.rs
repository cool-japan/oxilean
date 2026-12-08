//! **What `open … in` and `set_option … in` change while the rest of a command is parsed**
//! (`Lean/Parser/Extension.lean`: `withNamespaces`, `withOpenDeclFnCore`, `withOpenFn`,
//! `withOpenDeclFn`, `withSetOptionValueFnCore`, `withSetOptionFn`, `withSetOptionValueFn`;
//! rules E41 and E47).
//!
//! All of them read the syntax already on the stack (the `open` declaration or the option name
//! and value that were just parsed) and run the following parser in a context changed through
//! [`adapt_uncacheable_context_fn`]: the parser cache is empty while it runs, the **token
//! cache is not touched**. `withNamespaces` replaces the environment view by the one with the
//! scoped entries of the resolved namespaces activated ([`crate::parser::ParserEnv::activate_scoped`],
//! in the order of the identifiers and of their resolutions) and takes the token table from
//! that view, together, as Lean does.

use crate::env::context::set_option_value;
use crate::name::Name;
use crate::parser::{
    adapt_uncacheable_context_fn, OpenDecl, ParserContext, ParserContextCore, ParserFn, ParserState,
};
use crate::syntax::Syntax;
use std::sync::{Arc, OnceLock};

macro_rules! kind_name {
    ($fn_name:ident, $text:literal) => {
        fn $fn_name() -> &'static Name {
            static NAME: OnceLock<Name> = OnceLock::new();
            NAME.get_or_init(|| Name::dotted($text))
        }
    };
}

kind_name!(open_simple_kind, "Lean.Parser.Command.openSimple");
kind_name!(open_scoped_kind, "Lean.Parser.Command.openScoped");
kind_name!(open_kind, "Lean.Parser.Command.open");
kind_name!(set_option_kind, "Lean.Parser.Command.set_option");

/// The private `withNamespaces ids addOpenSimple p`: for each identifier in order, its
/// namespaces (`ResolveName.resolveNamespace` against the context as changed so far); for each
/// namespace, an `OpenDecl.simple ns []` in front of the open declarations when
/// `add_open_simple`, and its scoped entries activated. Then the token table of the resulting
/// environment. `p` runs in that context ([`adapt_uncacheable_context_fn`], always, also when
/// nothing changed).
pub fn with_namespaces(ids: Vec<Name>, add_open_simple: bool, p: ParserFn) -> ParserFn {
    adapt_uncacheable_context_fn(
        move |c: &ParserContextCore| {
            let mut core = c.clone();
            for id in &ids {
                let nss = core.module.env.resolve_namespace(
                    &core.module.curr_namespace,
                    &core.module.open_decls,
                    id,
                );
                for ns in nss {
                    if add_open_simple {
                        core.module = core.module.push_open_decl(OpenDecl::Simple {
                            ns: ns.clone(),
                            except: Vec::new(),
                        });
                    }
                    if let Some(env) = core.module.env.activate_scoped(&ns) {
                        core.module.env = env;
                    }
                }
            }
            core.tokens = core.module.env.token_table();
            core
        },
        p,
    )
}

/// The identifiers of the arguments of `stx[i]` (`stx[i].getArgs.map getId`).
fn arg_ids(stx: &Syntax, i: usize) -> Vec<Name> {
    stx.get_arg(i)
        .get_args()
        .iter()
        .map(|a| a.get_id().clone())
        .collect()
}

/// `withOpenDeclFnCore openDeclStx p`: `openSimple` opens and activates its identifiers,
/// `openScoped` activates the identifiers after `scoped` without opening them; `openOnly`,
/// `openHiding`, `openRenaming` and anything else run `p` unchanged.
pub fn with_open_decl_fn_core(
    open_decl: &Syntax,
    p: &ParserFn,
    c: &ParserContext,
    s: &mut ParserState,
) {
    if open_decl.is_of_kind(open_simple_kind()) {
        with_namespaces(arg_ids(open_decl, 0), true, p.clone())(c, s);
    } else if open_decl.is_of_kind(open_scoped_kind()) {
        with_namespaces(arg_ids(open_decl, 1), false, p.clone())(c, s);
    } else {
        p(c, s);
    }
}

/// `withOpenFn p`: when the top of the stack is an `open` command, its declaration
/// ([`with_open_decl_fn_core`] on `stx[1]`) around `p`; otherwise `p`.
pub fn with_open_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if s.stack_size() > 0 {
            let stx = s.stack_back();
            if stx.is_of_kind(open_kind()) {
                with_open_decl_fn_core(stx.get_arg(1), &p, c, s);
                return;
            }
        }
        p(c, s);
    })
}

/// `withOpenDeclFn p`: the open declaration on top of the stack around `p`.
pub fn with_open_decl_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if s.stack_size() > 0 {
            let stx = s.stack_back();
            with_open_decl_fn_core(&stx, &p, c, s);
        } else {
            p(c, s);
        }
    })
}

/// The private `withSetOptionValueFnCore nameStx valStx p`: when the value is a string, a
/// numeral, `true` or `false` (`optionValueToDataValue?`), `p` runs with the option (its name
/// without macro scopes) set; otherwise `p` runs unchanged (the error is the elaborator's).
fn with_set_option_value_fn_core(
    name_stx: &Syntax,
    val_stx: &Syntax,
    p: &ParserFn,
    c: &ParserContext,
    s: &mut ParserState,
) {
    if crate::env::context::option_value_to_data_value(val_stx).is_none() {
        p(c, s);
        return;
    }
    let name_stx = name_stx.clone();
    let val_stx = val_stx.clone();
    adapt_uncacheable_context_fn(
        move |core: &ParserContextCore| {
            let mut core = core.clone();
            core.module.options = set_option_value(&core.module.options, &name_stx, &val_stx);
            core
        },
        p.clone(),
    )(c, s);
}

/// `withSetOptionFn p`: when the top of the stack is a `set_option` command, its option set
/// around `p` (name `stx[1]`, value `stx[3]`); otherwise `p`.
pub fn with_set_option_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        if s.stack_size() > 0 {
            let stx = s.stack_back();
            if stx.is_of_kind(set_option_kind()) {
                with_set_option_value_fn_core(stx.get_arg(1), stx.get_arg(3), &p, c, s);
                return;
            }
        }
        p(c, s);
    })
}

/// `withSetOptionValueFn p`: with at least three elements on the stack, the option named by the
/// element two below the top set to the value on top, around `p`.
pub fn with_set_option_value_fn(p: ParserFn) -> ParserFn {
    Arc::new(move |c: &ParserContext, s: &mut ParserState| {
        let sz = s.stack_size();
        if sz >= 3 {
            let name = s.stx_stack.get(sz - 3).cloned().unwrap_or_default();
            let val = s.stack_back();
            with_set_option_value_fn_core(&name, &val, &p, c, s);
        } else {
            p(c, s);
        }
    })
}
