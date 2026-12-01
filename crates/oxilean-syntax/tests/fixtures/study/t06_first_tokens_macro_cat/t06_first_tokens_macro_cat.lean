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
-- first-token computation (FirstTokens of the compiled parser) for various first items
#syn syntax num "@f1" : term
#syn syntax str "@f2" : term
#syn syntax ident "@f3" : term
#syn syntax ("@f4a")? "@f4" : term
#syn syntax ("@f5a")? : term
#syn syntax many("@f6a") "@f6" : term
#syn syntax sepBy1("@f7a", ",") "@f7" : term
#syn syntax sepBy("@f8a", ",") "@f8" : term
#syn syntax colGt "@f9" : term
#syn syntax ppSpace "@f10" : term
#syn syntax noWs "@f11" : term
#syn syntax !"@x" "@f12" : term
#syn syntax lookahead("@f13") "@f13" : term
#syn syntax atomic("@f14" num) : term
#syn syntax ("@f15a" <|> "@f15b") num : term
#syn syntax ("@f16a" <|> ident) num : term
#syn syntax group("@f17") : term
#syn syntax withPosition("@f18") : term
#syn syntax binderPred "@f19" : term
#syn syntax hygieneInfo "@f20" : term
#syn syntax interpolatedStr(term) "@f21" : term
#syn syntax scientific "@f22" : term
#syn syntax "@f23" : term
-- macro / elab / notation / binder_predicate: generated syntax (auto-group of unnamed items)
#syn macro "@g1" term : term => `(1)
#syn macro "@g2" x:term : term => `(1)
#syn macro "@g3" noWs term:max : term => `(1)
#syn macro "@g4" (term)? : term => `(1)
#syn macro "@g5" x:(term)? : term => `(1)
#syn macro "@g6" "@g6b" : term => `(1)
#syn notation "@g7" x " @g7b " y => (x, y)
#syn notation:65 x " @g8 " y:66 => (x, y)
#syn infixl:65 " @g9 " => Nat.add
#syn prefix:max "@g10" => Nat.succ
#syn binder_predicate x " @g11 " y:term => `($x > $y)
#print «term@g1_»
#print «term@g2_»
#print «term@g3__»
#print «term@g4_»
#print «term@g5_»
#print «term_@g8_»
#print «term_@g9_»
#print «binderPred@g11_»
#eval runCat `term ["@g1 1", "@g2 1", "@g3 1", "@g4", "@g4 1", "@g5 1", "1 @g9 2 @g9 3", "@g10 1", "∀ x @g11 1, x = x"]
-- declare_syntax_cat
#syn declare_syntax_cat mycat
#syn declare_syntax_cat mycat2 (behavior := both)
#syn syntax "@h1" mycat : term
#syn syntax num : mycat
#syn syntax "kwm" : mycat2
#syn syntax ident : mycat2
#eval runCat `term ["@h1 5", "`(mycat| 5)", "`(mycat2| kwm)"]
#eval runCat `mycat ["5", "$x", "kwm"]
#eval runCat `mycat2 ["kwm", "abc"]
#eval runCat `nosuchcat ["5"]
#eval do
  let st := Parser.parserExtension.getState (← getEnv)
  for c in [`term, `mycat, `mycat2, `tactic, `binderPred] do
    if let some cat := st.categories.find? c then
      logInfo m!"CAT {c} behavior={repr cat.behavior} leadingParsers={cat.tables.leadingParsers.length} trailingParsers={cat.tables.trailingParsers.length} leadingKeys={cat.tables.leadingTable.size} trailingKeys={cat.tables.trailingTable.size}"
