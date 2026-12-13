/-
GD.DoorsValue: kind names read from the DECLARATIONS before compilation (fourth round of the door
table, G1/H5).

The compiled IR has lifted lambdas, shared string parts and specialised helpers, so a kind name that
the source writes as a quotation is often not a closed construction in any one IR body. The kernel
value of the declaration still has it closed: a quotation elaborates to `Lean.Syntax.node info
(Lean.Name.mkStr4 "Lean" "Parser" "Command" "declaration") #[...]`. This module walks the CODE of
every toolchain constant, which is the value the compiler compiles (`Lean/Compiler/LCNF/ToDecl.lean:27`:
the value of `c._unsafe_rec` when it exists, else the value of `c`), and collects

* the maximal closed name terms (`names`);
* the constants the code mentions (`ments`), outside types (binder types, type formers, the
  parameters of a constructor are not code);
* every application of a constant at an argument position whose binder type is `Name` /
  `SyntaxNodeKind` whose argument is NOT a closed name term (`apps`, with the argument's form),
  and every use of such a constant without that argument (`escapes`): the input of the builder
  fixed point (KIND-FROM-DATA, see `GD.Doors`).
-/
import Lean
open Lean

namespace GD.DoorsValue

/-- The form of a non-closed argument at a `Name`-typed position. -/
inductive AForm where
  /-- the code's own `j`-th parameter (an outer lambda of the value) -/
  | param (j : Nat)
  /-- `Syntax.getKind x`: the kind of an existing node -/
  | getKind
  /-- a binder of type `SyntaxNodeKind` inside the code (a pattern variable of a match on a node,
  a lambda's parameter) -/
  | nkBinder
  /-- any other inner binder -/
  | binder
  /-- a name operation over non-closed parts: (operation, closed string suffix when `Name.str`) -/
  | computed (op : Name) (suffix : String)
  /-- another application or term: its head -/
  | other (head : Name)
  deriving Inhabited, BEq, Hashable

def AForm.toString : AForm → String
  | .param j => s!"param:{j}"
  | .getKind => "getKind"
  | .nkBinder => "binder:SyntaxNodeKind"
  | .binder => "binder"
  | .computed op s => s!"computed:{op}{if s.isEmpty then "" else ":" ++ s}"
  | .other h => s!"other:{h}"

inductive CtxE where
  | param (j : Nat)
  | inner (nk : Bool)
  | letv (v : Expr)
  deriving Inhabited

def isNameTy (t : Expr) : Bool :=
  let t := t.consumeMData
  t.isConstOf ``Lean.Name || t.isConstOf ``Lean.SyntaxNodeKind

partial def evalNat? (e : Expr) : Option Nat :=
  match e.consumeMData with
  | .lit (.natVal n) => some n
  | e =>
    if e.isAppOfArity ``OfNat.ofNat 3 then evalNat? (e.getArg! 1)
    else if e.isAppOfArity ``instOfNatNat 1 then evalNat? (e.getArg! 0)
    else none

def evalStr? (e : Expr) : Option String :=
  match e.consumeMData with
  | .lit (.strVal s) => some s
  | _ => none

def mkStrN : Std.HashMap Name Nat := Id.run do
  let mut m : Std.HashMap Name Nat := {}
  for i in [1:9] do
    m := m.insert (Name.mkStr2 "Lean" "Name" |>.str s!"mkStr{i}") i
  return m

/-- The name operations of the value level (head constant -> arity). -/
def nameOpsE : Std.HashMap Name Nat := Id.run do
  let mut m : Std.HashMap Name Nat := mkStrN
  for c in [``Name.mkStr, ``Name.str, ``Name.mkNum, ``Name.num, ``Name.append, ``Name.appendCore] do
    m := m.insert c 2
  m := m.insert ``Name.mkSimple 1
  m := m.insert ``String.toName 1
  m := m.insert ``HAppend.hAppend 6
  return m

/-- Evaluates a closed name term (`unf c`: the value of a nullary `Name` definition, if closed). -/
partial def evalName? (unf : Name → Option Name) (e : Expr) : Option Name :=
  let e := e.consumeMData
  match e with
  | .const c _ => if c == ``Name.anonymous then some .anonymous else unf c
  | .app .. =>
    match e.getAppFn with
    | .const c _ =>
      let as := e.getAppArgs
      match mkStrN.get? c with
      | some k =>
        if as.size != k then none
        else as.foldlM (fun (n : Name) a => (evalStr? a).map n.str) .anonymous
      | none =>
        if (c == ``Name.mkStr || c == ``Name.str) && as.size == 2 then
          match evalName? unf as[0]!, evalStr? as[1]! with
          | some n, some s => some (n.str s)
          | _, _ => none
        else if (c == ``Name.mkNum || c == ``Name.num) && as.size == 2 then
          match evalName? unf as[0]!, evalNat? as[1]! with
          | some n, some k => some (n.num k)
          | _, _ => none
        else if c == ``Name.mkSimple && as.size == 1 then
          (evalStr? as[0]!).map (Name.anonymous.str ·)
        else if (c == ``Name.append || c == ``Name.appendCore) && as.size == 2 then
          match evalName? unf as[0]!, evalName? unf as[1]! with
          | some a, some b => some (a ++ b)
          | _, _ => none
        else if c == ``String.toName && as.size == 1 then
          (evalStr? as[0]!).map String.toName
        else if c == ``HAppend.hAppend && as.size == 6 && (as[0]!.consumeMData.isConstOf ``Lean.Name) then
          match evalName? unf as[4]!, evalName? unf as[5]! with
          | some a, some b => some (a ++ b)
          | _, _ => none
        else none
    | _ => none
  | _ => none

/-- Whether `c` is a type former: an inductive type, or a constant whose type ends in a sort. -/
def isTypeFormer (env : Environment) (c : Name) : Bool :=
  match env.find? c with
  | some (.inductInfo _) => true
  | some info =>
    let rec go : Nat → Expr → Bool
      | 0, _ => false
      | n + 1, .forallE _ _ b _ => go n b
      | _, .sort _ => true
      | _, .mdata _ b => go 1 b
      | _, _ => false
    go 64 info.type
  | none => false

/-- The indices of the `Name`/`SyntaxNodeKind`-typed binders of a constant's type. -/
def nameIdxOf (t : Expr) : Array Nat := Id.run do
  let mut out := #[]
  let mut t := t
  let mut i := 0
  for _ in [0:64] do
    match t with
    | .forallE _ d b _ =>
      if isNameTy d then out := out.push i
      t := b; i := i + 1
    | _ => break
  return out

structure VS where
  seen : Std.HashSet Expr := {}
  names : Array Name := #[]
  ments : Std.HashSet Name := {}
  /-- (callee, argument index, form): non-closed arguments at `Name`-typed positions -/
  apps : Array (Name × Nat × AForm) := #[]
  /-- (callee, number of arguments given): uses of a constant with `Name` positions that do not
  supply all of them -/
  escapes : Array (Name × Nat) := #[]
  steps : Nat := 0
  deriving Inhabited

structure WEnv where
  env : Environment
  unf : Name → Option Name
  nameIdx : Std.HashMap Name (Array Nat)

partial def classify (w : WEnv) (ctx : List CtxE) (a : Expr) : AForm :=
  let a := a.consumeMData
  match a with
  | .bvar i =>
    match ctx[i]? with
    | some (.param j) => .param j
    | some (.letv v) => classify w (ctx.drop (i + 1)) v
    | some (.inner nk) => if nk then .nkBinder else .binder
    | none => .other `bvar
  | .app .. =>
    match a.getAppFn with
    | .const c _ =>
      if c == ``Lean.Syntax.getKind then .getKind
      else if nameOpsE.contains c then
        let as := a.getAppArgs
        let suf := if (c == ``Name.str || c == ``Name.mkStr) && as.size == 2 then (evalStr? as[1]!).getD "" else ""
        .computed c suf
      else .other c
    | .bvar _ => .other `applied_bvar
    | _ => .other `app
  | .const c _ => .other c
  | .proj s i _ => .other (`proj ++ s |>.num i)
  | .letE .. => .other `let
  | .lam .. => .other `lam
  | _ => .other `term

partial def walk (w : WEnv) (ctx : List CtxE) (e : Expr) : StateM VS Unit := do
  let closedE := !e.hasLooseBVars
  if closedE then
    if (← get).seen.contains e then return
    modify fun s => { s with seen := s.seen.insert e }
  modify fun s => { s with steps := s.steps + 1 }
  match e with
  | .mdata _ b => walk w ctx b
  | .const c _ =>
    modify fun s => { s with ments := s.ments.insert c }
    if (w.nameIdx.getD c #[]).size > 0 then
      modify fun s => { s with escapes := s.escapes.push (c, 0) }
  | .app .. =>
    if let some n := evalName? w.unf e then
      modify fun s => { s with names := s.names.push n }
      return
    let f := e.getAppFn
    let as := e.getAppArgs
    match f with
    | .const c _ =>
      if isTypeFormer w.env c then return
      modify fun s => { s with ments := s.ments.insert c }
      let idx := w.nameIdx.getD c #[]
      for i in idx do
        if h : i < as.size then
          if (evalName? w.unf as[i]).isNone then
            let fm := classify w ctx as[i]
            modify fun s => { s with apps := s.apps.push (c, i, fm) }
        else
          modify fun s => { s with escapes := s.escapes.push (c, as.size) }
      let skip := match w.env.find? c with
        | some (.ctorInfo v) => v.numParams
        | _ => 0
      for i in [skip:as.size] do
        walk w ctx as[i]!
    | _ =>
      walk w ctx f
      for a in as do walk w ctx a
  | .lam _ t b _ => walk w (.inner (t.consumeMData.isConstOf ``Lean.SyntaxNodeKind) :: ctx) b
  | .letE _ _ v b _ =>
    walk w ctx v
    walk w (.letv v :: ctx) b
  | .proj _ _ s => walk w ctx s
  | _ => pure ()

/-- Walks the code of one constant: its leading lambdas are its parameters. -/
def walkCode (w : WEnv) (v : Expr) : VS := Id.run do
  let mut ctx : List CtxE := []
  let mut e := v
  let mut j := 0
  for _ in [0:256] do
    match e with
    | .lam _ _ b _ => ctx := .param j :: ctx; j := j + 1; e := b
    | .mdata _ b => e := b
    | _ => break
  return (walk w ctx e |>.run {}).2

/-- The code value of a constant (`Lean/Compiler/LCNF/ToDecl.lean:27`): `c._unsafe_rec`'s value when
it exists, else `c`'s own (definitions and opaque constants; theorems are not code). -/
def codeOf? (env : Environment) (c : Name) : Option Expr :=
  let get := fun (n : Name) => match env.find? n with
    | some (.defnInfo d) => some d.value
    | some (.opaqueInfo o) => some o.value
    | _ => none
  get (Name.mkStr c "_unsafe_rec") <|> get c

end GD.DoorsValue
