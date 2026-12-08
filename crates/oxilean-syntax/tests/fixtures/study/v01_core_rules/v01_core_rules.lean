import Lean
open Lean Elab Command Parser

/-- canonical bracket form, same conventions and escaping as the gold dump (no elision) -/
def quoteAtomW7 (acc : String) (s : String) : String := Id.run do
  let mut a := acc.push '"'
  for c in s.toList do
    if c == '\\' then a := a ++ "\\\\"
    else if c == '"' then a := a ++ "\\\""
    else a := a.push c
  a.push '"'

partial def canonW7 (acc : String) : Syntax → String
  | .missing => acc ++ "<missing>"
  | .atom _ v => quoteAtomW7 acc v
  | .ident _ raw v _ => acc ++ (if raw.toString.isEmpty then toString v else raw.toString)
  | .node _ k args =>
    if k == nullKind then
      Id.run do
        let mut a := acc.push '['
        let mut first := true
        for c in args do
          if !first then a := a.push ' '
          first := false
          a := canonW7 a c
        a.push ']'
    else
      Id.run do
        let mut a := acc ++ "(" ++ toString k
        for c in args do
          a := canonW7 (a.push ' ') c
        a.push ')'

def runCat (cat : Name) (inputs : List String) : CommandElabM Unit := do
  let env ← getEnv
  for inp in inputs do
    match Parser.runParserCategory env cat inp with
    | .ok stx => logInfo m!"OK   {cat} «{inp}» => {canonW7 "" stx}"
    | .error e => logInfo m!"FAIL {cat} «{inp}» => {e}"

def tokSet (env : Environment) : Array String :=
  ((Parser.getTokenTable env).findPrefix "").qsort (· < ·)
def kindSet (env : Environment) : Array Name :=
  (Parser.getSyntaxNodeKinds env).toArray.qsort (fun a b => a.toString < b.toString)

/-- `#syn cmd` elaborates cmd and reports: new node kinds, new tokens, and for every new
    parser declaration its type (leading/trailing), its ParserDescr and its firstTokens. -/
elab "#syn " c:command : command => do
  let env0 ← getEnv
  let t0 := tokSet env0
  let k0 := kindSet env0
  try
    elabCommand c
  catch e =>
    logInfo m!"ELABERROR {← e.toMessageData.toString}"
    return
  let env1 ← getEnv
  let t1 := (tokSet env1).filter (!t0.contains ·)
  let k1 := (kindSet env1).filter (!k0.contains ·)
  let mut out := s!"SYN {c.raw.reprint.getD "?"}".trimAsciiEnd.copy ++ "\n  kinds+ " ++ toString (k1.toList) ++ "\n  tokens+ " ++ toString t1.toList
  let st := Parser.parserExtension.getState env1
  for k in k1 do
    if let some ci := env1.find? k then
      let ty := toString ci.type
      let fts := match Parser.mkParserOfConstantCore env1 {} st.aliases st.categories k with
        | .ok (lead, p) => s!"leading={lead} first={p.info.firstTokens}"
        | .error e => s!"ERR {e}"
      out := out ++ s!"\n  decl {k} : {ty} {fts}"
  logInfo out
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
/- w7-verify v01: rule checks against real Lean, core only. Every atom is unique (prefix @v / v...).
   Output lines: SYN (kinds+, tokens+, decl type, leading?, first tokens), OK/FAIL (runCat), DESCR. -/

-- ===== R01 E1 maximal munch: token longer than identifier
#syn syntax "vk+" : term
#eval runCat `term ["vk+", "vk +1", "vk.1", "vk"]

-- ===== R02/R03 E2/C4 first-atom rule in tactic (parens / ppSpace / atomic / &)
#syn syntax ("vt1a" num) : tactic
#syn syntax ppSpace "vt2a" num : tactic
#syn syntax (ppSpace "vt3a") : tactic
#syn syntax atomic("vt4a") num : tactic
#syn syntax &"vt5a" "vt5b" : tactic
#syn syntax ("vt6a" "vt6b") num : tactic

-- ===== R04 C5 vs E26: left recursion through parentheses
#syn syntax (term " @vb") " @vc" : term
#syn syntax ((term " @ve")) " @vf" : term
#eval runCat `term ["1 @vb @vc", "1 @ve @vf", "f 1 @vb @vc"]
#syn syntax (term) " @vd" : term
#syn syntax "@vg" (term " @vh") : term

-- ===== R05 E23 first tokens of zero-width checks
#syn syntax colGe "@vk1" : term
#syn syntax colGt "@vk2" : term
#syn syntax colEq "@vk3" : term
#syn syntax lineEq "@vk4" : term
#syn syntax ws "@vk5" : term
#syn syntax noWs "@vk6" : term
#syn syntax linebreak "@vk7" : term
#syn syntax ppSpace "@vk8" : term
#syn syntax many("@vk9") "@vk9b" : term
#syn syntax many1("@vka") "@vkab" : term
#syn syntax sepBy1("@vkb", ",") "@vkbb" : term
#syn syntax ("@vkc")? "@vkcb" : term
#syn syntax !"@vkdz" "@vkd" : term
#syn syntax lookahead("@vke") "@vke" : term

-- ===== R06 E26/C6 default precedence
#syn syntax "@vp1" ppSpace : term
#syn syntax "@vp2" ("@vp2b") : term
#syn syntax ("@vp3" num "@vp3b") : term
#syn syntax "@vp4" num* "@vp4b" : term
#syn syntax "@vp5" "@vp5b"? : term
#syn syntax "@vp6" ("@vp6b" <|> "@vp6c") : term
#syn syntax unicode("⊕v⊕", "@vp7") "@vp7b" : term

-- ===== R07 C12/E28 macro argument rewriting
#syn macro "@vm1" colGt num : term => `(0)
#syn macro "@vm2" ident,+ : term => `(0)
#syn macro "@vm3" (num "@vm3b") : term => `(0)
#syn macro "@vm4" x:(num "@vm4b") : term => `(0)
#syn macro "@vm5" ppSpace num : term => `(0)
#syn macro "@vm6" "@vm6b" : term => `(0)
#syn macro "@vm7" noWs "@vm7b" : term => `(0)
#syn macro "@vm8" unicode("⊗v", "@vm8u") : term => `(0)
#eval runCat `term ["@vm1 1", "@vm2 a, b", "@vm3 1 @vm3b", "@vm4 1 @vm4b", "@vm5 1", "@vm7@vm7b", "@vm8 ⊗v", "@vm8 @vm8u"]

-- ===== R08/R09/R10 E9 orelse: token.x wrapper (untrimmed kind), consumption, atomic, &-atom
#syn syntax "@vo" (" @vo1" <|> &"vo2") : term
#syn syntax "@vo3" (("(" num ")") <|> ("(" ident ")")) : term
#syn syntax "@vo4" (atomic("(" num ")") <|> ("(" ident ")")) : term
#eval runCat `term ["@vo @vo1", "@vo vo2", "@vo3 ( 1 )", "@vo3 ( x )", "@vo4 ( x )", "@vo4 ( 1 )"]

-- ===== R11 E11 lookahead failure keeps consumption
#syn syntax "@vla" ((lookahead("@vx1" "@vx2") "@vx1" "@vx2") <|> ("@vx1" "@vx3")) : term
#eval runCat `term ["@vla @vx1 @vx2", "@vla @vx1 @vx3"]

-- ===== R13 E13 many: consuming failure inside iteration
#syn syntax "@vmn" many("@va1" num) "@va1" "@va2" : term
#eval runCat `term ["@vmn @va1 1 @va1 2 @va1 @va2", "@vmn @va1 @va2"]

-- ===== R15 E14 optional flat
#syn syntax "@vop" ("@vop1" num)? : term
#eval runCat `term ["@vop @vop1 1", "@vop"]

-- ===== R16/R17/R18/R19 E15 sepBy
#syn syntax "@vsb" sepBy(num, "@vs1", ("@vs1" "@vs2")) "@vs1" "@vs3" : term
#syn syntax "@vst" sepBy(num, ",", ",", allowTrailingSep) "@vste" : term
#syn syntax "@vsu" sepBy(num, ",") "@vsue" : term
#syn syntax "@vsc" (sepBy1(num, ","))? "@vsce" : term
#syn syntax "@vsd" sepBy(num, "@vq") : term
#syn syntax "@vsg" sepBy(num "@vsg2", ",") : term
#eval runCat `term ["@vsb 1 @vs1 @vs2 2 @vs1 @vs3", "@vst 1, 2, @vste", "@vst @vste", "@vsu 1, 2, @vsue", "@vsc @vsce", "@vsc 1, 2 @vsce", "@vsd 1 @vq 2", "@vsg 1 @vsg2, 2 @vsg2"]

-- ===== R20 E17 sepByIndent leaves [] for a newline separator
#syn syntax "@vsi" sepByIndent(num, "; ") : term
#eval runCat `term ["@vsi 1; 2\n     3", "@vsi 1 2", "@vsi 1\n      3"]

-- ===== R21 E18 ws/noWs/linebreak
#syn syntax "@vlb" (num)? linebreak ident : term
#syn syntax "@vws" (num)? ws ident : term
#syn syntax "@vnw" (num)? noWs ident : term
#eval runCat `term ["@vlb\nzz", "@vlb 1\nzz", "@vws zz", "@vws/-c-/zz", "@vnw zz", "@vnwzz", "@vnw 1zz"]

-- ===== R22 E19 withPosition scope; colGe without saved position
#syn syntax "@vwp" withPosition(num) colGt num : term
#syn syntax "@vwq" withPosition(num colGt num) : term
#syn syntax "@vcg" colGe num : term
#eval runCat `term ["@vwp 1\n2", "@vwq 1\n2", "@vwq 1\n 2", "@vcg\n1"]

-- ===== R24 E20 termBeforeDo / withoutForbidden via brackets
#syn syntax "@vfb" termBeforeDo " do" num : term
#eval runCat `term ["@vfb f x do 1", "@vfb f (x) do 1", "@vfb do do 1"]

-- ===== R25 E21 category item default prec 0
#syn syntax "@vc0" term "@vc0e" : term
#eval runCat `term ["@vc0 1 + 2 @vc0e", "@vc0 $x @vc0e", "@vc0 $x:term @vc0e", "@vc0 $ x @vc0e"]

-- ===== R26 E24 no-candidate failure is non-consuming
declare_syntax_cat vcat
#syn syntax "@vck" : vcat
#syn syntax "@vnc" (vcat <|> num) : term
#syn syntax "@vnd" (vcat)? num : term
#eval runCat `term ["@vnc 3", "@vnc @vck", "@vnd 3", "@vnc x"]

-- ===== R27 E23/E24/E25 candidate order (leading: unindexed first; colGe-first is indexed)
#syn syntax colGt "@vco" : term
#syn syntax "@vco" : term
#syn syntax colGe "@vco" : term
#eval runCat `term ["@vco"]
-- trailing order: indexed first
#syn syntax:65 term:65 colGt " @vtr" : term
#syn syntax:65 term:65 " @vtr" : term
#eval runCat `term ["1 @vtr"]

-- ===== R28-R30 E25 longest match and priority
#syn syntax "@vlm" num : term
#syn syntax "@vlm" num "@vlm2" num : term
#syn syntax (priority := low) "@vpr" num : term
#syn syntax "@vpr" num : term
#syn syntax (priority := high) "@vps" num : term
#syn syntax "@vps" num num : term
#eval runCat `term ["@vlm 1", "@vlm 1 @vlm2 x", "@vlm 1 @vlm2 2", "@vpr 1", "@vps 1", "@vps 1 2"]

-- ===== R31-R33 C23 associativity, C22 infix, C7 suffix + trailing newest-first
#syn notation:60 a:60 " @vas " b:60 => a + b
#syn infix:60 " @vin " => Nat.add
#syn infixl:65 " @vdup " => Nat.add
#syn notation:65 a " @vdup " b => Nat.add a b
#eval runCat `term ["1 @vas 2 @vas 3", "1 @vin 2 @vin 3", "1 @vin 2", "1 @vdup 2"]

-- ===== R34 E27 naming
#syn syntax "@vn1" ppSpace num : term
#syn syntax "@vn2" unicode(" ⊕⊕v ", " +v+ ") : term
#syn syntax "vnx" &"kq" : term
#syn syntax "@vn3" sepBy(num, " ;v ") : term
#syn syntax "@vn4" ("@vn4a" <|> "@vn4b") : term
#syn syntax "@vn5" num,*,? "@vn5e" : term

-- ===== R35 C17 abbreviation: no tokens until used; nodeWithAntiquot kind
#syn syntax vabbr := "@vab" num
#syn syntax "@vabu" vabbr : term
#eval runCat `term ["@vabu @vab 1"]

-- ===== R39/R40 E4 fieldIdx, E40 checkStackTop
#eval runCat `term ["x.10", "x.01", "Nat.succ.{0}", "(Nat.succ).{0}", "x.1.{u}", "f x.{u}", "x@h", "(x)@h"]

-- ===== R41 E37 hygieneInfo in paren
#eval runCat `term ["(1)"]

-- ===== R42/R43 E41/C51/C52 scoped syntax and open forms
namespace VS
def foo := 1
#syn scoped syntax "@vsc1" : term
end VS
#eval runCat `term ["@vsc1", "open VS in @vsc1", "open scoped VS in @vsc1", "open VS hiding foo in @vsc1", "open VS (foo) in @vsc1"]
section
open VS hiding foo
#w7tok "@vsc1"
end
section
open VS (foo)
#w7tok "@vsc1"
end
section
open VS renaming foo → bar
#w7tok "@vsc1"
end
#w7tok "@vsc1"

-- ===== R45 E29 behaviours both / symbol
declare_syntax_cat vcb (behavior := both)
declare_syntax_cat vcs (behavior := symbol)
#syn syntax "vkwb" : vcb
#syn syntax ident : vcb
#syn syntax "vkws" : vcs
#syn syntax ident : vcs
#eval runCat `vcb ["vkwb", "zz"]
#eval runCat `vcs ["vkws", "zz"]

-- ===== R46 E5 leading &"kw" unreachable in term
#syn syntax &"vkwl" num : term
#eval runCat `term ["vkwl 1"]

-- ===== R47 E7 leading checkPrec / lhsPrec
#syn syntax:30 "@vlo" num : term
#eval runCat `term ["@vlo 1", "f @vlo 1", "@vlo 1 + 1", "1 + @vlo 1"]

-- ===== R50 E34 interpolatedStr
#syn syntax "@vis" interpolatedStr(term) : term
#eval runCat `term ["@vis \"a{1}b{x}c\""]

-- ===== R52/R53 E12 notFollowedBy auto-group; E35 ppGroup inside many
#syn syntax "@vnf2" many(!"@vnz" ident) : term
#syn syntax "@vpg" many(ppGroup(num "@vpg2")) : term
#eval runCat `term ["@vnf2 a b", "@vpg 1 @vpg2 2 @vpg2"]

-- ===== R56 C21 notation identifier is always a term parameter
#syn notation "@vnt" ident => 1
#eval runCat `term ["@vnt 1", "@vnt x"]

-- ===== R57 C25 binder_predicate
#syn binder_predicate x " @vbp " y:term => `($x = $y)
#eval runCat `term ["∃ x @vbp 3, True", "∀ x @vbp 3, True", "∃ x y @vbp 3, True"]

-- ===== R58 Pratt: trailing at prec 70 inside + rhs
#syn syntax:70 term:80 " @vtl" : term
#eval runCat `term ["1 + 2 @vtl", "f x @vtl"]

-- ===== R59 C26 core ∃ forms
#eval runCat `term ["∃ x > 0, True", "∃ x y, True", "∃ _ ∈ s, True", "∃ (x : Nat) (y : Nat), True"]

-- ===== R20b E17 sepByIndentSemicolon
#syn syntax "@vsj" sepByIndentSemicolon(num) : term
#eval runCat `term ["@vsj 1; 2\n     3", "@vsj 1 2", "@vsj 1\n      3", "@vsj 1;\n     2", "@vsj 1; 2;"]

-- ===== descriptions (precedences) of everything declared above
#w7descrs "@v"
#w7descrs "Vt"
#w7descrs "vk"
#w7descrs "⊕v"
#w7descrs "Vnx"
#w7descrs "vabbr"
