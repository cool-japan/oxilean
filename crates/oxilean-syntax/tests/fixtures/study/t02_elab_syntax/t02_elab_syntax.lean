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
-- Kind naming, default precedence, leading/trailing, tokens, first tokens
#syn syntax "foo1" : term
#syn syntax " foo2 " term : term
#syn syntax "[[" term,* "]]" : term
#syn syntax "∑∑ " ident ", " term : term
#syn syntax "a b" : term
#syn syntax "αβ" term : term
#syn syntax "éx" term : term
#syn syntax "x y z" term : term
#syn syntax &"kwA" term : term
#syn syntax "kwB" &"kwC" term : term
#syn syntax unicode(" ≤≤ ", " <=< ") term : term
#syn syntax term " +++ " term : term
#syn syntax term " +++ " term : term
#syn syntax:65 term:66 " ### " term:65 : term
#syn syntax (term " %%% ") term : term
#syn syntax term:max "!!!" : term
#syn syntax ident " ~~> " term : term
#syn syntax "(<" term ">)" : term
#syn syntax "(<<" term : term
#syn syntax ppSpace "(<<<" term ">>>)" : term
#syn syntax "@@@" (term)? : term
#syn syntax "@@1" many(term:max) : term
#syn syntax "@@2" sepBy(term, ";") : term
#syn syntax "@@3" sepBy(term, "; ", "; ", allowTrailingSep) : term
#syn syntax "@@4" ("a1" <|> "b1") : term
#syn syntax "@@5" (&"a2" <|> "b2" <|> term) : term
#syn syntax "@@6" !"x6" term : term
#syn syntax "@@7" noWs term : term
#syn syntax "@@8" num str ident : term
#syn syntax "@@9" withPosition("q" colGt term) : term
#syn syntax (name := myName) "@@10" : term
#syn syntax (priority := low) "@@11" : term
#syn syntax "@@12" term:max "x" : tactic
#syn syntax "@@13" : command
#syn syntax "``" : term
#syn syntax "'q" : term
#syn syntax "''q" : term
#syn syntax "1x" : term
#syn syntax "@@14" : nosuchcat
#syn syntax "@@15" nosuchparser : term
#syn syntax "@@16" many (term) : term
#syn syntax "@@17" sepBy(term, ",", allowTrailingSep) : term
#syn syntax term : term
#syn syntax "@@18" ident? : term
#syn syntax "@@19" group("u" "v") : term
#syn syntax "@@20" atomic("u" "v") "w" : term
#syn syntax "@@21" lookahead("z") term : term
#syn syntax "@@22" "{" : term
#syn syntax "@@23" "∑'" : term
#syn syntax "@@24" &"plain" : term
#syn syntax "@@25" ("(" term ")")* : term
#syn syntax "@@26" ident:max : term
#syn syntax "@@27" ws term : term
#syn syntax "@@28" (num <|> ident) : term
#syn syntax "@@29" "a29" <|> "b29" : term
#syn syntax "@@30" notFollowedBy("z30") term : term
#syn syntax "@@31" interpolatedStr(term) : term
#syn local syntax "@@32" : term
#syn scoped syntax "@@33" : term
namespace NSX
#syn syntax "@@34" : term
#syn syntax "@@1" many(term:max) : term
end NSX
#syn syntax "@@1" many(term:max) : term
#syn syntax ident:max "!!" : term
#syn syntax "@@35" "+" term : term
#syn syntax term:max "@@36" : term
