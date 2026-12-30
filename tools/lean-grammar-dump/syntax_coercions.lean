import Lean
import Lake
/-!
**The coercions between the types of quoted syntax** (`data/core.syntax-coercions.tsv` of
`oxilean-syntax`): every global instance of `Coe`, `CoeOut`, `CoeTail`, `CoeHead` and `CoeDep` of
`import Lean, Lake` between two types of syntax (`Syntax`, `TSyntax ks`, `TSyntaxArray ks`,
`TSepArray ks sep`, an array or an option of these), one line each, sorted, with tabs between:

* the class; the source; the target, a type written by its head and the kinds in `ks` (`*` for a
  kind and `*..` for a list that is a variable of the instance);
* what becomes of the syntax `x`, as `=` (the same syntax) or as the tree Lean's own function
  gives for the identifier `x`; `-` where a type is no `TSyntax ks` with written kinds;
* the declaring module; the instance;
* the modules of the constants that a definition calls which uses the instance (`runsOf`), sorted,
  with spaces between; `-` for none.

And what `expandCoe` unfolds on the way to such an instance, in lines of the same form with `*` for
both types and `-` for what is not asked: the constants tagged `coe_decl` (that is their class
column), and the instances of the classes of these between two types that are variables.

Run without a build: `LEAN_PATH=<toolchain>/lib/lean lean syntax_coercions.lean`.
-/
open Lean Meta

/-- The kinds of a list `ks`: `*` for one that is no literal, `*..` for a rest that is none. -/
partial def kindsOf (ks : Expr) : MetaM (List String) := do
  let ks ← whnf ks
  match ks.app3? ``List.cons with
  | some (_, k, rest) =>
    let name ← if k.hasFVar || k.hasMVar then pure "*" else
      return (← unsafe evalExpr Name (mkConst ``Name) k).toString :: (← kindsOf rest)
    return name :: (← kindsOf rest)
  | none => return if ks.isAppOf ``List.nil then [] else ["*.."]

/-- A type of syntax as the table writes it, `none` for another type. -/
partial def typeOf (e : Expr) : MetaM (Option String) := do
  let shown (head : String) (ks : Expr) := do
    return some s!"{head} {String.intercalate " " (← kindsOf ks)}"
  let e ← instantiateMVars e
  match e.getAppFnArgs with
  | (``Lean.Syntax, _) => return some "Syntax"
  | (``Lean.TSyntax, #[ks]) => shown "TSyntax" ks
  | (``Lean.TSyntaxArray, #[ks]) => shown "TSyntaxArray" ks
  | (``Lean.Syntax.TSepArray, #[ks, _]) => shown "TSepArray" ks
  | (``Lean.Syntax.SepArray, _) => return some "SepArray"
  | (``Array, #[a]) => return (← typeOf a).map ("Array " ++ ·)
  | (``Option, #[a]) => return (← typeOf a).map ("Option " ++ ·)
  | _ => match ← unfoldDefinition? e with
    | some e' => typeOf e'
    | none => return none

/-- A tree in the bracket form of the crate's reader; no atom and no identifier but `x` occurs. -/
partial def treeOf : Syntax → String
  | .node _ k args =>
    let args := args.toList.map treeOf
    if k == nullKind then s!"[{String.intercalate " " args}]"
    else s!"({String.intercalate " " (k.toString :: args)})"
  | .ident _ _ n _ => n.toString
  | .atom _ v => v.quote
  | .missing => "<missing>"

/-- What the instance `inst` makes of the identifier `x`. -/
def rawOf (inst : Name) (a b : Expr) : MetaM String := do
  let syn := mkConst ``Lean.Syntax
  let f ← withLocalDeclD `s syn fun s => do
    let mk ← mkAppOptM ``Lean.TSyntax.mk #[a.appArg!, s]
    let coe ← mkAppOptM ``Coe.coe #[a, b, mkConst inst, mk]
    mkLambdaFVars #[s] (← mkAppOptM ``Lean.TSyntax.raw #[b.appArg!, coe])
  let run ← unsafe evalExpr (Syntax → Syntax) (← mkArrow syn syn) f
  let out := treeOf (run (Syntax.ident .none "x".toRawSubstring `x []))
  return if out == "x" then "=" else out

/-- The constants the code of a definition calls (as `collectUsedDecls` of
`Lean/Compiler/LCNF/Visibility.lean`, which is private). -/
partial def calledBy (code : Compiler.LCNF.Code .pure) (s : NameSet := {}) : NameSet :=
  match code with
  | .let decl k => calledBy k <| match decl.value with
    | .const n .. => s.insert n
    | _ => s
  | .jp decl k | .fun decl k _ => calledBy decl.value (calledBy k s)
  | .cases c => c.alts.foldl (init := s) fun s alt => match alt with
    | .default k | .alt _ _ k _ => calledBy k s
  | _ => s

/-- The modules of the constants that a definition runs where the elaborator has put the instance
`inst`: the coercion is written as `coerceSimple?` writes it (`expandCoe` unfolds the instance, so
the definition calls what the instance's body calls and not the instance), and the code is the one
`checkMeta` reads (`Lean/Compiler/LCNF/Main.lean`, line 171: `toDecl`, before any pass). A constant
marked `meta` has a rule of its own there; none is called, and one would be an error here. -/
def runsOf (inst : Name) : MetaM (Array Name) := withoutModifyingEnv do
  let info ← getConstInfo inst
  let value ← forallTelescope info.type fun xs ty => do
    let (c, us) := (ty.getAppFn.constName!, ty.getAppFn.constLevels!)
    let i := mkAppN (mkConst inst (info.levelParams.map mkLevelParam)) xs
    let coe ← etaExpand (mkAppN (mkConst (c ++ `coe) us) (ty.getAppArgs.push i))
    mkLambdaFVars xs (← expandCoe coe).1
  let name := `coercionInUse
  addDecl <| .defnDecl {
    name, levelParams := info.levelParams, type := ← inferType value, value
    hints := .opaque, safety := .safe }
  let decl ← (Compiler.LCNF.toDecl name).run
  let called := match decl.value with
    | .code code => calledBy code
    | .extern _ => {}
  let env ← getEnv
  let mut modules : Array Name := #[]
  for n in called.toList do
    if isMarkedMeta env n then throwError "{inst} calls the meta constant {n}"
    let some m := (env.getModuleIdxFor? n).bind (env.header.moduleNames[·.toNat]?)
      | throwError "{n}: no module"
    unless modules.contains m do modules := modules.push m
  return modules.qsort fun a b => a.toString < b.toString

/-- The environment of a file with the header `module`, `public import Lean`, `public import Lake`:
what a module does not export is not there. -/
unsafe def moduleEnvUnsafe : IO Environment := do
  enableInitializersExecution
  importModules #[{ module := `Lean }, { module := `Lake }] {} (loadExts := true) (level := .exported)

@[implemented_by moduleEnvUnsafe] opaque moduleEnv : IO Environment

run_meta do
  let env ← getEnv
  let inModule ← moduleEnv
  let mut lines : Array String := #[]
  for (n, _) in (instanceExtension.getState env).instanceNames.toList do
    let some info := env.find? n | continue
    let line? ← forallTelescope info.type fun xs ty => do
      let (c, args) := ty.getAppFnArgs
      unless #[``Coe, ``CoeOut, ``CoeTail, ``CoeHead, ``CoeDep].contains c do return none
      let some a ← typeOf args[0]! | return none
      let some b ← typeOf args.back! | return none
      let written := c == ``Coe && xs.isEmpty && a.startsWith "TSyntax " && b.startsWith "TSyntax "
      let raw ← if written then rawOf n (← whnfR args[0]!) (← whnfR args.back!) else pure "-"
      let mod := (env.getModuleIdxFor? n).bind (env.header.moduleNames[·.toNat]?) |>.getD .anonymous
      let runs ← runsOf n
      -- A `module` file finds the instances that are not private, and only what is exported of them.
      if inModule.contains n then
        let there ← withEnv inModule (runsOf n : MetaM _).run'
        unless runs == there do throwError "{n} calls {runs}, in a module {there}"
      else unless isPrivateName n do throwError "{n} is not exported"
      let runs := if runs.isEmpty then "-" else " ".intercalate (runs.toList.map toString)
      return some s!"{c}\t{a}\t{b}\t{raw}\t{mod}\t{n}\t{runs}"
    if let some l := line? then lines := lines.push l
  -- What stands between an elaborated coercion and the instance.
  let mut classes : Array Name := #[]
  let mut chain : Array (String × Name) := #[]
  for (n, _) in env.constants do
    if isCoeDecl env n then
      chain := chain.push ("coe_decl", n)
      if let some p ← getProjectionFnInfo? n then
        if p.fromClass then classes := classes.push n.getPrefix
  for (n, _) in (instanceExtension.getState env).instanceNames.toList do
    let some info := env.find? n | continue
    let class? ← forallTelescope info.type fun _ ty => do
      let (c, args) := ty.getAppFnArgs
      return if classes.contains c && args[0]!.isFVar && args.back!.isFVar then some c else none
    if let some c := class? then chain := chain.push (c.toString, n)
  for (c, n) in chain do
    unless inModule.contains n do throwError "{n} is not exported"
    -- `local irreducible` is Lean's error on a `reducible` constant, and none of an instance.
    if c != "coe_decl" && (← getReducibilityStatus n) != .instanceReducible then
      throwError "{n} is not instance_reducible"
    let some m := (env.getModuleIdxFor? n).bind (env.header.moduleNames[·.toNat]?)
      | throwError "{n}: no module"
    lines := lines.push s!"{c}\t*\t*\t-\t{m}\t{n}\t-"
  for l in lines.qsort (· < ·) do IO.println l
