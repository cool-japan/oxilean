/-
GD.Walk: turn parser declarations of a Lean environment into data.

* `ParserDescr` values (what `syntax` & co. compile to) are evaluated and serialised exactly
  (`descrJson`, tree nodes with key "c").
* `Parser`-typed constants (built-in parsers and other hand-written grammar) are walked as
  expressions, the way `Lean.ParserCompiler.compileParserExpr` walks them (tree nodes with key "t").
  Instance wrappers (`>>`, `<|>`, coercions, ...) are unfolded until a parser-typed constant is
  reached. A parser-typed constant is then either
    - a primitive (from the fixed list `primitives.txt`): recorded with its literal arguments,
    - a combinator definition: referenced by name (`ref` / `call`) and dumped once as a `def`
      record whose body uses `param` leaves for its parameters,
    - opaque: a parser written directly against `ParserFn` (or without a definition), recorded as
      an `opaque` leaf and listed with its location.
-/
import Lean
open Lean Meta Elab Command Parser

namespace GD

def trunc (s : String) (n : Nat := 300) : String :=
  if s.length ≤ n then s else String.ofList (s.toList.take n) ++ "…"

def nameStr (n : Name) : String := toString n

def jstr (s : String) : Json := Json.str s

/-- The reader of `oxilean_syntax::name::Name::from_display` (the inverse the Rust crate applies to
`Name.toString` texts), ported literally:
1. `[anonymous]` is the anonymous name;
2. otherwise components separated by `.`; at the start of a component `«` opens an escaped
   component running to the next `»`, provided that `»` is followed by `.` or the end;
3. any other component runs to the next `.`; a non-empty run of ASCII digits is numeric,
   anything else a verbatim string component. -/
partial def fromDisplay (text : String) : Name :=
  if text == "[anonymous]" then .anonymous else go text.toList .anonymous
where
  go (rest : List Char) (acc : Name) : Name :=
    let escaped : Option (List Char × List Char) :=
      match rest with
      | '«' :: body =>
        match body.idxOf? '»' with
        | some i =>
          let after := body.drop (i + 1)
          if after.isEmpty || after.head? == some '.' then some (body.take i, after) else none
        | none => none
      | _ => none
    let (acc, rest) := match escaped with
      | some (inner, after) => (Name.mkStr acc (String.ofList inner), after)
      | none =>
        let part := rest.takeWhile (· != '.')
        let after := rest.drop part.length
        if !part.isEmpty && part.all Char.isDigit then
          (Name.mkNum acc (String.ofList part).toNat!, after)
        else (Name.mkStr acc (String.ofList part), after)
    match rest with
    | '.' :: after => go after acc
    | _ => acc

/-- A name as JSON, as the Rust crate serialises it: the `Name.toString` text when it reads back
with `fromDisplay`, otherwise the array of components (strings and numbers). -/
def jname (n : Name) : Json :=
  let text := toString n
  if fromDisplay text == n then Json.str text
  else Json.arr (n.components.toArray.map fun c => match c with
    | .num _ i => toJson i
    | .str _ s => Json.str s
    | .anonymous => Json.null)

/-- the names of a set, sorted by their text, as JSON names -/
def sortedNames (s : NameSet) : Json :=
  Json.arr ((s.toList.toArray.qsort (fun a b => toString a < toString b)).map jname)

def isParserTy (t : Expr) : Bool :=
  let t := t.cleanupAnnotations
  t.isConstOf ``Lean.Parser.Parser || t.isConstOf ``Lean.Parser.TrailingParser

def isDescrTy (t : Expr) : Bool :=
  t.isConstOf ``Lean.ParserDescr || t.isConstOf ``Lean.TrailingParserDescr

/-- Does the type (after all binders) produce a parser? -/
def resultIsParser (ty : Expr) : MetaM Bool :=
  forallTelescope ty fun _ b => pure (isParserTy b)

/-- number of leading binders of a constant's type (no reduction) -/
def arityOf (ty : Expr) : Nat :=
  match ty with
  | .forallE _ _ b _ => arityOf b + 1
  | _ => 0

/-- Types that only exist at the level of parser functions. -/
def lowLevelConsts : Array Name := #[
  `Lean.Parser.ParserFn, `Lean.Parser.ParserState, `Lean.Parser.ParserContext,
  `Lean.Parser.ParserInfo, `Lean.Parser.FirstTokens, `Lean.Parser.ParserContextCore,
  `Lean.Parser.CacheableParserContext, `Lean.Parser.TokenTable, `Lean.Parser.InputContext,
  `Lean.Parser.ParserModuleContext, `Lean.Parser.Parser.mk]

def mentionsLowLevel (t : Expr) : Bool :=
  (t.find? fun e => match e with
    | .const n _ => lowLevelConsts.contains n
    | _ => false).isSome

def ppE (e : Expr) : MetaM String := do
  try
    return trunc (toString (← ppExpr e))
  catch _ => return trunc (toString e)

/-- binder types of `f` for the given arguments (instantiated left to right) -/
def argTypes (f : Expr) (args : Array Expr) : MetaM (Array Expr) := do
  let mut ty ← inferType f
  let mut out := #[]
  for a in args do
    ty ← whnfCore ty
    match ty with
    | .forallE _ d b _ =>
      out := out.push d.cleanupAnnotations
      ty := b.instantiate1 a
    | _ =>
      ty ← whnf ty
      match ty with
      | .forallE _ d b _ =>
        out := out.push d.cleanupAnnotations
        ty := b.instantiate1 a
      | _ => out := out.push (mkConst `«?»)
  return out

def isCondHead (c : Name) : Bool := c == ``ite || c == ``dite || c == ``cond

/--
`none` if `e` (a parser expression) is built only from parser-typed constants applied to parser
arguments and data literals; `some reason` if it reaches the level of parser functions
(`Parser.mk`, a `ParserFn` passed as an argument, ...). Does not look inside the definitions of
the parser-typed constants it meets.
-/
partial def touchesFn (e : Expr) (fuel : Nat := 400) : MetaM (Option String) := do
  if fuel == 0 then return some "fuel exhausted"
  let e ← whnfCore e
  match e with
  | .lam .. => lambdaTelescope e fun _ b => touchesFn b (fuel - 1)
  | .fvar _ => return none
  | .mdata _ b => touchesFn b fuel
  | _ =>
    let .const c _ := e.getAppFn
      | if e.getAppFn.isFVar then return none   -- a parameter of type `Parser → Parser`, applied
        else return some s!"head is not a constant: {← ppE e}"
    let args := e.getAppArgs
    if c == `Lean.Parser.Parser.mk then return some "builds Parser.mk {info, fn}"
    if isCondHead c && args.size ≥ 4 then
      let n := args.size
      if let some r ← touchesFn args[n-2]! (fuel - 1) then return some r
      return ← touchesFn args[n-1]! (fuel - 1)
    let ci ← getConstInfo c
    if ← resultIsParser ci.type then
      let tys ← argTypes e.getAppFn args
      for h : i in [0:args.size] do
        let a := args[i]
        let ty := tys[i]!
        if ← resultIsParser ty then
          if let some r ← touchesFn a (fuel - 1) then return some r
        else if mentionsLowLevel ty && !a.isFVar then
          return some s!"passes a parser-function argument to {c}"
      return none
    else
      match ← unfoldDefinition? e with
      | some e' => touchesFn e' (fuel - 1)
      | none => return some s!"non-parser head {c} that cannot be unfolded"

/-! ## Walk state -/

inductive CClass where
  | prim
  | comb
  | opaque (reason : String)
  deriving Inhabited

structure St where
  prims : NameSet := {}
  classes : Std.HashMap Name CClass := {}
  /-- names whose def record is wanted (in discovery order) -/
  queue : Array Name := #[]
  enqueued : NameSet := {}
  /-- references made by the item being walked -/
  deps : NameSet := {}
  primUses : Std.HashMap Name Nat := {}
  fallbacks : Nat := 0
  fallbackSamples : Array String := #[]
  /-- names behind the `ref` nodes emitted so far, by their JSON form (`(jname c).compress`) -/
  refNames : Std.HashMap String Name := {}
  /-- v2 data leaves by class (`literal`, `param-dependent`, `proof`, `native`, `mapping`), each
  with the record it was met in and a short text; for the report -/
  leaves : Array (String × String × String) := #[]
  /-- the record being written (for the ids of `native` leaves and the leaf report) -/
  owner : String := ""
  /-- mapping constants met (`mapping` leaves); their records go to `<env>.mappings.jsonl` -/
  mappings : Array Name := #[]

structure Ctx where
  /-- tree node to emit for a free variable (def parameter or lambda-bound variable) -/
  vars : Std.HashMap FVarId Json := {}

abbrev WalkM := ReaderT Ctx (StateRefT St MetaM)

def enqueue (c : Name) : WalkM Unit := do
  modify fun s => { s with deps := s.deps.insert c }
  unless (← get).enqueued.contains c do
    modify fun s => { s with enqueued := s.enqueued.insert c, queue := s.queue.push c }

def notePrim (c : Name) : WalkM Unit :=
  modify fun s => { s with primUses := s.primUses.insert c ((s.primUses.getD c 0) + 1),
                           deps := s.deps.insert c }

def noteFallback (what : String) : WalkM Unit :=
  modify fun s =>
    let samples := if s.fallbackSamples.size < 200 then s.fallbackSamples.push what else s.fallbackSamples
    { s with fallbacks := s.fallbacks + 1, fallbackSamples := samples }

def classify (c : Name) : WalkM CClass := do
  if let some k := (← get).classes.get? c then return k
  let k ← if (← get).prims.contains c then pure CClass.prim else do
    let ci ← getConstInfo c
    match ci.value? with
    | none => pure (CClass.opaque "no definition (opaque, extern or axiom)")
    | some v =>
      let r ← try forallTelescope ci.type fun xs _ => touchesFn (mkAppN v xs)
              catch ex => pure (some s!"error while inspecting: {← ex.toMessageData.toString}")
      match r with
      | some reason => pure (CClass.opaque reason)
      | none => pure CClass.comb
  modify fun s => { s with classes := s.classes.insert c k }
  return k

def withVars (xs : Array Expr) (mk : Nat → Name → Json) (x : WalkM α) : WalkM α := do
  let mut m := (← read).vars
  for h : i in [0:xs.size] do
    let d ← xs[i].fvarId!.getDecl
    m := m.insert xs[i].fvarId! (mk i d.userName)
  withReader (fun c => { c with vars := m }) x

def fvarsIn (e : Expr) : WalkM (Array Json) := do
  let vs := (← read).vars
  let mut out := #[]
  for fv in (Lean.collectFVars {} e).fvarIds do
    if let some j := vs.get? fv then out := out.push j
  return out

def noteLeaf (cls what : String) : WalkM Unit :=
  modify fun s => { s with leaves := s.leaves.push (cls, s.owner, what) }

unsafe def evalStrsUnsafe (e : Expr) : MetaM (Option (Array String)) := do
  let ty ← inferType e
  try
    if ← isDefEq ty (mkApp (mkConst ``Array [Level.zero]) (mkConst ``String)) then
      return some (← Meta.evalExpr (Array String) ty e)
    if ← isDefEq ty (mkApp (mkConst ``List [Level.zero]) (mkConst ``String)) then
      return some (← Meta.evalExpr (List String) ty e).toArray
    return none
  catch _ => return none
@[implemented_by evalStrsUnsafe] opaque evalStrs (e : Expr) : MetaM (Option (Array String))

unsafe def evalIntUnsafe (e : Expr) : MetaM (Option Int) := do
  try return some (← Meta.evalExpr Int (mkConst ``Int) e) catch _ => return none
@[implemented_by evalIntUnsafe] opaque evalInt (e : Expr) : MetaM (Option Int)

unsafe def evalCharUnsafe (e : Expr) : MetaM (Option Char) := do
  try return some (← Meta.evalExpr Char (mkConst ``Char) e) catch _ => return none
@[implemented_by evalCharUnsafe] opaque evalChar (e : Expr) : MetaM (Option Char)

unsafe def evalStringUnsafe (e : Expr) : MetaM (Option String) := do
  try return some (← Meta.evalExpr String (mkConst ``String) e) catch _ => return none
@[implemented_by evalStringUnsafe] opaque evalString (e : Expr) : MetaM (Option String)

unsafe def evalCharPairsUnsafe (e : Expr) : MetaM (Option (List (Char × Char))) := do
  let ty := mkApp (mkConst ``List [Level.zero])
    (mkApp2 (mkConst ``Prod [Level.zero, Level.zero]) (mkConst ``Char) (mkConst ``Char))
  try return some (← Meta.evalExpr (List (Char × Char)) ty e) catch _ => return none
@[implemented_by evalCharPairsUnsafe] opaque evalCharPairs (e : Expr) : MetaM (Option (List (Char × Char)))

/-- Types whose values are character mappings written as data (`mapping` leaves and records):
structures with the fields `toNormal` and `toSpecial` of type `Std.HashMap Char Char`. The list is
Mathlib's `Mathlib.Tactic.Superscript.Mapping`; the tool also accepts any structure of that
shape, so the path can be tested without Mathlib. -/
def isMappingType (ty : Expr) : MetaM Bool := do
  let .const n _ := ty.getAppFn | return false
  let env ← getEnv
  let some info := getStructureInfo? env n | return false
  let fields := info.fieldNames
  return fields.contains `toNormal && fields.contains `toSpecial && fields.size == 2

/-- The two directions of a mapping value `m` (a closed term), each as sorted character pairs. -/
def mappingPairs (m : Expr) : MetaM (Option (List (Char × Char) × List (Char × Char))) := do
  let ty ← whnfR (← inferType m)
  let .const n _ := ty.getAppFn | return none
  let pairsOf (field : Name) : MetaM (Option (List (Char × Char))) := do
    try
      let proj ← mkAppM (n ++ field) #[m]
      evalCharPairs (← mkAppM ``Std.HashMap.toList #[proj])
    catch _ => return none
  let some special ← pairsOf `toSpecial | return none
  let some normal ← pairsOf `toNormal | return none
  let sortPairs (l : List (Char × Char)) := (l.toArray.qsort (fun a b => a.1 < b.1)).toList
  return some (sortPairs special, sortPairs normal)

def isFunctionType (ty : Expr) : MetaM Bool := do
  match ← whnf ty with
  | .forallE .. => return true
  | _ => return false

/-- The `uses` of a node in a canonical order: `param` nodes by index, then `var` nodes by name. -/
def sortUses (xs : Array Json) : Array Json :=
  let key (j : Json) : String :=
    match (j.getObjValAs? String "t").toOption with
    | some "param" => "0:" ++ toString ((j.getObjValAs? Nat "i").toOption.getD 0 + 1000000)
    | _ => "1:" ++ ((j.getObjVal? "name").toOption.map (·.compress) |>.getD "")
  xs.qsort fun a b => key a < key b

/-- W9: whether a type produces a parser after its binders, also through reducible
abbreviations of function types (`Lake.Toml.ParserMapFn := Parser → Parser`). `resultIsParser`
is the syntactic test the classification uses; this one decides only how an *argument* is walked
(a value of such a type is a parser function, walked as a parser, not a `native` leaf). -/
def resultIsParserReducible (ty : Expr) : MetaM Bool := do
  if ← resultIsParser ty then return true
  try
    forallTelescopeReducing ty fun _ b => do return isParserTy (← whnfR b)
  catch _ => return false

mutual
/-- A data value that depends on parameters, in the v2 vocabulary: `param`, `name`/`str`/`bool`
literals, `nameAppend`, `strAppend`, `trimAscii` and `if` (with `on`). `none` when the term has
another shape (reported by the caller). -/
partial def dataTree (e : Expr) : WalkM (Option Json) := do
  let e := e.cleanupAnnotations
  if let .fvar fv := e then
    return (← read).vars.get? fv
  if !e.hasFVar && !e.hasLooseBVars then
    return ← closedScalar e
  let fn := e.getAppFn
  let args := e.getAppArgs
  let .const c _ := fn | return none
  if c == ``HAppend.hAppend && args.size == 6 then
    let ty ← whnfR args[0]!
    let kind := if ty.isConstOf ``Name then some "nameAppend"
      else if ty.isConstOf ``String then some "strAppend" else none
    let some kind := kind | return none
    return ← appendTree kind #[args[4]!, args[5]!]
  if (c == ``Name.append || c == ``String.append) && args.size == 2 then
    return ← appendTree (if c == ``Name.append then "nameAppend" else "strAppend") args
  if c == ``String.Slice.copy && args.size == 1 then
    -- `s.trimAscii.copy`: `copy` turns the slice back into a string
    return ← dataTree args[0]!
  if c == ``String.trimAscii && args.size == 1 then
    let some a ← dataTree args[0]! | return none
    return some (Json.mkObj [("t", jstr "trimAscii"), ("arg", a)])
  -- W9: `Name.toString n escape` (`kind.toString` in `mkCategoryAntiquotParser`)
  if c == ``Name.toString && args.size == 2 then
    let some a ← dataTree args[0]! | return none
    let some esc ← dataTree args[1]! | return none
    return some (Json.mkObj [("t", jstr "nameToString"), ("arg", a), ("escape", esc)])
  -- W9: `toString s` for `s : String` is `s` (`instance : ToString String := ⟨fun s => s⟩`);
  -- string interpolation `s!"'{x}'"` elaborates to `toString "'" ++ toString x ++ toString "'"`
  if c == ``ToString.toString && args.size == 3 && args[0]!.isConstOf ``String &&
      args[1]!.isConstOf ``instToStringString then
    return ← dataTree args[2]!
  -- W9: a list of strings with parameter-dependent elements (`[name]`, `[s!"'{openSym}'"]`)
  if c == ``List.cons && args.size == 3 && args[0]!.isConstOf ``String then
    let some hd ← dataTree args[1]! | return none
    let tlE := args[2]!.cleanupAnnotations
    if !tlE.hasFVar && !tlE.hasLooseBVars then
      -- a closed tail (`[]`, `["a", "b"]`): its strings as literals
      let some vs ← evalStrs tlE | return none
      let lits := vs.map fun v => Json.mkObj [("t", jstr "str"), ("v", jstr v)]
      return some (Json.mkObj [("t", jstr "strList"), ("args", Json.arr (#[hd] ++ lits))])
    let some tl ← dataTree tlE | return none
    match (tl.getObjValAs? String "t").toOption, tl.getObjVal? "args" with
    | some "strList", .ok (.arr xs) =>
      return some (Json.mkObj [("t", jstr "strList"), ("args", Json.arr (#[hd] ++ xs))])
    | _, _ => return none
  if (c == ``ite || c == ``cond) && args.size ≥ 4 then
    let n := args.size
    let cnd := args[1]!
    let some on ← condTree c cnd | return none
    let some t ← dataTree args[n-2]! | return none
    let some f ← dataTree args[n-1]! | return none
    return some (Json.mkObj [("t", jstr "if"), ("on", on), ("cond", jstr (← ppE cnd)),
      ("uses", Json.arr (← fvarsIn cnd)), ("then", t), ("else", f)])
  return none

/-- flatten `a ++ b ++ c` (any nesting of the same append) into one argument list -/
partial def appendTree (kind : String) (args : Array Expr) : WalkM (Option Json) := do
  let mut out : Array Json := #[]
  for a in args do
    let some j ← dataTree a | return none
    if (j.getObjValAs? String "t").toOption == some kind then
      match j.getObjVal? "args" with
      | .ok (.arr xs) => out := out ++ xs
      | _ => out := out.push j
    else out := out.push j
  return some (Json.mkObj [("t", jstr kind), ("args", Json.arr out)])

/-- The Boolean value an `ite`/`cond` condition tests: `cond b` → `b`; `ite (b = true)` → `b`. -/
partial def condTree (head : Name) (cnd : Expr) : WalkM (Option Json) := do
  if head == ``cond then return ← dataTree cnd
  let cnd := cnd.cleanupAnnotations
  if cnd.isAppOfArity ``Eq 3 then
    let args := cnd.getAppArgs
    if args[0]!.isConstOf ``Bool && args[2]!.isConstOf ``Bool.true then
      return ← dataTree args[1]!
  return none

/-- A closed scalar (`Nat`, `String`, `Name`, `Bool`) as a literal node. -/
partial def closedScalar (a : Expr) : WalkM (Option Json) := do
  let ty ← whnfR (← inferType a)
  let sym : List (String × Json) := match a with
    | .const n _ => [("sym", jname n)]
    | _ => []
  try
    if ty.isConstOf ``Nat then
      let v : Nat ← reduceEval a
      return some (Json.mkObj ([("t", jstr "nat"), ("v", toJson v)] ++ sym))
    if ty.isConstOf ``String then
      let v ← match ← (try some <$> (reduceEval a : MetaM String) catch _ => pure none) with
        | some v => pure (some v)
        | none => evalString a
      return v.map fun v => Json.mkObj ([("t", jstr "str"), ("v", jstr v)] ++ sym)
    if ty.isConstOf ``Name then
      let v : Name ← reduceEval a
      return some (Json.mkObj ([("t", jstr "name"), ("v", jname v)] ++ sym))
    if ty.isConstOf ``Bool then
      let v : Bool ← reduceEval a
      return some (Json.mkObj ([("t", jstr "bool"), ("v", toJson v)] ++ sym))
  catch _ => pure ()
  return none
end

/-- A data (non-parser) argument, in the v2 vocabulary. Proof arguments never reach this
function (the caller drops them). What the vocabulary cannot express stays an `expr` leaf and is
counted as a fallback: a v2 dump with a fallback is refused by the tool. -/
def litNode (a ty : Expr) : WalkM Json := do
  let a ← instantiateMVars a
  if let .fvar fv := a then
    if let some j := (← read).vars.get? fv then return j
  let tyR ← whnfR ty
  let sym : List (String × Json) := match a with
    | .const n _ => [("sym", jname n)]
    | _ => []
  let fallback (kind : String) : WalkM Json := do
    noteFallback s!"{kind} leaf in {(← get).owner}: {← ppE a} : {← ppE ty}"
    let ps ← fvarsIn a
    let base := [("t", jstr kind), ("pp", jstr (← ppE a)), ("type", jstr (← ppE ty))]
    return Json.mkObj (if ps.isEmpty then base else base ++ [("uses", Json.arr ps)])
  -- function-valued data: native code, found by its id
  if ← isFunctionType ty then
    let id := match a.cleanupAnnotations.eta with
      | .const n _ => toString n
      | _ => "#"   -- `<record>#<k>`, numbered by `assignNativeIds` once the record is complete
    noteLeaf "native" s!"{← ppE a}"
    -- W9: a function that closes over parameters or bound variables of the definition
    -- (`fun x => x.isOfKind kind`) lists them in `uses` (parameters by index, then variables by
    -- name): the native function receives their values
    let uses := sortUses (← fvarsIn a)
    let base := [("t", jstr "native"), ("id", jstr id), ("type", jstr (← ppE ty)),
      ("pp", jstr (← ppE a))]
    return Json.mkObj (if uses.isEmpty then base else base ++ [("uses", Json.arr uses)])
  if a.hasLooseBVars then return ← fallback "expr"
  if !(← fvarsIn a).isEmpty then
    match ← dataTree a with
    | some j =>
      noteLeaf "param-dependent" s!"{← ppE a}"
      return j
    | none => return ← fallback "expr"
  -- closed values
  if let some j ← closedScalar a then return j
  try
    if tyR.isAppOfArity ``Option 1 then
      let inner := tyR.appArg!
      if inner.isConstOf ``String then
        let v : Option String ← reduceEval a
        return Json.mkObj ([("t", jstr "opt_str"), ("v", toJson v)] ++ sym)
      if inner.isConstOf ``Nat then
        let v : Option Nat ← reduceEval a
        return Json.mkObj ([("t", jstr "opt_nat"), ("v", toJson v)] ++ sym)
  catch _ => pure ()
  if tyR.isConstOf ``Int then
    if let some v ← evalInt a then
      noteLeaf "literal" s!"Int {v}"
      return Json.mkObj ([("t", jstr "int"), ("v", toJson v)] ++ sym)
  if tyR.isConstOf ``Char then
    if let some v ← evalChar a then
      noteLeaf "literal" s!"Char {repr v}"
      return Json.mkObj ([("t", jstr "char"), ("v", jstr (String.singleton v))] ++ sym)
  if let some v ← evalStrs a then
    noteLeaf "literal" s!"strings {v}"
    return Json.mkObj ([("t", jstr "strs"), ("v", toJson v)] ++ sym)
  if ← isMappingType tyR then
    if let .const n _ := a.cleanupAnnotations then
      noteLeaf "mapping" (toString n)
      modify fun s => { s with mappings := if s.mappings.contains n then s.mappings else s.mappings.push n }
      return Json.mkObj [("t", jstr "mapping"), ("name", jname n)]
  if mentionsLowLevel ty then
    return ← fallback "fn"
  fallback "expr"

/-- Number the `native` leaves of one record whose value is not a constant: `<owner>#<k>`, `k`
counting from 0 in a pre-order walk that visits the fields of a node in the order `on`, `fn`,
`args`, `arg`, `body`, `then`, `else`, `p`, `q`, `psep`, `tree`, then the remaining keys in
alphabetical order (the order of the fields of `ExprTree` / `DescrTree` in the Rust crate). -/
partial def assignNativeIds (owner : String) (j : Json) : StateM Nat Json := do
  match j with
  | .obj kvs =>
    if (j.getObjValAs? String "t").toOption == some "native" &&
        (j.getObjValAs? String "id").toOption == some "#" then
      let k ← get
      set (k + 1)
      return j.setObjVal! "id" (jstr s!"{owner}#{k}")
    let first := ["on", "fn", "args", "arg", "body", "then", "else", "p", "q", "psep", "tree"]
    let keys : Array String := kvs.foldl (fun acc k _ => acc.push k) #[]
    let rest := keys.filter (fun k => !first.contains k) |>.qsort (· < ·)
    let mut out := j
    for k in first ++ rest.toList do
      if let .ok v := j.getObjVal? k then
        out := out.setObjVal! k (← assignNativeIds owner v)
    return out
  | .arr xs => return .arr (← xs.mapM (assignNativeIds owner))
  | other => return other

def numberNatives (owner : String) (j : Json) : Json :=
  (assignNativeIds owner j).run' 0

/-- serialise a `ParserDescr` value -/
partial def descrJson (d : ParserDescr) : WalkM Json := do
  match d with
  | .const n => return Json.mkObj [("c", jstr "const"), ("alias", jname n)]
  | .unary n p => return Json.mkObj [("c", jstr "unary"), ("alias", jname n), ("p", ← descrJson p)]
  | .binary n p q =>
    return Json.mkObj [("c", jstr "binary"), ("alias", jname n), ("p", ← descrJson p),
      ("q", ← descrJson q)]
  | .node k prec p =>
    return Json.mkObj [("c", jstr "node"), ("kind", jname k), ("prec", toJson prec),
      ("p", ← descrJson p)]
  | .trailingNode k prec lhsPrec p =>
    return Json.mkObj [("c", jstr "trailingNode"), ("kind", jname k), ("prec", toJson prec),
      ("lhsPrec", toJson lhsPrec), ("p", ← descrJson p)]
  | .symbol v => return Json.mkObj [("c", jstr "symbol"), ("val", jstr v)]
  | .nonReservedSymbol v inc =>
    return Json.mkObj [("c", jstr "nonReservedSymbol"), ("val", jstr v), ("includeIdent", toJson inc)]
  | .unicodeSymbol v a pres =>
    return Json.mkObj [("c", jstr "unicodeSymbol"), ("val", jstr v), ("ascii", jstr a),
      ("preserveForPP", toJson pres)]
  | .cat n prec => return Json.mkObj [("c", jstr "cat"), ("cat", jname n), ("prec", toJson prec)]
  | .parser n =>
    enqueue n
    return Json.mkObj [("c", jstr "parser"), ("decl", jname n)]
  | .nodeWithAntiquot nm k p =>
    return Json.mkObj [("c", jstr "nodeWithAntiquot"), ("name", jstr nm), ("kind", jname k),
      ("p", ← descrJson p)]
  | .sepBy p sep psep trail =>
    return Json.mkObj [("c", jstr "sepBy"), ("p", ← descrJson p), ("sep", jstr sep),
      ("psep", ← descrJson psep), ("allowTrailingSep", toJson trail)]
  | .sepBy1 p sep psep trail =>
    return Json.mkObj [("c", jstr "sepBy1"), ("p", ← descrJson p), ("sep", jstr sep),
      ("psep", ← descrJson psep), ("allowTrailingSep", toJson trail)]

/-- Serialise the *expression* of a `ParserDescr` (the body of a `syntax`-generated constant).
Unlike `descrJson` of the evaluated value, a reference to another `ParserDescr` constant (a syntax
abbreviation such as `optConfig`, which the `syntax` elaborator inserts as a constant) is kept as
`{"c":"ref","decl":...}`. Subterms that are not constructor applications are evaluated. -/
partial def descrExpr (e : Expr) (evalFn : Expr → WalkM (Option ParserDescr)) : WalkM Json := do
  let e ← whnfCore e
  if let .mdata _ b := e then return ← descrExpr b evalFn
  let args := e.getAppArgs
  let lit {α} [ReduceEval α] (a : Expr) : WalkM α := reduceEval a
  let fallback : WalkM Json := do
    match ← evalFn e with
    | some d =>
      noteFallback "descr subterm evaluated"
      let j ← descrJson d
      return Json.mkObj [("c", jstr "evaluated"), ("pp", jstr (← ppE e)), ("value", j)]
    | none =>
      noteFallback "descr subterm not evaluable"
      return Json.mkObj [("c", jstr "expr"), ("pp", jstr (← ppE e))]
  let .const c _ := e.getAppFn | fallback
  try
    match c, args.size with
    | ``ParserDescr.const, 1 =>
      return Json.mkObj [("c", jstr "const"), ("alias", jname (← lit args[0]!))]
    | ``ParserDescr.unary, 2 =>
      return Json.mkObj [("c", jstr "unary"), ("alias", jname (← lit args[0]!)), ("p", ← descrExpr args[1]! evalFn)]
    | ``ParserDescr.binary, 3 =>
      return Json.mkObj [("c", jstr "binary"), ("alias", jname (← lit args[0]!)),
        ("p", ← descrExpr args[1]! evalFn), ("q", ← descrExpr args[2]! evalFn)]
    | ``ParserDescr.node, 3 =>
      return Json.mkObj [("c", jstr "node"), ("kind", jname (← lit args[0]!)), ("prec", toJson (← lit (α := Nat) args[1]!)),
        ("p", ← descrExpr args[2]! evalFn)]
    | ``ParserDescr.trailingNode, 4 =>
      return Json.mkObj [("c", jstr "trailingNode"), ("kind", jname (← lit args[0]!)),
        ("prec", toJson (← lit (α := Nat) args[1]!)), ("lhsPrec", toJson (← lit (α := Nat) args[2]!)),
        ("p", ← descrExpr args[3]! evalFn)]
    | ``ParserDescr.symbol, 1 => return Json.mkObj [("c", jstr "symbol"), ("val", jstr (← lit args[0]!))]
    | ``ParserDescr.nonReservedSymbol, 2 =>
      return Json.mkObj [("c", jstr "nonReservedSymbol"), ("val", jstr (← lit args[0]!)),
        ("includeIdent", toJson (← lit (α := Bool) args[1]!))]
    | ``ParserDescr.unicodeSymbol, 3 =>
      return Json.mkObj [("c", jstr "unicodeSymbol"), ("val", jstr (← lit args[0]!)), ("ascii", jstr (← lit args[1]!)),
        ("preserveForPP", toJson (← lit (α := Bool) args[2]!))]
    | ``ParserDescr.cat, 2 =>
      return Json.mkObj [("c", jstr "cat"), ("cat", jname (← lit args[0]!)), ("prec", toJson (← lit (α := Nat) args[1]!))]
    | ``ParserDescr.parser, 1 =>
      let n : Name ← lit args[0]!
      enqueue n
      return Json.mkObj [("c", jstr "parser"), ("decl", jname n)]
    | ``ParserDescr.nodeWithAntiquot, 3 =>
      return Json.mkObj [("c", jstr "nodeWithAntiquot"), ("name", jstr (← lit args[0]!)), ("kind", jname (← lit args[1]!)),
        ("p", ← descrExpr args[2]! evalFn)]
    | ``ParserDescr.sepBy, 4 =>
      return Json.mkObj [("c", jstr "sepBy"), ("p", ← descrExpr args[0]! evalFn), ("sep", jstr (← lit args[1]!)),
        ("psep", ← descrExpr args[2]! evalFn), ("allowTrailingSep", toJson (← lit (α := Bool) args[3]!))]
    | ``ParserDescr.sepBy1, 4 =>
      return Json.mkObj [("c", jstr "sepBy1"), ("p", ← descrExpr args[0]! evalFn), ("sep", jstr (← lit args[1]!)),
        ("psep", ← descrExpr args[2]! evalFn), ("allowTrailingSep", toJson (← lit (α := Bool) args[3]!))]
    | _, 0 =>
      let ci ← getConstInfo c
      if isDescrTy ci.type then
        enqueue c
        modify fun s => { s with refNames := s.refNames.insert (jname c).compress c }
        return Json.mkObj [("c", jstr "ref"), ("decl", jname c)]
      fallback
    | _, _ => fallback
  catch _ => fallback

partial def collectRefs (j : Json) : Array String :=
  match j with
  | .obj kvs =>
    let here := match j.getObjValAs? String "c", j.getObjVal? "decl" with
      | .ok "ref", .ok d => #[d.compress]
      | _, _ => #[]
    kvs.foldl (init := here) fun acc _ v => acc ++ collectRefs v
  | .arr a => a.foldl (init := #[]) fun acc v => acc ++ collectRefs v
  | _ => #[]

/-- Replace `ref` nodes by the given expansions (used to check `descrExpr` against the value). -/
partial def inlineRefs (j : Json) (look : String → Option Json) : Json :=
  match j with
  | .obj kvs =>
    match j.getObjValAs? String "c", j.getObjVal? "decl" with
    | .ok "ref", .ok d => (look d.compress).getD j
    | _, _ => .obj (kvs.map fun _ v => inlineRefs v look)
  | .arr a => .arr (a.map (inlineRefs · look))
  | other => other

mutual
/-- Walk an expression of parser type. -/
partial def walk (e : Expr) (fuel : Nat := 600) : WalkM Json := do
  if fuel == 0 then
    noteFallback "fuel"
    return Json.mkObj [("t", jstr "expr"), ("pp", jstr (← ppE e)), ("why", jstr "fuel exhausted")]
  let e ← whnfCore e
  match e with
  | .mdata _ b => walk b fuel
  | .fvar fv =>
    match (← read).vars.get? fv with
    | some j => return j
    | none => return Json.mkObj [("t", jstr "expr"), ("pp", jstr (← ppE e)), ("why", jstr "free variable")]
  | .lam .. =>
    lambdaTelescope e fun xs b => do
      let names ← xs.mapM fun x => do return jname (← x.fvarId!.getDecl).userName
      let body ← withVars xs (fun _ n => Json.mkObj [("t", jstr "var"), ("name", jname n)]) (walk b (fuel - 1))
      return Json.mkObj [("t", jstr "lam"), ("vars", Json.arr names), ("body", body)]
  | _ =>
    let fn := e.getAppFn
    let args := e.getAppArgs
    match fn with
    | .fvar fv =>
      -- a parameter of function type, applied
      let head ← match (← read).vars.get? fv with
        | some j => pure j
        | none => pure (Json.mkObj [("t", jstr "expr"), ("pp", jstr (← ppE fn))])
      let tys ← argTypes fn args
      let as ← walkArgs args tys (fuel - 1)
      return Json.mkObj [("t", jstr "apply"), ("fn", head), ("args", Json.arr as)]
    | .const c _ =>
      if c == `Lean.Parser.Parser.mk then
        noteFallback "Parser.mk"
        return Json.mkObj [("t", jstr "fn"), ("pp", jstr (← ppE e)), ("why", jstr "inline Parser.mk")]
      if isCondHead c && args.size ≥ 4 then
        return ← walkCond c args fuel
      let ci ← getConstInfo c
      if ← resultIsParser ci.type then
        let tys ← argTypes fn args
        let as ← walkArgs args tys (fuel - 1)
        let arity := arityOf ci.type
        let partialFields : List (String × Json) :=
          if args.size < arity then [("partial", toJson true), ("arity", toJson arity)] else []
        match ← classify c with
        | .prim =>
          notePrim c
          return Json.mkObj ([("t", jstr "prim"), ("name", jname c), ("args", Json.arr as)] ++ partialFields)
        | .opaque _ =>
          enqueue c
          return Json.mkObj ([("t", jstr "opaque"), ("name", jname c), ("args", Json.arr as)] ++ partialFields)
        | .comb =>
          enqueue c
          if arity == 0 then
            return Json.mkObj [("t", jstr "ref"), ("name", jname c)]
          return Json.mkObj ([("t", jstr "call"), ("name", jname c), ("args", Json.arr as)] ++ partialFields)
      else
        match ← unfoldDefinition? e with
        | some e' => walk e' (fuel - 1)
        | none =>
          noteFallback s!"non-parser head {c}"
          return Json.mkObj [("t", jstr "expr"), ("pp", jstr (← ppE e)),
            ("why", jstr s!"cannot unfold {c}")]
    | _ =>
      noteFallback "non-constant head"
      return Json.mkObj [("t", jstr "expr"), ("pp", jstr (← ppE e)), ("why", jstr "non-constant head")]

partial def walkArg (a ty : Expr) (fuel : Nat) : WalkM Json := do
  if ← resultIsParserReducible ty then walk a fuel else litNode a ty

/-- The arguments of an application; v2: proofs (arguments whose type is a proposition, such as
the `Nodup` argument of `withForbiddens`) are omitted. -/
partial def walkArgs (args tys : Array Expr) (fuel : Nat) : WalkM (Array Json) := do
  let mut out := #[]
  for (a, ty) in args.zip tys do
    if ← (try isProp ty catch _ => pure false) then
      noteLeaf "proof" s!"{← ppE ty}"
      continue
    out := out.push (← walkArg a ty fuel)
  return out

/-- `ite` / `dite` / `cond` in a parser position: pick the branch if the condition reduces. -/
partial def walkCond (c : Name) (args : Array Expr) (fuel : Nat) : WalkM Json := do
  let n := args.size
  let t := args[n-2]!
  let f := args[n-1]!
  let decided : Option Bool ← try
      if c == ``cond then
        let b : Bool ← reduceEval args[1]!
        pure (some b)
      else
        let b : Bool ← reduceEval (← mkAppM ``Decidable.decide #[args[1]!])
        pure (some b)
    catch _ => pure none
  let branch (x : Expr) : WalkM Json :=
    if c == ``dite then
      -- the branches take the proof; it is irrelevant for parsing
      lambdaTelescope x fun _ b => walk b (fuel - 1)
    else walk x (fuel - 1)
  match decided with
  | some true => branch t
  | some false => branch f
  | none =>
    let cnd := args[1]!
    -- v2: the condition as a Bool-valued tree `on` (`if on = true then … else …`)
    let on ← match ← condTree (if c == ``cond then ``cond else ``ite) cnd with
      | some j => pure j
      | none =>
        noteFallback s!"if condition outside the v2 vocabulary in {(← get).owner}: {← ppE cnd}"
        pure Json.null
    noteLeaf "if" s!"{← ppE cnd}"
    return Json.mkObj [("t", jstr "if"), ("on", on), ("cond", jstr (← ppE cnd)),
      ("uses", Json.arr (← fvarsIn cnd)), ("then", ← branch t), ("else", ← branch f)]
end

/-! ## Records -/

def moduleOf (env : Environment) (c : Name) : Option Name :=
  (env.getModuleIdxFor? c).bind fun i => env.header.moduleNames[i.toNat]?

def packageOfModule (m : Name) : String :=
  match m.getRoot with
  | `Init | `Std | `Lean | `Lake => "lean4"
  | `Mathlib | `Archive | `Counterexamples => "mathlib"
  | `Batteries => "batteries"
  | `Aesop => "aesop"
  | `Qq => "Qq"
  | `ProofWidgets => "proofwidgets"
  | `Plausible => "plausible"
  | `ImportGraph => "importGraph"
  | `LeanSearchClient => "LeanSearchClient"
  | `Cli => "Cli"
  | r => toString r

def moduleFile (m : Name) : String :=
  "/".intercalate (m.components.map toString) ++ ".lean"

/-- module / file / line fields for a declaration -/
def locFields (c : Name) (mainModule : Option Name := none) : MetaM (List (String × Json)) := do
  let env ← getEnv
  let m? := match moduleOf env c with
    | some m => some m
    | none => mainModule
  let mut out : List (String × Json) := []
  if let some m := m? then
    out := out ++ [("module", jname m), ("package", jstr (packageOfModule m)), ("file", jstr (moduleFile m))]
  else
    out := out ++ [("module", Json.null)]
  match ← findDeclarationRanges? c with
  | some r => out := out ++ [("line", toJson r.range.pos.line), ("end_line", toJson r.range.endPos.line)]
  | none => out := out ++ [("line", Json.null)]
  return out

/-- walk the body of a parser-typed constant `c` (parameters become `param` leaves) -/
def walkBody (c : Name) : WalkM (Json × Array Json) := do
  let ci ← getConstInfo c
  let some v := ci.value? | return (Json.null, #[])
  forallTelescope ci.type fun xs _ => do
    let ps ← xs.mapIdxM fun i x => do
      let d ← x.fvarId!.getDecl
      let ty := d.type.cleanupAnnotations
      let isP ← resultIsParserReducible ty
      return Json.mkObj [("i", toJson i), ("name", jname d.userName), ("type", jstr (← ppE ty)),
        ("parser", toJson isP)]
    let body ← withVars xs (fun i n => Json.mkObj [("t", jstr "param"), ("i", toJson i), ("name", jname n)])
      (walk (mkAppN v xs))
    return (body, ps)

def ftJson : FirstTokens → Json
  | .epsilon => Json.mkObj [("k", jstr "epsilon")]
  | .unknown => Json.mkObj [("k", jstr "unknown")]
  | .tokens l => Json.mkObj [("k", jstr "tokens"), ("toks", toJson l)]
  | .optTokens l => Json.mkObj [("k", jstr "optTokens"), ("toks", toJson l)]

def ftFiled : FirstTokens → String
  | .tokens _ | .optTokens _ => "tokens"
  | _ => "any"

def ftEq : FirstTokens → FirstTokens → Bool
  | .epsilon, .epsilon => true
  | .unknown, .unknown => true
  | .tokens a, .tokens b => a == b
  | .optTokens a, .optTokens b => a == b
  | _, _ => false

/-- find the node kind / precedences at the top of a tree -/
partial def topNode (j : Json) : Option (Json × Option Nat × Option Nat) :=
  let s (k : String) : Option String := (j.getObjValAs? String k).toOption
  -- a name field: a string or (v2) an array of components
  let nm? (k : String) : Option Json := match j.getObjVal? k with
    | .ok (.str x) => some (.str x)
    | .ok (.arr x) => some (.arr x)
    | _ => none
  let n (k : String) : Option Nat := (j.getObjValAs? Nat k).toOption
  let arg (i : Nat) : Option Json := match j.getObjVal? "args" with
    | .ok (.arr a) => a[i]?
    | _ => none
  let argV (i : Nat) : Option Json := (arg i).bind fun a => (a.getObjVal? "v").toOption
  let isName (v : Json) : Bool := match v with
    | .str _ | .arr _ => true
    | _ => false
  let natOf (i : Nat) : Option Nat := (argV i).bind fun v => (fromJson? v : Except String Nat).toOption
  match s "c" with
  | some "node" => (nm? "kind").map fun k => (k, n "prec", none)
  | some "trailingNode" => (nm? "kind").map fun k => (k, n "prec", n "lhsPrec")
  | some "nodeWithAntiquot" => (nm? "kind").map fun k => (k, none, none)
  | some _ => none
  | none =>
    match s "t", s "name" with
    | some t, some nm =>
      if t == "prim" || t == "call" || t == "opaque" then
        if nm == "Lean.Parser.withCache" || nm == "Lean.Parser.withAntiquot" then
          (arg 1).bind topNode
        else if nm == "Lean.Parser.leadingNode" then
          match argV 0 with
          | some k => if isName k then some (k, natOf 1, none) else none
          | _ => none
        else if nm == "Lean.Parser.trailingNode" then
          match argV 0 with
          | some k => if isName k then some (k, natOf 1, natOf 2) else none
          | _ => none
        else if nm == "Lean.Parser.node" || nm == "Lean.Parser.nodeWithAntiquot" then
          let i := if nm == "Lean.Parser.node" then 0 else 1
          match argV i with
          | some k => if isName k then some (k, none, none) else none
          | _ => none
        else none
      else none
    | _, _ => none

end GD
