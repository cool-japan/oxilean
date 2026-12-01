import Lean
/- W7 helper: pasted at the top of each experiment file (after the imports) by run.sh.
   #w7descr id      -- prints the decoded description of a ParserDescr constant (or all constants
                       whose name contains a substring, with #w7descrs "substr")
   #w7parse cat "input"  -- parses input with the current environment and prints the canonical tree
   #w7tok "t"       -- prints whether t is in the current token table
-/
open Lean Meta Elab Command

namespace W7
partial def decName? (e : Expr) : Option Name :=
  let e := e.consumeMData
  match e.getAppFn.constName?, e.getAppArgs with
  | some ``Lean.Name.anonymous, #[] => some .anonymous
  | some ``Lean.Name.mkStr, #[p, s] => do let p ← decName? p; let s ← decStr? s; pure (.str p s)
  | some ``Lean.Name.str, #[p, s] => do let p ← decName? p; let s ← decStr? s; pure (.str p s)
  | some ``Lean.Name.mkNum, #[p, n] => do let p ← decName? p; let n ← decNat? n; pure (.num p n)
  | some ``Lean.Name.num, #[p, n] => do let p ← decName? p; let n ← decNat? n; pure (.num p n)
  | some c, args =>
    if c.isStr && (c.getPrefix == ``Lean.Name) && (c.getString!.startsWith "mkStr") && args.size > 0 then
      args.foldlM (init := Name.anonymous) fun acc a => do pure (.str acc (← decStr? a))
    else none
  | _, _ => none
where
  decStr? (e : Expr) : Option String :=
    match e.consumeMData with
    | .lit (.strVal s) => some s
    | _ => none
  decNat? (e : Expr) : Option Nat :=
    match e.consumeMData with
    | .lit (.natVal n) => some n
    | e => match e.getAppFn.constName?, e.getAppArgs with
      | some ``OfNat.ofNat, #[_, n, _] => decNat? n
      | some ``instOfNatNat, #[n] => decNat? n
      | _, _ => none
def decStr? (e : Expr) : Option String := decName?.decStr? e
def decNat? (e : Expr) : Option Nat := decName?.decNat? e
def decBool? (e : Expr) : Option Bool :=
  match e.consumeMData.constName? with
  | some ``Bool.true => some true | some ``Bool.false => some false | _ => none
def q (s : String) : String := "\"" ++ (s.foldl (init := "") fun acc c =>
    if c == '"' then acc ++ "\\\"" else if c == '\\' then acc ++ "\\\\" else if c == '\n' then acc ++ "\\n" else acc.push c) ++ "\""
partial def descr (e : Expr) : MetaM String := do
  let e := e.consumeMData
  let args := e.getAppArgs
  let bad : MetaM String := do return "?{" ++ (toString (← ppExpr e)).replace "\n" " " ++ "}"
  match e.getAppFn with
  | .const c _ =>
    if args.isEmpty then return "@" ++ toString c
    match c, args with
    | ``ParserDescr.const, #[n] => match decName? n with | some n => return toString n | none => bad
    | ``ParserDescr.unary, #[n, p] => match decName? n with | some n => return s!"{n}({← descr p})" | none => bad
    | ``ParserDescr.binary, #[n, p1, p2] => match decName? n with
      | some `andthen => return s!"{← descr p1} {← descr p2}"
      | some `orelse => return s!"({← descr p1} <|> {← descr p2})"
      | some n => return s!"{n}({← descr p1}, {← descr p2})"
      | none => bad
    | ``ParserDescr.node, #[k, p, b] => match decName? k, decNat? p with
      | some k, some p => return s!"node({k}, {p}, {← descr b})" | _, _ => bad
    | ``ParserDescr.trailingNode, #[k, p, lp, b] => match decName? k, decNat? p, decNat? lp with
      | some k, some p, some lp => return s!"trailingNode({k}, {p}, {lp}, {← descr b})" | _, _, _ => bad
    | ``ParserDescr.symbol, #[s] => match decStr? s with | some s => return q s | none => bad
    | ``ParserDescr.nonReservedSymbol, #[s, b] => match decStr? s, decBool? b with
      | some s, some false => return "&" ++ q s | some s, some true => return "&!" ++ q s | _, _ => bad
    | ``ParserDescr.unicodeSymbol, #[a, b, pp] => match decStr? a, decStr? b, decBool? pp with
      | some a, some b, some pp => return s!"unicode({q a}, {q b}{if pp then ", preserveForPP" else ""})" | _, _, _ => bad
    | ``ParserDescr.cat, #[c, p] => match decName? c, decNat? p with | some c, some p => return s!"{c}:{p}" | _, _ => bad
    | ``ParserDescr.parser, #[n] => match decName? n with | some n => return s!"parser({n})" | none => bad
    | ``ParserDescr.nodeWithAntiquot, #[s, k, b] => match decStr? s, decName? k with
      | some s, some k => return s!"nodeWithAntiquot({q s}, {k}, {← descr b})" | _, _ => bad
    | ``ParserDescr.sepBy, #[p, s, ps, t] => match decStr? s, decBool? t with
      | some s, some t => return s!"sepBy({← descr p}, {q s}, {← descr ps}{if t then ", allowTrailingSep" else ""})" | _, _ => bad
    | ``ParserDescr.sepBy1, #[p, s, ps, t] => match decStr? s, decBool? t with
      | some s, some t => return s!"sepBy1({← descr p}, {q s}, {← descr ps}{if t then ", allowTrailingSep" else ""})" | _, _ => bad
    | _, _ => bad
  | _ => bad

partial def canonGo (acc : String) : Syntax → String
  | .missing => acc ++ "<missing>"
  | .atom _ v => acc ++ q v
  | .ident _ raw v _ => acc ++ (let s := raw.toString; if s.isEmpty then toString v else s)
  | .node _ k args =>
    if k == nullKind then Id.run do
      let mut a := acc.push '['
      let mut first := true
      for c in args do
        if !first then a := a.push ' '
        first := false
        a := canonGo a c
      a.push ']'
    else Id.run do
      let mut a := acc ++ "(" ++ toString k
      for c in args do a := canonGo (a.push ' ') c
      a.push ')'

def regs (env : Environment) (n : Name) : String := Id.run do
  -- registrations visible in the current parser state (leading/trailing tables of every category)
  let mut out := #[]
  for (c, cat) in (Lean.Parser.parserExtension.getState env).categories.toList do
    if cat.kinds.contains n then out := out.push s!"{c}"
  return ",".intercalate out.toList

syntax (name := w7descr) "#w7descr " ident : command
syntax (name := w7descrs) "#w7descrs " str : command
syntax (name := w7parse) "#w7parse " ident str : command
syntax (name := w7tok) "#w7tok " str : command

def printDescr (n : Name) : CommandElabM Unit := do
  let env ← getEnv
  match env.find? n with
  | none => logInfo m!"DESCR {n}: <not found>"
  | some ci =>
    let d ← liftTermElabM <| match ci.value? (allowOpaque := true) with
      | some v => descr v
      | none => pure "<no value>"
    logInfo m!"DESCR {n} : {ci.type} = {d}   [kind registered in: {regs env n}]"

@[command_elab w7descr] def elabDescr : CommandElab := fun stx => do
  printDescr stx[1].getId

@[command_elab w7descrs] def elabDescrs : CommandElab := fun stx => do
  let sub := stx[1].isStrLit?.getD ""
  let env ← getEnv
  let mut ns := #[]
  for (n, ci) in env.constants.map₂.toList do
    if (ci.type.isConstOf ``ParserDescr || ci.type.isConstOf ``TrailingParserDescr) && (toString n).contains sub then
      ns := ns.push n
  for n in ns.qsort (fun a b => a.toString < b.toString) do printDescr n

@[command_elab w7parse] def elabParse : CommandElab := fun stx => do
  let cat := stx[1].getId
  let input := stx[2].isStrLit?.getD ""
  let env ← getEnv
  match Lean.Parser.runParserCategory env cat input with
  | .ok s => logInfo m!"PARSE {cat} {repr input} => {canonGo "" s}"
  | .error e => logInfo m!"PARSE {cat} {repr input} => ERROR {e}"

@[command_elab w7tok] def elabTok : CommandElab := fun stx => do
  let t := stx[1].isStrLit?.getD ""
  let env ← getEnv
  let tt := Lean.Parser.getTokenTable env
  logInfo m!"TOKEN {repr t}: {if (tt.find? t).isSome then "yes" else "no"}"
end W7
set_option linter.unusedVariables false
open Lean Elab Term
namespace T3
-- first atom of a non-default-behavior category (tactic: both) is non-reserved; only when `first`
syntax "myfooA" term : tactic
syntax atomic("myfooB") term : tactic
syntax ("myfooC" <|> "myfooD") term : tactic
syntax (name := tq) "myfooE" "myfooF" term : tactic
syntax &"myfooG" term : tactic
syntax "(" "myfooH" ")" : tactic
-- syntax abbreviation: no tokens until used by a registered syntax; nodeWithAntiquot, namespace-qualified kind
syntax abbrZ := "zzq1" term
end T3
#w7tok "myfooA"
#w7tok "myfooB"
#w7tok "myfooC"
#w7tok "myfooD"
#w7tok "myfooE"
#w7tok "myfooF"
#w7tok "myfooG"
#w7tok "myfooH"
#w7tok "zzq1"
-- unknown outside its namespace:
syntax "useAbbr1" abbrZ : term
open T3 in
syntax "useAbbr2" abbrZ : term
#w7tok "zzq1"
#w7descrs "useAbbr"
#w7descr T3.abbrZ
#w7parse term "useAbbr2 zzq1 5"
-- declare_syntax_cat with behaviors
declare_syntax_cat w7catD
declare_syntax_cat w7catS (behavior := symbol)
declare_syntax_cat w7catB (behavior := both)
syntax "kwD" : w7catD
syntax "kwS" : w7catS
syntax "kwB" : w7catB
syntax "kwB2" ident : w7catB
syntax ident : w7catD
syntax w7catD "+" w7catD : w7catD
syntax "[cat|" w7catS "]" : term
syntax "[catB|" w7catB "]" : term
#w7tok "kwD"
#w7tok "kwS"
#w7tok "kwB"
#w7descrs "w7cat"
#w7parse w7catS "kwS"
#w7parse w7catB "kwB"
#w7parse w7catB "kwB2 x"
#w7parse w7catD "a + b + c"
#w7parse term "`(w7catD| a)"
-- membership associativity in core (w6 lexical-rules rule 10 claim)
#w7parse term "a ∈ b ∈ c"
#w7parse term "a ∉ b ∈ c"
#w7parse term "a = b = c"
-- elab, elab <= expectedType
elab "myelab1" x:term : term => do elabTerm x none
elab "myelab2" x:term : term <= ty => do elabTerm x ty
elab (name := myelab3) "myelab3" : tactic => pure ()
#w7descrs "myelab"
#w7descrs "termMyelab"
-- custom binder predicate
binder_predicate x " ≺≺ " y:term => `($x < $y)
binder_predicate x " ≻≻ " => `($x > 0)
#w7descrs "binderPred"
#w7parse term "∀ x ≺≺ 3, x = x"
#w7parse term "∃ x ≻≻, x = x"
#w7parse term "∃ _ ∈ s, True"
-- priorities: higher priority removes the choice
syntax (priority := high) "dupP" term : term
syntax "dupP" term : term
#w7parse term "dupP 1"
syntax "dupQ" term : term
syntax "dupQ" term:max : term
#w7parse term "dupQ 1 2"
