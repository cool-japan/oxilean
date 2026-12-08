/-
GD.Alias: what the environment itself says about two parts of the grammar that are not parser
declarations.

* **Alias values.** Lean's alias table (`parserAliasesRef`) holds *values*: the term given to
  `registerAlias`, elaborated (`register_parser_alias "colGt" checkColGt` registers
  `checkColGt "checkColGt"`, `registerAlias `notFollowedBy ``notFollowedBy (notFollowedBy · "element")`
  a function). The table itself holds closures, so the tool finds the elaborated terms where Lean
  keeps them: in the initializers (`IO Unit` constants) that call `Lean.Parser.registerAlias`. Every
  application of `registerAlias` in such a value is read (alias name, declaration, value); the
  `AliasValue.const/unary/binary` constructor is stripped and the payload is what the dump writes.
  `checkAliasValues` then compares the result with the real table: the same set of aliases, the
  same declarations, the same constructor, and the same information (first tokens, tokens, kinds)
  of the found term and of the registered value (unary and binary ones applied to probe parsers).
* **The constants of the description compiler.** `compileParserDescrCore` maps the nodes of a
  `ParserDescr` to parser constants (`leadingNode`, `symbol`, `withCache`, `nodeWithAntiquot`, …).
  The tool reads them from the definitions that implement it (the constants whose user name starts
  with `Lean.Parser.compileParserDescrCore`: its `visit`, the unsafe implementation of the partial
  definition and the matchers), so that the dump has a record of each of them whether or not a
  built-in parser uses it.
-/
import GD.Walk
open Lean Meta Elab Command Parser

namespace GD

/-- One `registerAlias` call found in an initializer. -/
structure FoundAlias where
  alias : Name
  decl : Name
  /-- the value argument as elaborated (type `ParserAliasValue`) -/
  value : Expr
  /-- `const`, `unary` or `binary`: the constructor the value reduces to -/
  ctor : String
  /-- the payload: a parser, or a function of one or two parsers -/
  payload : Expr
  /-- the initializer it was found in -/
  initFn : Name

/-- `IO Unit`, the type of an initializer. -/
def isIOUnit (ty : Expr) : Bool :=
  ty.isAppOfArity ``IO 1 && ty.appArg!.isConstOf ``Unit

/-- Every application of `Lean.Parser.registerAlias` (five arguments) in `e`. -/
def registerAliasApps (e : Expr) : Array Expr :=
  let rec go (e : Expr) (acc : Array Expr) : Array Expr :=
    let acc := if e.isAppOfArity ``Lean.Parser.registerAlias 5 then acc.push e else acc
    match e with
    | .app f a => go a (go f acc)
    | .lam _ t b _ => go b (go t acc)
    | .forallE _ t b _ => go b (go t acc)
    | .letE _ t v b _ => go b (go v (go t acc))
    | .mdata _ b => go b acc
    | .proj _ _ b => go b acc
    | _ => acc
  go e #[]

/-- The alias registrations Lean's initializers make, read from their elaborated values. Errors
(an argument that is not a closed literal, a value that does not reduce to a constructor) are
returned as text; the caller reports them and fails. -/
def findAliasRegistrations : MetaM (Array FoundAlias × Array String) := do
  let env ← getEnv
  let mut out := #[]
  let mut problems := #[]
  for (c, ci) in env.constants.toList do
    unless isIOUnit ci.type do continue
    let some v := ci.value? (allowOpaque := true) | continue
    unless v.getUsedConstants.contains ``Lean.Parser.registerAlias do continue
    for app in registerAliasApps v do
      let args := app.getAppArgs
      if args[0]!.hasLooseBVars || args[1]!.hasLooseBVars || args[2]!.hasLooseBVars then
        problems := problems.push s!"{c}: a registerAlias argument depends on a bound variable"
        continue
      let alias? : Option Name ← try some <$> (reduceEval args[0]! : MetaM Name) catch _ => pure none
      let decl? : Option Name ← try some <$> (reduceEval args[1]! : MetaM Name) catch _ => pure none
      let (some alias, some decl) := (alias?, decl?)
        | problems := problems.push s!"{c}: alias or declaration name is not a literal: {← ppE app}"
          continue
      let value := args[2]!
      let w ← withReducibleAndInstances (whnf value)
      let ctor? := if w.isAppOfArity ``Lean.Parser.AliasValue.const 2 then some "const"
        else if w.isAppOfArity ``Lean.Parser.AliasValue.unary 2 then some "unary"
        else if w.isAppOfArity ``Lean.Parser.AliasValue.binary 2 then some "binary" else none
      let some ctor := ctor?
        | problems := problems.push s!"{c}: the value of alias {alias} does not reduce to an AliasValue constructor: {← ppE w}"
          continue
      out := out.push { alias, decl, value, ctor, payload := w.appArg!, initFn := c }
  return (out, problems)

/-- The arity (0, 1, 2) of an alias value constructor. -/
def ctorArity : String → Nat
  | "unary" => 1
  | "binary" => 2
  | _ => 0

/-- A signature of the information of a parser: first tokens, `collectTokens []` and the sorted
kinds of `collectKinds {}`. -/
def infoSig (info : ParserInfo) : String :=
  let ft := match info.firstTokens with
    | .epsilon => "epsilon"
    | .unknown => "unknown"
    | .tokens l => s!"tokens {l}"
    | .optTokens l => s!"optTokens {l}"
  let kinds := ((info.collectKinds {}).toList.map (fun (k, _) => toString k)).toArray.qsort (· < ·)
  s!"{ft} | {info.collectTokens []} | {kinds}"

/-- The information of an alias value, unary and binary ones applied to probe parsers. -/
def aliasValueSig : ParserAliasValue → String
  | .const p => s!"const {infoSig p.info}"
  | .unary f => s!"unary {infoSig (f (symbol "⟪alias probe 1⟫")).info}"
  | .binary f => s!"binary {infoSig (f (symbol "⟪alias probe 1⟫") (symbol "⟪alias probe 2⟫")).info}"

unsafe def evalAliasValueUnsafe (e : Expr) : MetaM (Option ParserAliasValue) := do
  try return some (← Meta.evalExpr ParserAliasValue (mkConst ``Lean.Parser.ParserAliasValue) e)
  catch _ => return none
@[implemented_by evalAliasValueUnsafe]
opaque evalAliasValue (e : Expr) : MetaM (Option ParserAliasValue)

/-- Compares the found registrations with Lean's real alias table: every registered alias found
exactly once, with the same declaration and constructor, and the found term evaluates to a value
with the same information as the registered one. Returns the problems (empty = equal). -/
def checkAliasValues (found : Array FoundAlias) (table : NameMap ParserAliasValue)
    (infoTable : NameMap ParserAliasInfo) : MetaM (Array String) := do
  let mut problems := #[]
  let mut seen : NameSet := {}
  for f in found do
    if seen.contains f.alias then
      problems := problems.push s!"alias {f.alias} is registered twice ({f.initFn})"
    seen := seen.insert f.alias
    let some real := table.find? f.alias
      | problems := problems.push s!"alias {f.alias} found in {f.initFn} is not in the alias table"
        continue
    let realDecl := ((infoTable.find? f.alias).getD {}).declName
    unless realDecl == f.decl do
      problems := problems.push s!"alias {f.alias}: declaration {f.decl} found, {realDecl} registered"
    let some v ← evalAliasValue f.value
      | problems := problems.push s!"alias {f.alias}: the found value cannot be evaluated"
        continue
    let (a, b) := (aliasValueSig v, aliasValueSig real)
    unless a == b do
      problems := problems.push s!"alias {f.alias}: found value {a}, registered value {b}"
  for (n, _) in table do
    unless seen.contains n do
      problems := problems.push s!"alias {n} is in the alias table but no registerAlias call was found"
  return problems

/-- The parser-typed constants the description compiler `compileParserDescrCore` maps nodes to,
read from the definitions implementing it (see the header). Sorted by name. -/
def descrCompilerConsts : MetaM (Array Name) := do
  let env ← getEnv
  let root := ``Lean.Parser.compileParserDescrCore
  let mut out : NameSet := {}
  for (c, ci) in env.constants.toList do
    unless root.isPrefixOf (privateToUserName c) do continue
    let some v := ci.value? (allowOpaque := true) | continue
    for d in v.getUsedConstants do
      let some di := env.find? d | continue
      if ← resultIsParser di.type then
        out := out.insert d
  return out.toList.toArray.qsort (fun a b => toString a < toString b)

end GD
