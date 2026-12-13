/-
 GD.DoorsCore: the configuration, the IR helpers and the state threaded through the stages of
GD.Doors (split of round six; the module doc of the door table is in GD/Doors.lean).
-/
import GD.Env
import GD.DoorsValue
open Lean Lean.IR

namespace GD.Doors

structure Cfg where
  imports : Array Name
  out : System.FilePath
  seeds : System.FilePath
  sites : System.FilePath
  regs : System.FilePath
  report : System.FilePath
  command : String := ""
  why : Array String := #[]
  valueEdges : String := "off"
  /-- round five, item 2: `fixpoint` (registries and writers without a depth bound) or `bounded`
  (round four's two helper levels and two writer rounds, kept only to measure against) -/
  regSearch : String := "fixpoint"

/-- Tab-separated rows of a hand file; `#` starts a comment line, empty lines are skipped. -/
def readRows (p : System.FilePath) : IO (Array (Array String)) := do
  let ls ← IO.FS.lines p
  return ls.filterMap fun l =>
    let l := l.trimAscii.toString
    if l.isEmpty || l.startsWith "#" then none else some (l.splitOn "\t").toArray

/-- Whether a name component is an IR auxiliary suffix (`_lam_3`, `_closed_0`, `_redArg`,
`_boxed`, `_elambda_1`, `spec_2`, `_spec`, ...). -/
def isAuxComponent (s : String) : Bool :=
  s.startsWith "_" || s.startsWith "spec_" || s.startsWith "unsafe_"

/-- The root of an IR declaration name: the part before the first `_at_` component (a
specialization of `f` at `g` is code of `f`), with trailing auxiliary components removed. -/
partial def rootGen (base : Bool) (n0 : Name) : Name :=
  -- hygienic names (`initFn._lam_1._@.M._hyg.2`): strip the base name, keep the macro scopes
  if n0.hasMacroScopes then
    let v := extractMacroScopes n0
    { v with name := rootOfPlain v.name }.review
  else rootOfPlain n0
where rootOfPlain (n : Name) : Name :=
  let comps := n.componentsRev.reverse
  -- `f._at_.g.spec_N`: `f`'s code specialized at `g`. The site root (`base = false`) is the
  -- context `g` (the last `_at_` segment), whose closures the specialization carries; the base
  -- (`base = true`) is `f` (the first segment).
  let rec afterLastAt : List Name → List Name → List Name
    | [], acc => acc
    | c :: rest, acc => if c == .str .anonymous "_at_" then afterLastAt rest [] else afterLastAt rest (acc ++ [c])
  let before := if base then comps.takeWhile (· != .str .anonymous "_at_") else afterLastAt comps []
  let rec strip : List Name → List Name
    | [] => []
    | l => match l.getLast? with
      | some (.str _ s) => if isAuxComponent s && l.length > 1 then strip l.dropLast else l
      | _ => l
  let kept := strip before
  kept.foldl (fun acc c => match c with
    | .str _ s => acc.str s
    | .num _ k => acc.num k
    | .anonymous => acc) .anonymous

/-- The site root of an IR declaration (see `rootGen`). -/
def rootOf (n : Name) : Name := rootGen false n

/-- The base of an IR declaration: the function whose code it is (see `rootGen`). -/
def baseOf (n : Name) : Name := rootGen true n

/-- Whether a name has a `_closed_N` component (a closed term: data shared by the module, not a
part of the function family). -/
def isClosedTerm (n : Name) : Bool :=
  n.components.any fun c => match c with
    | .str _ s => s.startsWith "_closed"
    | _ => false

inductive AVal where
  | str (s : String)
  | name (n : Name)
  | nat (k : Nat)
  | other
  deriving Inhabited, BEq

def nameMkStrN : Std.HashMap Name Nat := Id.run do
  let mut m : Std.HashMap Name Nat := {}
  for i in [1:9] do
    m := m.insert (Name.mkStr2 "Lean" "Name" |>.str s!"mkStr{i}") i
  return m

/-- Evaluates one IR expression over string / name values. -/
def evalExpr (closed : Std.HashMap Name Name) (closedStr : Std.HashMap Name String)
    (vars : Std.HashMap Nat AVal) : IR.Expr → AVal
  | .lit (.str s) => .str s
  | .lit (.num k) => .nat k
  | .ctor i ys =>
    if (i.name == ``Name.anonymous || i.name == `Lean.Name.anonymous._impl) && ys.isEmpty then .name .anonymous
    else .other
  | .fap c ys =>
    if ys.isEmpty then
      match closed.get? c with
      | some n => .name n
      | none => match closedStr.get? c with
        | some s => .str s
        | none => .other
    else
      let argv := fun (a : Arg) => match a with
        | .var x => vars.getD x.idx .other
        | .erased => AVal.other
      match nameMkStrN.get? c with
      | some k =>
        if ys.size == k then
          ys.foldl (fun acc a => match acc, argv a with
            | some n, .str s => some (n.str s)
            | _, _ => none) (some .anonymous) |>.elim .other .name
        else .other
      | none =>
        if (c == ``Name.mkStr || c == `Lean.Name.str._override || c == ``Name.str) && ys.size == 2 then
          match argv ys[0]!, argv ys[1]! with
          | .name n, .str s => .name (n.str s)
          | _, _ => .other
        else if (c == ``Name.mkNum || c == `Lean.Name.num._override || c == ``Name.num) && ys.size == 2 then
          match argv ys[0]!, argv ys[1]! with
          | .name n, .nat k => .name (n.num k)
          | _, _ => .other
        else .other
  | _ => .other

/-- Walks a body: the function references, the names it builds, and the value it returns (on a
straight-line path). -/
partial def irWalk (closed : Std.HashMap Name Name) (closedStr : Std.HashMap Name String)
    (vars : Std.HashMap Nat AVal) (b : FnBody) (refs : Array Name) (names : Array Name) :
    Array Name × Array Name × AVal :=
  match b with
  | .vdecl x _ e k =>
    let refs := match e with
      | .fap c _ => refs.push c
      | .pap c _ => refs.push c
      | _ => refs
    let v := evalExpr closed closedStr vars e
    let names := match v with
      | .name n => names.push n
      | _ => names
    irWalk closed closedStr (vars.insert x.idx v) k refs names
  | .jdecl _ _ v k =>
    let (refs, names, _) := irWalk closed closedStr vars v refs names
    irWalk closed closedStr vars k refs names
  | .case _ _ _ alts =>
    let (refs, names) := alts.foldl (fun (r, n) alt =>
      let (r, n, _) := irWalk closed closedStr vars alt.body r n
      (r, n)) (refs, names)
    (refs, names, .other)
  | .ret (.var x) => (refs, names, vars.getD x.idx .other)
  | .ret _ | .jmp .. | .unreachable => (refs, names, .other)
  | other => irWalk closed closedStr vars other.body refs names

/-- Round five, part two (ii): the string values a body holds outside a closed name: every string
literal and every closed string term it calls (`fap c []` with `closedStr c`). -/
partial def strLits (closedStr : Std.HashMap Name String) (b : FnBody) (acc : Array String) : Array String :=
  match b with
  | .vdecl _ _ e k =>
    let acc := match e with
      | .lit (.str s) => acc.push s
      | .fap c ys => if ys.isEmpty then (match closedStr.get? c with | some s => acc.push s | none => acc) else acc
      | _ => acc
    strLits closedStr k acc
  | .jdecl _ _ v k => strLits closedStr k (strLits closedStr v acc)
  | .case _ _ _ alts => alts.foldl (fun a alt => strLits closedStr alt.body a) acc
  | .ret _ | .jmp .. | .unreachable => acc
  | other => strLits closedStr other.body acc

/-- The atom builders: a string given to them is the text of an atom (a token), never a kind. -/
def atomFns : List Name := [`Lean.Syntax.atom._override, `Lean.mkAtom, `Lean.mkAtomFrom, `Lean.Syntax.mkAtom,
  `Lean.Parser.symbol, `Lean.Parser.nonReservedSymbol, `Lean.Parser.unicodeSymbol]

/-- Constructors whose string argument is token or display text: the atom, the ParserDescr tokens,
and `Std.Format.text` (printing). -/
def atomCtors : List Name := [`Lean.Syntax.atom, `Lean.ParserDescr.symbol, `Lean.ParserDescr.nonReservedSymbol,
  `Lean.ParserDescr.unicodeSymbol, `Std.Format.text]

/-- The variables a body passes to an atom builder (the `Lean.Syntax.atom` constructor or `atomFns`). -/
partial def atomArgVars (b : FnBody) (acc : Array Nat) : Array Nat :=
  match b with
  | .vdecl _ _ e k =>
    let acc := match e with
      | .ctor i ys => if atomCtors.contains i.name then ys.foldl (fun a y => match y with | .var v => a.push v.idx | _ => a) acc else acc
      | .fap c ys => if atomFns.contains c then ys.foldl (fun a y => match y with | .var v => a.push v.idx | _ => a) acc else acc
      | _ => acc
    atomArgVars k acc
  | .jdecl _ _ v k => atomArgVars k (atomArgVars v acc)
  | .case _ _ _ alts => alts.foldl (fun a alt => atomArgVars alt.body a) acc
  | .ret _ | .jmp .. | .unreachable => acc
  | other => atomArgVars other.body acc

/-- The body without the bindings of `xs` and with every atom-builder call replaced by a literal:
a variable of `xs` that is still mentioned in its printed form has another use. -/
partial def stripAtomUses (xs : Array Nat) (b : FnBody) : FnBody :=
  let usesXs := fun (ys : Array Arg) => ys.any fun y => match y with | .var v => xs.contains v.idx | _ => false
  match b with
  | .vdecl x t e k =>
    if xs.contains x.idx then stripAtomUses xs k
    else
      let e := match e with
        | .ctor i ys => if atomCtors.contains i.name && usesXs ys then IR.Expr.lit (.num 0) else e
        | .fap c ys => if atomFns.contains c && usesXs ys then IR.Expr.lit (.num 0) else e
        | _ => e
      .vdecl x t e (stripAtomUses xs k)
  | .inc x n c p k => if xs.contains x.idx then stripAtomUses xs k else .inc x n c p (stripAtomUses xs k)
  | .dec x n c p k => if xs.contains x.idx then stripAtomUses xs k else .dec x n c p (stripAtomUses xs k)
  | .jdecl j ys v k => .jdecl j ys (stripAtomUses xs v) (stripAtomUses xs k)
  | .case tid x xType alts => .case tid x xType (alts.map fun alt => alt.modifyBody (stripAtomUses xs))
  | .ret _ | .jmp .. | .unreachable => b
  | other => other.setBody (stripAtomUses xs other.body)

/-- Whether the printed body mentions the variable `x_i` (as a whole token). -/
def mentionsVar (txt : String) (i : Nat) : Bool :=
  let parts := txt.splitOn s!"x_{i}"
  (List.range parts.length).any fun j =>
    if j == 0 then false
    else
      let before := parts[j-1]!
      let after := parts[j]!
      let okBefore := match before.toList.getLast? with
        | some c => !(c.isAlphanum || c == '_' || c == '.')
        | none => true
      let okAfter := match after.toList.head? with
        | some c => !c.isDigit
        | none => true
      okBefore && okAfter

/-- Round five, part two (ii): the strings a body holds outside a closed name and outside an atom:
(string, origin variable) for every literal and closed string term, minus those whose variable is
used only as an atom's text. -/
partial def strVarsOf (closedStr : Std.HashMap Name String) (b : FnBody) (acc : Array (Nat × String)) : Array (Nat × String) :=
  match b with
  | .vdecl x _ e k =>
    let acc := match e with
      | .lit (.str s) => acc.push (x.idx, s)
      | .fap c ys => if ys.isEmpty then (match closedStr.get? c with | some s => acc.push (x.idx, s) | none => acc) else acc
      | _ => acc
    strVarsOf closedStr k acc
  | .jdecl _ _ v k => strVarsOf closedStr k (strVarsOf closedStr v acc)
  | .case _ _ _ alts => alts.foldl (fun a alt => strVarsOf closedStr alt.body a) acc
  | .ret _ | .jmp .. | .unreachable => acc
  | other => strVarsOf closedStr other.body acc

def strPartsOf (closedStr : Std.HashMap Name String) (b : FnBody) : Array String := Id.run do
  let sv := strVarsOf closedStr b #[]
  if sv.isEmpty then return #[]
  let atomVs := atomArgVars b #[]
  let cand := (sv.filter fun (x, _) => atomVs.contains x).map (·.1)
  let txt := if cand.isEmpty then "" else toString (stripAtomUses cand b)
  let mut out : Array String := #[]
  for (x, s) in sv do
    if cand.contains x && !mentionsVar txt x then continue
    out := out.push s
  return out

/-- Every string value of a body, before the atom filter of `strPartsOf` (round six, item 4: the
hits that filter drops are reported as `skipped:atom`). -/
def strPartsAll (closedStr : Std.HashMap Name String) (b : FnBody) : Array String :=
  (strVarsOf closedStr b #[]).map (·.2)

/-- Whether `x` is a proper component suffix of `d` (`Command.eval`, `eval` of
`Lean.Parser.Command.eval`). -/
def isProperSuffix (x d : Name) : Bool :=
  let xs := x.components
  let ds := d.components
  !x.isAnonymous && xs.length < ds.length && ds.drop (ds.length - xs.length) == xs

/-! ### Interprocedural name values (G1 of the second review)

Closed `String`, `Name` and `Nat` values flow from every call site (`fap`, `pap`; a `_boxed`
wrapper is an ordinary caller) into the parameters of the callee, as SETS, to a fixed point; jump
arguments flow into the parameters of their join point. A parameter whose values are not all known
holds `top`: every parameter of a function without an IR caller, of an export / `implemented_by`
target, of a keyed-table entry, of an initializer, and every parameter at or after `|ys|` of a
`pap f ys` (the rest arrives through `ap`). A set that would grow past `valCap` values becomes
`top` too (a widening: the values it holds stay, and every construction that reads it is reported).
A name construction that reads `top` is reported `NAME-UNRESOLVED`; its known values still give
their edges. -/

/-- A set of closed values, each with its ORIGIN: the function whose body introduced it (a literal,
a closed constant it loads, or a construction over values of its own). A name built from values a
caller passed is attributed to that caller (the origin of the parts), not to the generic helper
that receives the values of every caller: the caller is on the stack whenever the helper builds
that name. `top` = some value is not known. -/
structure VSet where
  vals : Array (AVal × Name) := #[]
  top : Bool := false
  deriving Inhabited

def valCap : Nat := 64

def VSet.topv : VSet := { top := true }

def VSet.add (s : VSet) (v : AVal × Name) : VSet :=
  match v.1 with
  | .other => { s with top := true }
  | _ =>
    if s.vals.contains v then s
    else if s.vals.size ≥ valCap then { s with top := true }
    else { s with vals := s.vals.push v }

def VSet.union (a b : VSet) : VSet :=
  let a := if b.top then { a with top := true } else a
  b.vals.foldl VSet.add a

def VSet.size (s : VSet) : Nat := s.vals.size + (if s.top then 1 else 0)

def VSet.single (v : AVal) (o : Name) : VSet := { vals := #[(v, o)] }

/-- The name-construction operations the evaluator interprets: (kind, arity). Kinds: `mkStrN`,
`str` (name, string), `num` (name, nat), `simple` (string), `append` (name, name), `toName`
(string, dotted). -/
def nameOps : Std.HashMap Name (String × Nat) := Id.run do
  let mut m : Std.HashMap Name (String × Nat) := {}
  for i in [1:9] do
    m := m.insert (Name.mkStr2 "Lean" "Name" |>.str s!"mkStr{i}") ("mkStrN", i)
  for c in [``Name.mkStr, `Lean.Name.str._override, ``Name.str] do m := m.insert c ("str", 2)
  for c in [``Name.mkNum, `Lean.Name.num._override, ``Name.num] do m := m.insert c ("num", 2)
  m := m.insert ``Name.mkSimple ("simple", 1)
  m := m.insert ``Name.append ("append", 2)
  m := m.insert ``Name.appendCore ("append", 2)
  m := m.insert ``String.toName ("toName", 1)
  return m

/-- Evaluates one IR expression of function `self` over value sets. The second component is
`some op` when the expression is a name construction that read an unknown value. -/
def evalSet (self : Name) (closed : Std.HashMap Name Name) (closedStr : Std.HashMap Name String)
    (vars : Std.HashMap Nat VSet) (e : IR.Expr) : VSet × Option String :=
  match e with
  | .lit (.str s) => (VSet.single (.str s) self, none)
  | .lit (.num k) => (VSet.single (.nat k) self, none)
  | .ctor i ys =>
    if (i.name == ``Name.anonymous || i.name == `Lean.Name.anonymous._impl) && ys.isEmpty then
      (VSet.single (.name .anonymous) self, none)
    else (VSet.topv, none)
  | .fap c ys =>
    if ys.isEmpty then
      match closed.get? c with
      | some n => (VSet.single (.name n) self, none)
      | none => match closedStr.get? c with
        | some s => (VSet.single (.str s) self, none)
        | none => (VSet.topv, none)
    else
      match nameOps.get? c with
      | none => (VSet.topv, none)
      | some (op, k) =>
        if ys.size != k then (VSet.topv, some s!"{c}/arity")
        else
          let sets := ys.map fun a => match a with
            | .var x => vars.getD x.idx VSet.topv
            | .erased => VSet.topv
          let unres := sets.any (·.top)
          -- the product of the known values (capped: a product past 4 * valCap is `top`)
          let combos : Array (Array (AVal × Name)) := sets.foldl (fun acc s =>
            if acc.size > 4 * valCap then acc
            else acc.flatMap fun pre => s.vals.map fun v => pre.push v) #[#[]]
          let capped := combos.size > 4 * valCap
          let res : VSet := combos.foldl (fun (r : VSet) args =>
            let avs : List AVal := (args.map (·.1)).toList
            let v : AVal := match op, avs with
              | "mkStrN", xs => xs.foldl (fun (acc : AVal) (x : AVal) => match acc, x with
                  | AVal.name n, AVal.str s => AVal.name (n.str s)
                  | _, _ => AVal.other) (AVal.name .anonymous)
              | "str", [AVal.name n, AVal.str s] => AVal.name (n.str s)
              | "num", [AVal.name n, AVal.nat j] => AVal.name (n.num j)
              | "simple", [AVal.str s] => AVal.name (Name.anonymous.str s)
              | "append", [AVal.name a, AVal.name b] => AVal.name (a ++ b)
              | "toName", [AVal.str s] => AVal.name s.toName
              | _, _ => AVal.other
            -- the origins: the callers that supplied parts, or `self` when every part is its own
            let foreign := (args.map (·.2)).toList.eraseDups.filter (· != self)
            let origins := if foreign.isEmpty then [self] else foreign
            -- a value of the wrong type cannot reach the operation at run time: dropped
            match v with
            | .other => r
            | _ => origins.foldl (fun r o => r.add (v, o)) r) {}
          let res := if unres || capped then { res with top := true } else res
          (res, if unres || capped then some (toString c) else none)
  | _ => (VSet.topv, none)

/-- The state of one body walk. -/
structure NWalk where
  vars : Std.HashMap Nat VSet := {}
  jargs : Std.HashMap Nat (Array VSet) := {}
  /-- (callee, argument sets, is a `pap`) -/
  calls : Array (Name × Array VSet × Bool) := #[]
  /-- (name, origin) -/
  built : Array (Name × Name) := #[]
  /-- (operation, variable) of the constructions that read an unknown value -/
  unres : Array (String × Nat) := #[]
  /-- round five, part two (KIND-PREFIX): (variable, the known name values of the leading part) of
  the constructions that read an unknown value: the first operand of `str` / `num` / `append`, the
  leading known strings of `mkStrN` -/
  unresPre : Array (Nat × Array Name) := #[]
  deriving Inhabited

partial def nwalk (self : Name) (closed : Std.HashMap Name Name) (closedStr : Std.HashMap Name String) :
    FnBody → StateM NWalk Unit
  | .vdecl x _ e k => do
    let s ← get
    let argv := fun (a : Arg) => match a with
      | .var y => s.vars.getD y.idx VSet.topv
      | .erased => VSet.topv
    match e with
    | .fap c ys => modify fun s => { s with calls := s.calls.push (c, ys.map argv, false) }
    | .pap c ys => modify fun s => { s with calls := s.calls.push (c, ys.map argv, true) }
    | _ => pure ()
    let (v, u) := evalSet self closed closedStr s.vars e
    modify fun s => Id.run do
      let mut s := s
      for (a, o) in v.vals do
        if let .name n := a then s := { s with built := s.built.push (n, o) }
      if let some op := u then s := { s with unres := s.unres.push (op, x.idx) }
      -- the known leading part of an unresolved construction (round five, part two)
      if u.isSome then
        if let .fap c ys := e then
          if let some (op, _) := nameOps.get? c then
            let sets := ys.map argv
            let pre : Array Name :=
              if op == "str" || op == "num" || op == "append" then
                match sets[0]? with
                | some s0 => s0.vals.filterMap fun (a, _) => match a with | .name n => some n | _ => none
                | none => #[]
              else if op == "mkStrN" then Id.run do
                let mut acc : Array Name := #[.anonymous]
                for st in sets do
                  if st.top then break
                  acc := acc.flatMap fun p => st.vals.filterMap fun (a, _) => match a with
                    | .str t => some (p.str t) | _ => none
                  if acc.size > 4 * valCap then break
                return acc.filter (!·.isAnonymous)
              else #[]
            unless pre.isEmpty do s := { s with unresPre := s.unresPre.push (x.idx, pre) }
      return { s with vars := s.vars.insert x.idx v }
    nwalk self closed closedStr k
  | .jdecl j xs v k => do
    nwalk self closed closedStr k
    let s ← get
    let as := s.jargs.getD j.idx #[]
    modify fun s => Id.run do
      let mut vars := s.vars
      for i in [0:xs.size] do
        vars := vars.insert xs[i]!.x.idx (as[i]?.getD {})
      return { s with vars := vars }
    nwalk self closed closedStr v
  | .jmp j ys => modify fun s =>
    let argv := fun (a : Arg) => match a with
      | .var y => s.vars.getD y.idx VSet.topv
      | .erased => VSet.topv
    let old := s.jargs.getD j.idx #[]
    let new := ys.mapIdx fun i a => (old[i]?.getD {}).union (argv a)
    { s with jargs := s.jargs.insert j.idx new }
  | .case _ _ _ alts => do
    for alt in alts do nwalk self closed closedStr alt.body
  | .ret _ | .unreachable => pure ()
  | other => nwalk self closed closedStr other.body

/-! ### Where an unresolved name goes (the kind-flow check of G1)

A taint walk of one body from seed variables: a tainted value flows into every variable computed
from it (constructor, projection, call result: conservative), into join-point parameters through
`jmp`, into the callee's parameter at a call (`fap`, `pap`), and to the callers through `ret`.
It ENDS AS A KIND at the kind position of a `Lean.Syntax.node` constructor (argument 1) or of a
call to a kind-taking node builder (`kindSinks`). It ESCAPES through `ap` (an unknown closure)
and through a store into a reference (`ST.Prim.Ref.*`). -/

/-- Taint levels: 2 = the value may BE the name (or hold it where a projection gives it back),
1 = the name is inside a `Syntax` value only as an identifier's name or below a node's
arguments (a projection of the node's kind does not give it back), 0 = untainted. -/
structure TWalk where
  lv : Std.HashMap Nat Nat := {}
  ctorOf : Std.HashMap Nat Name := {}
  jt : Std.HashMap Nat (Array Nat) := {}
  sink : Option String := none
  escape : Option String := none
  retLv : Nat := 0
  /-- (callee, parameter index, level) that receive a tainted value -/
  deps : Array (Name × Nat × Nat) := #[]
  deriving Inhabited

/-- Node builders that take a kind: (function, index of the kind argument). -/
def kindSinks : Std.HashMap Name Nat := Id.run do
  let mut m : Std.HashMap Name Nat := {}
  m := m.insert ``Lean.mkNode 0
  m := m.insert ``Lean.Syntax.node1 1
  m := m.insert ``Lean.Syntax.node2 1
  m := m.insert ``Lean.Syntax.node3 1
  m := m.insert ``Lean.Syntax.node4 1
  m := m.insert ``Lean.Syntax.node5 1
  m := m.insert ``Lean.Syntax.node6 1
  m := m.insert ``Lean.Syntax.node7 1
  m := m.insert ``Lean.Syntax.node8 1
  m := m.insert ``Lean.Syntax.setKind 1
  return m

def isRefStore (c : Name) : Bool :=
  (`ST.Prim.Ref).isPrefixOf c && c != `ST.Prim.Ref.get

def syntaxCtors : List Name := [``Lean.Syntax.node, ``Lean.Syntax.ident, ``Lean.Syntax.atom, ``Lean.Syntax.missing]

/-- `retOf c j l`: the taint level of `c`'s result when its parameter `j` has level `l` (`none`: `c`
has no IR body; the result then gets the argument's level). -/
partial def twalk (callSeed : Option Name) (retOf : Name → Nat → Nat → Option Nat) :
    FnBody → StateM TWalk Unit
  | .vdecl x _ e k => do
    let s ← get
    let lvA : Arg → Nat := fun a => match a with
      | .var y => s.lv.getD y.idx 0
      | .erased => 0
    let mut t : Nat := 0
    match e with
    | .ctor i ys | .reuse _ i _ ys =>
      let m := ys.foldl (fun acc a => max acc (lvA a)) 0
      if i.name == ``Lean.Syntax.node && ys.size ≥ 2 && lvA ys[1]! == 2 then
        modify fun s => { s with sink := s.sink <|> some "Syntax.node" }
      t := if syntaxCtors.contains i.name then min m 1 else m
    | .proj idx y =>
      let l := s.lv.getD y.idx 0
      t := if l == 0 then 0
        else if l == 2 then 2
        else match s.ctorOf.get? y.idx with
          | some c =>
            -- a projection of a Syntax value of known constructor: an identifier's name gives the
            -- name back; a node's kind was checked where the node was built; its arguments and
            -- the rest stay inside Syntax
            if c == ``Lean.Syntax.ident && idx == 2 then 2
            else if c == ``Lean.Syntax.node && idx == 1 then 0
            else 1
          | none => 2
    | .uproj _ y | .sproj _ _ y | .unbox y | .box _ y => t := s.lv.getD y.idx 0
    | .fap c ys | .pap c ys =>
      if let some ki := kindSinks.get? c then
        if ki < ys.size && lvA ys[ki]! == 2 then
          modify fun s => { s with sink := s.sink <|> some (toString c) }
      if isRefStore c && ys.any (fun a => lvA a != 0) then
        modify fun s => { s with escape := s.escape <|> some (toString c) }
      let isPap := e matches .pap ..
      for j in [0:ys.size] do
        let l : Nat := lvA ys[j]!
        if l != 0 then
          modify fun s => { s with deps := s.deps.push (c, j, l) }
          if isPap then t := 2
          else
            t := max t (match retOf c j l with
              | some r => r
              | none => l)
      if let some cs := callSeed then
        if c == cs && !isPap then t := 2
    | .ap f ys =>
      if ys.any (fun a => lvA a != 0) then
        modify fun s => { s with escape := s.escape <|> some "ap" }
        t := 2
      if s.lv.getD f.idx 0 != 0 then t := 2
    | _ => pure ()
    if t > 0 then modify fun s => { s with lv := s.lv.insert x.idx t }
    twalk callSeed retOf k
  | .jdecl j xs v k => do
    twalk callSeed retOf k
    let s ← get
    let ts := s.jt.getD j.idx #[]
    for i in [0:xs.size] do
      let l : Nat := ts[i]?.getD 0
      if l != 0 then modify fun s => { s with lv := s.lv.insert xs[i]!.x.idx l }
    twalk callSeed retOf v
  | .jmp j ys => modify fun s =>
    let old := s.jt.getD j.idx #[]
    let new := ys.mapIdx fun i a => max (old[i]?.getD 0) (match a with
      | .var y => s.lv.getD y.idx 0
      | .erased => 0)
    { s with jt := s.jt.insert j.idx new }
  | .set _ _ y k => do
    let s ← get
    let ly : Nat := match y with | .var v => s.lv.getD v.idx 0 | .erased => 0
    if ly != 0 then
      modify fun s => { s with escape := s.escape <|> some "set" }
    twalk callSeed retOf k
  | .case _ x _ alts => do
    for alt in alts do
      let saved := (← get).ctorOf
      match alt with
      | .ctor info _ => modify fun s => { s with ctorOf := s.ctorOf.insert x.idx info.name }
      | .default _ => pure ()
      twalk callSeed retOf alt.body
      modify fun s => { s with ctorOf := saved }
  | .ret (.var x) => modify fun s => { s with retLv := max s.retLv (s.lv.getD x.idx 0) }
  | .ret _ | .unreachable => pure ()
  | other => twalk callSeed retOf other.body

partial def papTargetsOf (b : FnBody) (acc : Array Name) : Array Name :=
  match b with
  | .vdecl _ _ (.pap c _) k => papTargetsOf k (acc.push c)
  | .jdecl _ _ v k => papTargetsOf k (papTargetsOf v acc)
  | .case _ _ _ alts => alts.foldl (fun a alt => papTargetsOf alt.body a) acc
  | .ret _ | .jmp .. | .unreachable => acc
  | other => papTargetsOf other.body acc

/-- The `addBuiltin` registrations of a body: (table constant, key, declaration name) for every
`Lean.KeyedDeclsAttribute.addBuiltin[._redArg] table key declName value` whose table is a constant
and whose key and declaration name evaluate to names. Used to read the builtin entries of modules
whose initializers did not run in this process (Lake's, the tool links Lean only). -/
partial def scanAddBuiltin (closed : Std.HashMap Name Name) (closedStr : Std.HashMap Name String)
    (vars : Std.HashMap Nat AVal) (consts : Std.HashMap Nat Name) (b : FnBody)
    (acc : Array (Name × Name × Name)) : Array (Name × Name × Name) :=
  match b with
  | .vdecl x _ e k =>
    let v := evalExpr closed closedStr vars e
    let consts := match e with
      | .fap c ys => if ys.isEmpty then consts.insert x.idx c else consts
      | _ => consts
    let acc := match e with
      | .fap c ys =>
        if (c == ``KeyedDeclsAttribute.addBuiltin || c == `Lean.KeyedDeclsAttribute.addBuiltin._redArg) then
          -- the explicit arguments are the last five or four: (γ?) attr key declName value (world)
          let args := ys.filterMap fun | .var y => some y.idx | .erased => none
          let rec find (i : Nat) (fuel : Nat) : Option (Name × Name × Name) :=
            match fuel with
            | 0 => none
            | fuel + 1 =>
              if i + 2 < args.size then
                match consts.get? args[i]!, vars.getD args[i+1]! .other, vars.getD args[i+2]! .other with
                | some t, .name key, .name d => some (t, key, d)
                | _, _, _ => find (i + 1) fuel
              else none
          match find 0 8 with
          | some r => acc.push r
          | none => acc
        else acc
      | _ => acc
    scanAddBuiltin closed closedStr (vars.insert x.idx v) consts k acc
  | .jdecl _ _ v k =>
    scanAddBuiltin closed closedStr vars consts k (scanAddBuiltin closed closedStr vars consts v acc)
  | .case _ _ _ alts => alts.foldl (fun a alt => scanAddBuiltin closed closedStr vars consts alt.body a) acc
  | .ret _ | .jmp .. | .unreachable => acc
  | other => scanAddBuiltin closed closedStr vars consts other.body acc

/-- The extern symbols of an `ExternAttrData` (`standard` entries). -/
def externSyms (d : ExternAttrData) : List String :=
  d.entries.filterMap fun
    | .standard _ s => some s
    | _ => none

def doorPrefixes : List String := ["lean_eval", "lean_run", "lean_load", "lean_dynlib"]

def isDoorLike (s : String) : Bool := doorPrefixes.any (fun p => s.startsWith p)

/-- Whether the type of a constant is `KeyedDeclsAttribute _`. -/
def isKeyedTableType (t : Lean.Expr) : Bool :=
  t.getAppFn.isConstOf ``KeyedDeclsAttribute

/-- Whether the type of a constant is `IO.Ref _` / `ST.Ref _ _`. -/
def isRefType (t : Lean.Expr) : Bool :=
  t.getAppFn.isConstOf ``IO.Ref || t.getAppFn.isConstOf ``ST.Ref

/-- Reverse BFS from `starts` over `rev` (callee -> callers); returns parent pointers (node ->
the node it was reached from, the start for starts). -/
def reverseReach (rev : Std.HashMap Name (Array Name)) (starts : Array Name) :
    Std.HashMap Name Name := Id.run do
  let mut parent : Std.HashMap Name Name := {}
  let mut queue : Array Name := #[]
  for s in starts do
    unless parent.contains s do
      parent := parent.insert s s
      queue := queue.push s
  let mut i := 0
  while h : i < queue.size do
    let n := queue[i]
    i := i + 1
    for c in rev.getD n #[] do
      unless parent.contains c do
        parent := parent.insert c n
        queue := queue.push c
  return parent

/-- The path from `n` to the start it was reached from. -/
def pathOf (parent : Std.HashMap Name Name) (n : Name) : Array Name := Id.run do
  let mut out := #[n]
  let mut cur := n
  -- no length bound (round five): parent pointers of a BFS end at a start (p == cur)
  let mut go := true
  while go do
    match parent.get? cur with
    | some p => if p == cur then go := false else out := out.push p; cur := p
    | none => go := false
  return out

def nameLt (a b : Name) : Bool := toString a < toString b

/-- Unfolds the head of a type while it is a definition (`IO`, `EIO`, `EStateM`, `ReaderT`,
`StateRefT`, abbreviations such as `DerivingHandler`, ...): a weak head normal form by delta and
beta only. Structures and inductives stop it. -/
partial def unfoldHead (env : Environment) (e0 : Lean.Expr) : Lean.Expr :=
  -- round five: no fuel (round four stopped after 32 unfoldings); delta and beta on the head of a
  -- well-typed type terminate
  let e := e0.consumeMData
  match e.getAppFn with
  | .const c us =>
    match env.find? c with
    | some (.defnInfo d) =>
      unfoldHead env ((d.value.instantiateLevelParams d.levelParams us).betaRev e.getAppRevArgs)
    | _ => e
  | .mdata _ b => unfoldHead env (b.betaRev e.getAppRevArgs)
  | _ => e

/-- Whether a type is a function after unfolding its head: a `forall`, `IO α` and other monadic
actions (functions of the world or of a context once unfolded), or `Option` of one (`replay?`). -/
partial def isFnType (env : Environment) (t : Lean.Expr) : Bool :=
  let t := unfoldHead env t
  if t.isForall then true
  else if t.getAppFn.isConstOf ``Option && t.getAppNumArgs == 1 then isFnType env t.appArg!
  else false

/-- Whether a value type holds a function anywhere: itself, a type argument (any depth: a type is a
finite term), or a field of a structure (each structure visited once, so recursive structures stop).
Used to check `cut data` registry decisions. Round five: no depth bound (round four stopped at 4). -/
partial def holdsFnV (env : Environment) (visited : NameSet) (t : Lean.Expr) : Bool :=
  let t := unfoldHead env t
  if t.isForall then true
  else
    let argsFn := t.getAppArgs.any fun a => holdsFnV env visited a
    if argsFn then true
    else match t.getAppFn.constName? with
      | some s =>
        if isStructure env s && !visited.contains s then
          let visited := visited.insert s
          (getStructureFieldsFlattened env s (includeSubobjectFields := false)).any fun f =>
            match env.find? (((findField? env s f).getD s) ++ f) with
            | some info =>
              -- the field's projection type: drop the parameters and `self`; a forall that remains
              -- is a function-typed field
              let ctor := getStructureCtor env ((findField? env s f).getD s)
              Id.run do
                let mut ft := info.type
                for _ in [0:ctor.numParams + 1] do
                  match ft with
                  | .forallE _ _ b _ => ft := b
                  | _ => pure ()
                return isFnType env ft || holdsFnV env visited ft
            | none => false
        else false
      | none => false

def holdsFn (env : Environment) (_depth : Nat) (t : Lean.Expr) : Bool := holdsFnV env {} t

/-- The function-typed fields of structure `s` (flattened), if it is a structure. A field is
function-typed when its type, its head unfolded (`unfoldHead`), is a `forall` or an `Option` of one:
`IO σ` (`mkInitial`), `ReaderT`, abbreviations of function types, `Option (ReplayFn σ)`. -/
def fnFields (env : Environment) (s : Name) : Array Name := Id.run do
  unless isStructure env s do return #[]
  let mut out := #[]
  for f in getStructureFieldsFlattened env s (includeSubobjectFields := false) do
    -- the structure that declares the field (a parent, for an inherited field)
    let owner := (findField? env s f).getD s
    let ctor := getStructureCtor env owner
    match env.find? (owner ++ f) with
    | some info =>
      -- drop the parameters and `self`
      let mut t := info.type
      for _ in [0:ctor.numParams + 1] do
        match t with
        | .forallE _ _ b _ => t := b
        | _ => pure ()
      if isFnType env t then out := out.push f
    | none => pure ()
  return out

/-- `Module:line` of a declaration (its declaration range), for the report. -/
def declLoc (env : Environment) (n : Name) : String :=
  let m := match env.getModuleIdxFor? n with
    | some idx => (env.header.moduleNames[idx.toNat]?).map toString |>.getD "?"
    | none => "?"
  let r := declRangeExt.find? (level := .exported) env n <|> declRangeExt.find? (level := .server) env n
  match r with
  | some rs => s!"{m}:{rs.range.pos.line}"
  | none => s!"{m}:?"

/-- The values one stage of `run` hands to the later ones (round six: the split of the former
single `runUnsafe`; every field is a variable of that function, with its name). -/
structure St where
  env : Environment
  rep : Array String
  fail : Bool
  seedRows : Array (Array String)
  siteRows : Array (Array String)
  dispatch : NameSet
  conds : Array (Name × Name × String × Array Name)
  parserKinds : Lean.Parser.SyntaxNodeKindSet
  ir : Std.HashMap Name Decl
  names : Array Name
  family : Std.HashMap Name (Array Name)
  closed : Std.HashMap Name Name
  fwd : Std.HashMap Name (Array Name)
  builtNames : Std.HashMap Name (Array Name)
  nIrRefs : Nat
  irOnly : Std.HashMap Name (Array Name)
  exportOf : Std.HashMap String Name
  implBy : Array (Name × Name)
  initFnOf : Array (Name × Name)
  ioUnitInits : Array Name
  keyedTables : Array Name
  refConsts : NameSet
  addEdge : Std.HashMap Name (Array Name) → Name → Name → Std.HashMap Name (Array Name)
  nExtern : Nat
  externSymOfNode : Std.HashMap Name String
  keyedSet : NameSet
  kindEntries : Std.HashMap Name (Array Name)
  nTableEdges : Nat
  printerEntries : NameSet
  nHarvest : Nat
  nHarvestNew : Nat
  nameUnres : Array (Name × String × Nat)
  prefUnres : Array (Name × Nat × Name)
  initFam : NameSet
  nKindEdges : Nat
  irKindRows : Array String
  atomicKinds : NameSet
  dk : Array Name
  prefDecision : Std.HashMap String String
  dkSet : NameSet
  prefAny : Array Name := #[]
  nRefEdges : Nat := 0
  nCut : Nat := 0
  hasAt : Name → Bool := fun _ => false
  regDecision : Std.HashMap Name (String × String × String) := {}
  registries : Std.HashMap Name (Array (Name × Name)) := {}
  nRegFollow : Nat := 0
  nRegCut : Nat := 0
  condEdges : Array (Name × Name × String × Array Name) := #[]
  fwdNoValue : Std.HashMap Name (Array Name) := {}
  nMapFail : Nat := 0
  constPieces : Std.HashMap Name (Array Name) := {}
  nValKindEdges : Nat := 0
  nInlineEdges : Nat := 0
  valueRows : Array String := #[]
  valueLabel : Std.HashMap (Name × Name) String := {}
  anyKindConsts : Array Name := #[]
  rev : Std.HashMap Name (Array Name) := {}
  nEdges : Nat := 0
  seedNodes : NameSet := {}
  cls : Std.HashMap String (String × String) := {}
  siteRoots : Array Name := #[]
  rStarts : Array Name := #[]
  rClassStarts : Array Name := #[]
  nUnclassified : Nat := 0
  classCount : Std.HashMap String Nat := {}
  cParent : Std.HashMap Name Name := {}
  revIR : Std.HashMap Name (Array Name) := {}
  stateDepth : Nat := 0
  stateUseMax : Nat := 0
  rParent : Std.HashMap Name Name := {}
  anyParent : Std.HashMap Name Name := {}
  condReach : Array (String × Std.HashMap Name Name × Std.HashMap Name Name) := #[]
  rows : Array String := #[]
  nKindsC : Nat := 0
  nAny : Nat := 0
  kinds : Array Name := #[]
  nCarrier : Nat := 0
  nHooks : Nat := 0
  nHooksC : Nat := 0
  /-- round six (F1): the run graph (GD/DoorsRun.lean) and what the registry search measured -/
  runFwd : Std.HashMap Name (Array Name) := {}
  regNote : String := ""

end GD.Doors
