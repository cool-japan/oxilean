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
-- generated ParserDescr values: default precedence, trailing lhsPrec, alias compilation
#eval do let t := tokSet (← getEnv); logInfo m!"before: has ;* {t.contains ";*"} has @#* {t.contains "@#*"} has <~< {t.contains "<~<"} has a1* {t.contains "a1*"}"
#syn syntax "(<" term ">)" : term
#syn syntax ppSpace "(<<<" term ">>>)" : term
#syn syntax &"kwA" term : term
#syn syntax "kwZ" &"kwY" : term
#syn syntax unicode("⊏⊏", "<~<") : term
#syn syntax "[|" unicode("⊐⊐", "~>>") : term
#syn syntax term:max "!!!" : term
#syn syntax:60 term:61 "!!?" : term
#syn syntax:60 (term:61 "!?!") : term
#syn syntax term "?!?" : term
#syn syntax "@#1" sepBy(term, "@#") : term
#syn syntax "@#2" many("a1" term) : term
#syn syntax "@#3" optional("a1" term) : term
#syn syntax "@#4" ("a1" term)? : term
#syn syntax "@#5" sepBy1("a1" term, ",") : term
#syn syntax "@#6" ("a1" <|> term:max term:max) : term
#syn syntax "@#7" (noWs)? term : term
#syn syntax "@#8" many(noWs) : term
#print «term(<_>)»
#print «term_(<<<_>>>)»
#print termKwA_
#print termKwZKwY
#print «term⊏⊏»
#print «term[|⊐⊐»
#print term_!!!
#print «term_!!?»
#print «term_!?!»
#print «term_?!?»
#print «term@#1_@#»
#print «term@#2A1_»
#print «term@#3A1_»
#print «term@#4A1_»
#print «term@#5A1_,»
#print «term@#6A1__»
#print «term@#7__»
#print «term@#8_»
