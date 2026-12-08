//! The description compiler: [`Compiler`], the implementation of [`GrammarCompiler`] for any
//! [`ParserAlgebra`] and any [`ConstSource`].
//!
//! It evaluates both tree vocabularies of the dump: descriptions ("c" trees,
//! `compileParserDescrCore`) and walked expressions ("t" trees). Constants are evaluated on
//! demand and **once** per compiler (a table of results; a constant that is met again while it
//! is being evaluated is a [`CompileError::Cycle`]). One thread evaluates at a time (a
//! re-entrant evaluation lock): a thread that needs a constant another thread is evaluating
//! waits for its result instead of taking it for a cycle; found results are read without the
//! lock. Applications with fewer arguments than a
//! function takes give a [`Value::Fn`] (partial application); with more, the result is applied
//! to the rest.
//!
//! Nothing here is keyed on the name of a particular syntax. The only constant names the
//! compiler knows are those `compileParserDescrCore` itself names (`leadingNode`,
//! `trailingNode`, `symbol`, `nonReservedSymbol`, `unicodeSymbol`, `categoryParser`,
//! `withCache`, `nodeWithAntiquot`, `sepBy`, `sepBy1`: [`DESCR_CONSTS`], which the dump lists as
//! [`crate::grammar::DumpStats::descr_consts`]), and they are evaluated like any other constant:
//! from the source when it defines them, natively otherwise. Aliases are evaluated from their
//! values ([`crate::grammar::AliasRecord::value`]).

use super::combinators::trim_ascii;
use super::compile::{
    AliasDef, CompileError, ConstDef, ConstSource, FnValue, GrammarCompiler, ParserAlgebra, Value,
};
use super::tree::{DescrTree, ExprTree};
use crate::name::Name;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, Weak};
use std::thread::ThreadId;

/// The constants `compileParserDescrCore` maps the nodes of a description to.
mod descr_consts {
    pub const LEADING_NODE: &str = "Lean.Parser.leadingNode";
    pub const TRAILING_NODE: &str = "Lean.Parser.trailingNode";
    pub const SYMBOL: &str = "Lean.Parser.symbol";
    pub const NON_RESERVED_SYMBOL: &str = "Lean.Parser.nonReservedSymbol";
    pub const UNICODE_SYMBOL: &str = "Lean.Parser.unicodeSymbol";
    pub const CATEGORY_PARSER: &str = "Lean.Parser.categoryParser";
    pub const WITH_CACHE: &str = "Lean.Parser.withCache";
    pub const NODE_WITH_ANTIQUOT: &str = "Lean.Parser.nodeWithAntiquot";
    pub const SEP_BY: &str = "Lean.Parser.sepBy";
    pub const SEP_BY1: &str = "Lean.Parser.sepBy1";
}

/// **The constants the description compiler applies** (`compileParserDescrCore`, Lean's
/// `Lean/Parser/Extension.lean`), sorted. A grammar must define each of them (a `def` record, or
/// native code for a primitive); a dump lists the same set in
/// [`crate::grammar::DumpStats::descr_consts`], read from Lean's implementation, and the test
/// `grammar_gate` checks that the two lists are equal.
pub const DESCR_CONSTS: [&str; 10] = [
    descr_consts::CATEGORY_PARSER,
    descr_consts::LEADING_NODE,
    descr_consts::NODE_WITH_ANTIQUOT,
    descr_consts::NON_RESERVED_SYMBOL,
    descr_consts::SEP_BY,
    descr_consts::SEP_BY1,
    descr_consts::SYMBOL,
    descr_consts::TRAILING_NODE,
    descr_consts::UNICODE_SYMBOL,
    descr_consts::WITH_CACHE,
];

/// The state of a constant in the table of a compiler.
enum Slot<P> {
    /// Being evaluated: meeting it again is a cycle.
    Evaluating,
    /// Evaluated (successfully or not).
    Done(Result<Value<P>, CompileError>),
}

struct Inner<A: ParserAlgebra, S> {
    algebra: A,
    source: S,
    consts: Mutex<HashMap<Name, Slot<A::Parser>>>,
    evaluation: EvalLock,
    base: Option<Layered<A, S>>,
}

/// Which constants a layered compiler evaluates itself: `true` for those its own layer defines.
pub type OwnsConst = Arc<dyn Fn(&Name) -> bool + Send + Sync>;

/// The compiler below a layered one, and the constants the layered one keeps.
struct Layered<A: ParserAlgebra, S> {
    below: Compiler<A, S>,
    owns: OwnsConst,
}

/// The re-entrant lock held while constants are evaluated: its owner and how deeply it holds
/// the lock. Without it, two threads evaluating constants of one compiler at once would see
/// each other's [`Slot::Evaluating`] as a cycle and store that error for good.
#[derive(Default)]
struct EvalLock {
    owner: Mutex<Option<(ThreadId, usize)>>,
    free: Condvar,
}

/// The evaluation lock, held: released when dropped.
struct EvalGuard<'a> {
    lock: &'a EvalLock,
}

impl EvalLock {
    fn state(&self) -> MutexGuard<'_, Option<(ThreadId, usize)>> {
        // Every write is a single assignment, so a poisoned lock is consistent.
        self.owner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Takes the lock for this thread (again, if it holds it already).
    fn acquire(&self) -> EvalGuard<'_> {
        let me = std::thread::current().id();
        let mut owner = self.state();
        loop {
            match *owner {
                None => {
                    *owner = Some((me, 1));
                    break;
                }
                Some((id, depth)) if id == me => {
                    *owner = Some((id, depth + 1));
                    break;
                }
                Some(_) => {
                    owner = self.free.wait(owner).unwrap_or_else(|p| p.into_inner());
                }
            }
        }
        EvalGuard { lock: self }
    }
}

impl Drop for EvalGuard<'_> {
    fn drop(&mut self) {
        let mut owner = self.lock.state();
        *owner = match *owner {
            Some((id, depth)) if depth > 1 => Some((id, depth - 1)),
            _ => None,
        };
        if owner.is_none() {
            self.lock.free.notify_all();
        }
    }
}

/// The variables in scope while a tree is evaluated: the arguments of the definition (the
/// `param` nodes) and the variables of enclosing `lam` nodes (innermost last).
struct Scope<P> {
    args: Arc<[Value<P>]>,
    vars: Vec<(String, Value<P>)>,
}

impl<P: Clone> Clone for Scope<P> {
    fn clone(&self) -> Self {
        Scope {
            args: self.args.clone(),
            vars: self.vars.clone(),
        }
    }
}

/// **The compiler**, generic in the algebra (what a parser is) and in the source of
/// definitions.
///
/// Cloning is cheap and shares the table of evaluated constants.
pub struct Compiler<A: ParserAlgebra, S> {
    inner: Arc<Inner<A, S>>,
}

impl<A: ParserAlgebra, S> Clone for Compiler<A, S> {
    fn clone(&self) -> Self {
        Compiler {
            inner: self.inner.clone(),
        }
    }
}

/// The bounds a compiler needs: function values ([`Value::Fn`]) capture the compiler and must be
/// `Send + Sync + 'static`.
pub trait CompilerParts: Send + Sync + 'static {}
impl<T: Send + Sync + 'static> CompilerParts for T {}

impl<A, S> Compiler<A, S>
where
    A: ParserAlgebra + CompilerParts,
    A::Parser: CompilerParts,
    S: ConstSource + CompilerParts,
{
    /// A compiler with an empty table.
    pub fn new(algebra: A, source: S) -> Self {
        Compiler {
            inner: Arc::new(Inner {
                algebra,
                source,
                consts: Mutex::new(HashMap::new()),
                evaluation: EvalLock::default(),
                base: None,
            }),
        }
    }

    /// A **layered compiler**: the constants for which `owns` answers `true` (those the top
    /// layer of `source` defines) are evaluated by this compiler over `source`; every other
    /// constant is the value `below` has for it (evaluated once there, shared by every compiler
    /// layered on it). A constant `below` does not know is evaluated here (an `opaque` stub of
    /// the top layer then answers as it would without layering).
    ///
    /// `below` must be a compiler over the lower layers of `source`: the constants of a lower
    /// layer cannot refer to those of a higher one (Lean's constants are defined before they
    /// are used and never redefined), so the value of a lower constant is the same in both.
    pub fn layered(algebra: A, source: S, below: Compiler<A, S>, owns: OwnsConst) -> Self {
        Compiler {
            inner: Arc::new(Inner {
                algebra,
                source,
                consts: Mutex::new(HashMap::new()),
                evaluation: EvalLock::default(),
                base: Some(Layered { below, owns }),
            }),
        }
    }

    /// The compiler below a layered one.
    pub fn below(&self) -> Option<&Compiler<A, S>> {
        self.inner.base.as_ref().map(|l| &l.below)
    }

    /// The algebra.
    pub fn algebra(&self) -> &A {
        &self.inner.algebra
    }

    /// The source of definitions.
    pub fn source(&self) -> &S {
        &self.inner.source
    }

    /// The number of constants evaluated so far (successfully or not) by this compiler (for a
    /// layered compiler: not counting those of the compiler below).
    pub fn evaluated_count(&self) -> usize {
        self.inner.table().len()
    }

    /// The names of the constants evaluated so far by this compiler (as
    /// [`Compiler::evaluated_count`] counts them), sorted by their text.
    pub fn evaluated_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.inner.table().keys().map(Name::to_string).collect();
        names.sort();
        names
    }

    /// Compiles the tree of a `parser` record or of a `def` record of form `descr`, whichever
    /// vocabulary it is in, to a parser.
    pub fn compile_tree(&self, tree: &super::tree::Tree) -> Result<A::Parser, CompileError> {
        match tree {
            super::tree::Tree::Descr(descr) => self.compile_descr(descr),
            super::tree::Tree::Expr(expr) => self.eval_expr(expr, &[])?.into_parser(),
        }
    }
}

impl<A, S> Inner<A, S>
where
    A: ParserAlgebra + CompilerParts,
    A::Parser: CompilerParts,
    S: ConstSource + CompilerParts,
{
    fn table(&self) -> MutexGuard<'_, HashMap<Name, Slot<A::Parser>>> {
        // A panic while the table is locked leaves it consistent (every write is a single
        // insert), so a poisoned lock is used as it is.
        self.consts
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn eval_const(self: &Arc<Self>, name: &Name) -> Result<Value<A::Parser>, CompileError> {
        if let Some(layered) = &self.base {
            if !(layered.owns)(name) {
                match layered.below.inner.eval_const(name) {
                    Err(CompileError::UnknownConstant(_)) | Err(CompileError::Unavailable(_)) => {}
                    found => return found,
                }
            }
        }
        if let Some(Slot::Done(result)) = self.table().get(name) {
            return result.clone();
        }
        // Only the holder of the evaluation lock evaluates, so a slot that is `Evaluating`
        // below is this thread's own: a cycle.
        let _evaluating = self.evaluation.acquire();
        {
            let mut table = self.table();
            match table.get(name) {
                Some(Slot::Done(result)) => return result.clone(),
                Some(Slot::Evaluating) => return Err(CompileError::Cycle(name.clone())),
                None => {
                    table.insert(name.clone(), Slot::Evaluating);
                }
            }
        }
        let result = self.eval_const_uncached(name).map_err(|error| match error {
            // Errors that already name a constant are not wrapped again.
            CompileError::In { .. }
            | CompileError::Cycle(_)
            | CompileError::UnknownConstant(_)
            | CompileError::Unavailable(_) => error,
            other => CompileError::In {
                name: name.clone(),
                error: Box::new(other),
            },
        });
        self.table()
            .insert(name.clone(), Slot::Done(result.clone()));
        result
    }

    fn eval_const_uncached(
        self: &Arc<Self>,
        name: &Name,
    ) -> Result<Value<A::Parser>, CompileError> {
        let def = match self.source.const_def(name) {
            Some(def) => def,
            None if self.algebra.native_arity(name).is_some() => ConstDef::Native,
            None => {
                return Err(omitted_primitive(name)
                    .unwrap_or_else(|| CompileError::UnknownConstant(name.clone())))
            }
        };
        match def {
            ConstDef::Descr { tree, .. } => Ok(Value::Parser(self.compile_descr(&tree)?)),
            ConstDef::Expr { params, body } => {
                if params.is_empty() {
                    self.eval(&body, &Scope::empty())
                } else {
                    let this = Arc::downgrade(self);
                    Ok(curry(
                        params.len(),
                        Arc::new(move |args: &[Value<A::Parser>]| {
                            upgrade(&this)?.eval(&body, &Scope::with_args(args))
                        }),
                    ))
                }
            }
            ConstDef::Native => self.native_value(name),
            ConstDef::Unavailable(_) => Err(CompileError::Unavailable(name.clone())),
        }
    }

    /// The value of a native constant: the result for arity 0, a function otherwise.
    fn native_value(self: &Arc<Self>, name: &Name) -> Result<Value<A::Parser>, CompileError> {
        let arity = self.algebra.native_arity(name).ok_or_else(|| {
            omitted_primitive(name).unwrap_or_else(|| CompileError::UnknownNative(name.to_string()))
        })?;
        if arity == 0 {
            return self.algebra.apply_native(name, &[]);
        }
        let this = Arc::downgrade(self);
        let name = name.clone();
        Ok(curry(
            arity,
            Arc::new(move |args: &[Value<A::Parser>]| {
                upgrade(&this)?.algebra.apply_native(&name, args)
            }),
        ))
    }

    /// A native constant applied to the arguments of a `prim` or `opaque` node.
    fn apply_native_node(
        self: &Arc<Self>,
        name: &Name,
        args: Vec<Value<A::Parser>>,
    ) -> Result<Value<A::Parser>, CompileError> {
        let value = self.native_value(name)?;
        apply(value, args)
    }

    fn compile_descr(self: &Arc<Self>, tree: &DescrTree) -> Result<A::Parser, CompileError> {
        use descr_consts as c;
        let parser = |p: &DescrTree| self.compile_descr(p).map(Value::Parser);
        let value = match tree {
            DescrTree::Const { alias } => self.alias_value(alias, Vec::new())?,
            DescrTree::Unary { alias, p } => self.alias_value(alias, vec![parser(p)?])?,
            DescrTree::Binary { alias, p, q } => {
                self.alias_value(alias, vec![parser(p)?, parser(q)?])?
            }
            DescrTree::Node { kind, prec, p } => self.call(
                c::LEADING_NODE,
                vec![
                    Value::Name(kind.clone()),
                    Value::Nat(u64::from(*prec)),
                    parser(p)?,
                ],
            )?,
            DescrTree::TrailingNode {
                kind,
                prec,
                lhs_prec,
                p,
            } => self.call(
                c::TRAILING_NODE,
                vec![
                    Value::Name(kind.clone()),
                    Value::Nat(u64::from(*prec)),
                    Value::Nat(u64::from(*lhs_prec)),
                    parser(p)?,
                ],
            )?,
            DescrTree::Symbol { val } => self.call(c::SYMBOL, vec![str_value(val)])?,
            DescrTree::NonReservedSymbol { val, include_ident } => self.call(
                c::NON_RESERVED_SYMBOL,
                vec![str_value(val), Value::Bool(*include_ident)],
            )?,
            DescrTree::UnicodeSymbol {
                val,
                ascii,
                preserve_for_pp,
            } => self.call(
                c::UNICODE_SYMBOL,
                vec![
                    str_value(val),
                    str_value(ascii),
                    Value::Bool(*preserve_for_pp),
                ],
            )?,
            DescrTree::Cat { cat, prec } => {
                if !self.source.is_category(cat) {
                    return Err(CompileError::UnknownCategory(cat.clone()));
                }
                self.call(
                    c::CATEGORY_PARSER,
                    vec![Value::Name(cat.clone()), Value::Nat(u64::from(*prec))],
                )?
            }
            DescrTree::Parser { decl } | DescrTree::Ref { decl } => self.eval_const(decl)?,
            DescrTree::NodeWithAntiquot { name, kind, p } => {
                // `withCache k (nodeWithAntiquot n k p (anonymous := true))`
                let inner = self.call(
                    c::NODE_WITH_ANTIQUOT,
                    vec![
                        str_value(name),
                        Value::Name(kind.clone()),
                        parser(p)?,
                        Value::Bool(true),
                    ],
                )?;
                self.call(c::WITH_CACHE, vec![Value::Name(kind.clone()), inner])?
            }
            DescrTree::SepBy {
                p,
                sep,
                psep,
                allow_trailing_sep,
            } => self.call(
                c::SEP_BY,
                vec![
                    parser(p)?,
                    str_value(sep),
                    parser(psep)?,
                    Value::Bool(*allow_trailing_sep),
                ],
            )?,
            DescrTree::SepBy1 {
                p,
                sep,
                psep,
                allow_trailing_sep,
            } => self.call(
                c::SEP_BY1,
                vec![
                    parser(p)?,
                    str_value(sep),
                    parser(psep)?,
                    Value::Bool(*allow_trailing_sep),
                ],
            )?,
        };
        value.into_parser()
    }

    /// The constant `name` (a name `compileParserDescrCore` uses) applied to `args`.
    fn call(
        self: &Arc<Self>,
        name: &str,
        args: Vec<Value<A::Parser>>,
    ) -> Result<Value<A::Parser>, CompileError> {
        let name = Name::dotted(name);
        let function = self.eval_const(&name)?;
        apply(function, args)
    }

    /// `AliasTable.getConst` / `getUnary` / `getBinary`, applied to the compiled arguments:
    /// the value of the alias as Lean registered it.
    fn alias_value(
        self: &Arc<Self>,
        alias: &Name,
        args: Vec<Value<A::Parser>>,
    ) -> Result<Value<A::Parser>, CompileError> {
        let AliasDef { arity, value, .. } = self
            .source
            .alias(alias)
            .ok_or_else(|| CompileError::UnknownAlias(alias.clone()))?;
        if usize::from(arity) != args.len() {
            return Err(CompileError::AliasArity {
                alias: alias.clone(),
                expected: usize::from(arity),
                found: args.len(),
            });
        }
        let tree = value.ok_or_else(|| CompileError::AliasWithoutValue(alias.clone()))?;
        let function = self.eval(&tree, &Scope::empty())?;
        apply(function, args)
    }

    fn eval(
        self: &Arc<Self>,
        tree: &ExprTree,
        scope: &Scope<A::Parser>,
    ) -> Result<Value<A::Parser>, CompileError> {
        let eval_all = |trees: &[ExprTree]| -> Result<Vec<Value<A::Parser>>, CompileError> {
            trees.iter().map(|t| self.eval(t, scope)).collect()
        };
        match tree {
            ExprTree::Prim { name, args, .. } | ExprTree::Opaque { name, args, .. } => {
                self.apply_native_node(name, eval_all(args)?)
            }
            ExprTree::Call { name, args, .. } => {
                let function = self.eval_const(name)?;
                apply(function, eval_all(args)?)
            }
            ExprTree::Ref { name } => self.eval_const(name),
            ExprTree::Param { i, name } => scope
                .args
                .get(*i as usize)
                .cloned()
                .ok_or_else(|| CompileError::Unbound(format!("parameter {name}"))),
            ExprTree::Apply { func, args } => {
                let function = self.eval(func, scope)?;
                apply(function, eval_all(args)?)
            }
            ExprTree::Lam { vars, body } => {
                if vars.is_empty() {
                    return self.eval(body, scope);
                }
                let this = Arc::downgrade(self);
                let body: Arc<ExprTree> = Arc::new((**body).clone());
                let vars = vars.clone();
                let outer = scope.clone();
                Ok(curry(
                    vars.len(),
                    Arc::new(move |values: &[Value<A::Parser>]| {
                        let mut inner = outer.clone();
                        inner
                            .vars
                            .extend(vars.iter().cloned().zip(values.iter().cloned()));
                        upgrade(&this)?.eval(&body, &inner)
                    }),
                ))
            }
            ExprTree::Var { name } => scope
                .vars
                .iter()
                .rev()
                .find(|(var, _)| var == name)
                .map(|(_, value)| value.clone())
                .ok_or_else(|| CompileError::Unbound(format!("variable {name}"))),
            ExprTree::If {
                on,
                uses,
                then,
                otherwise,
                ..
            } => {
                // v2: the condition is `on`. v1 (reading rule of the format): the condition is
                // `<parameter> = true` with that parameter as the only element of `uses`.
                let condition = match (on, uses.as_slice()) {
                    (Some(on), _) => self.eval(on, scope)?,
                    (None, [single]) => self.eval(single, scope)?,
                    (None, _) => {
                        return Err(CompileError::Unbound(
                            "condition of an `if` node without `on`".to_owned(),
                        ))
                    }
                };
                if condition.as_bool()? {
                    self.eval(then, scope)
                } else {
                    self.eval(otherwise, scope)
                }
            }
            ExprTree::Str { v, .. } => Ok(str_value(v)),
            ExprTree::Nat { v, .. } => Ok(Value::Nat(*v)),
            ExprTree::Name { v, .. } => Ok(Value::Name(v.clone())),
            ExprTree::Bool { v, .. } => Ok(Value::Bool(*v)),
            ExprTree::OptStr { v } => Ok(Value::OptStr(v.as_deref().map(Arc::from))),
            ExprTree::OptNat { v } => Ok(Value::OptNat(*v)),
            ExprTree::Int { v, .. } => Ok(Value::Int(*v)),
            ExprTree::Char { v, .. } => Ok(Value::Char(*v)),
            ExprTree::Strs { v, .. } => Ok(Value::Strs(
                v.iter().map(|s| Arc::from(s.as_str())).collect(),
            )),
            ExprTree::NameAppend { args } => {
                let mut result: Option<Name> = None;
                for arg in args {
                    let value = self.eval(arg, scope)?;
                    let name = value.as_name()?;
                    result = Some(match result {
                        None => name.clone(),
                        Some(prefix) => prefix.append(name),
                    });
                }
                Ok(Value::Name(result.unwrap_or_else(Name::anonymous)))
            }
            ExprTree::StrAppend { args } => {
                let mut result = String::new();
                for arg in args {
                    result.push_str(self.eval(arg, scope)?.as_str()?);
                }
                Ok(str_value(&result))
            }
            ExprTree::TrimAscii { arg } => {
                let value = self.eval(arg, scope)?;
                Ok(str_value(trim_ascii(value.as_str()?)))
            }
            ExprTree::NameToString { arg, escape } => {
                let name = self.eval(arg, scope)?;
                let escape = self.eval(escape, scope)?.as_bool()?;
                Ok(str_value(&name.as_name()?.to_string_with(escape)))
            }
            ExprTree::StrList { args } => {
                let mut items: Vec<Arc<str>> = Vec::with_capacity(args.len());
                for arg in args {
                    items.push(Arc::from(self.eval(arg, scope)?.as_str()?));
                }
                Ok(Value::Strs(items.into()))
            }
            ExprTree::Mapping { name } => self
                .source
                .mapping(name)
                .map(Value::Mapping)
                .ok_or_else(|| CompileError::UnknownMapping(name.clone())),
            ExprTree::Native { id, uses, .. } => {
                if !self.algebra.has_native_fn(id) {
                    return Err(CompileError::UnknownNative(id.clone()));
                }
                if uses.is_empty() {
                    return Ok(Value::NativeFn(Arc::from(id.as_str())));
                }
                let mut values = Vec::with_capacity(uses.len());
                for used in uses {
                    values.push(self.eval(used, scope)?);
                }
                Ok(Value::NativeClosure(Arc::from(id.as_str()), values.into()))
            }
            ExprTree::Expr { pp, ty, .. } => Err(CompileError::UnevaluatedExpr {
                pp: pp.clone(),
                ty: ty.clone(),
            }),
        }
    }
}

impl<P> Scope<P> {
    fn empty() -> Self {
        Scope {
            args: Arc::from(Vec::new()),
            vars: Vec::new(),
        }
    }

    fn with_args(args: &[Value<P>]) -> Self
    where
        P: Clone,
    {
        Scope {
            args: Arc::from(args.to_vec()),
            vars: Vec::new(),
        }
    }
}

/// The compiler a function value belongs to. Function values hold it weakly: the table of the
/// compiler holds function values, so a strong reference would keep every compiler alive.
fn upgrade<T>(weak: &Weak<T>) -> Result<Arc<T>, CompileError> {
    weak.upgrade().ok_or(CompileError::CompilerDropped)
}

fn str_value<P>(s: &str) -> Value<P> {
    Value::Str(Arc::from(s))
}

/// A function of `arity` arguments as a [`Value::Fn`] that accepts partial application (it
/// returns a function of the remaining arguments) and over-application (the result is applied
/// to the rest).
fn curry<P: Clone + Send + Sync + 'static>(arity: usize, function: FnValue<P>) -> Value<P> {
    let value: FnValue<P> = Arc::new(move |args: &[Value<P>]| {
        if args.len() < arity {
            let given = args.to_vec();
            let function = function.clone();
            let rest = curry(
                arity - args.len(),
                Arc::new(move |more: &[Value<P>]| {
                    let mut all = given.clone();
                    all.extend(more.iter().cloned());
                    function(&all)
                }),
            );
            Ok(rest)
        } else {
            let result = function(&args[..arity])?;
            apply(result, args[arity..].to_vec())
        }
    });
    Value::Fn(value)
}

/// Applies a value to arguments: no arguments give the value itself; a function is called;
/// anything else cannot take arguments.
fn apply<P>(function: Value<P>, args: Vec<Value<P>>) -> Result<Value<P>, CompileError> {
    if args.is_empty() {
        return Ok(function);
    }
    match function {
        Value::Fn(f) => f(&args),
        other => Err(CompileError::TypeMismatch {
            expected: "function",
            found: other.kind_name(),
        }),
    }
}

impl<A, S> GrammarCompiler for Compiler<A, S>
where
    A: ParserAlgebra + CompilerParts,
    A::Parser: CompilerParts,
    S: ConstSource + CompilerParts,
{
    type Parser = A::Parser;

    fn compile_descr(&self, tree: &DescrTree) -> Result<A::Parser, CompileError> {
        self.inner.compile_descr(tree)
    }

    fn eval_expr(
        &self,
        tree: &ExprTree,
        args: &[Value<A::Parser>],
    ) -> Result<Value<A::Parser>, CompileError> {
        self.inner.eval(tree, &Scope::with_args(args))
    }

    fn eval_const(&self, name: &Name) -> Result<Value<A::Parser>, CompileError> {
        self.inner.eval_const(name)
    }

    fn parser_of_const(&self, name: &Name) -> Result<(bool, A::Parser), CompileError> {
        let leading = match self.inner.source.leading(name) {
            Some(leading) => leading,
            None => match self.inner.source.const_def(name) {
                Some(ConstDef::Descr { trailing, .. }) => !trailing,
                _ => return Err(CompileError::UnknownParserType(name.clone())),
            },
        };
        let parser = self.inner.eval_const(name)?.into_parser()?;
        Ok((leading, parser))
    }
}

/// The error for a constant of [`super::natives::OMITTED_PRIMITIVES`]: a dump that uses one
/// fails loudly, with the constant's name and the reason, instead of as an unknown constant.
fn omitted_primitive(name: &Name) -> Option<CompileError> {
    super::natives::OMITTED_PRIMITIVES
        .iter()
        .find(|(omitted, _)| name.to_string() == *omitted)
        .map(|(_, reason)| CompileError::OmittedPrimitive {
            name: name.clone(),
            reason,
        })
}
