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
-- syntaxAbbrev: tokens are not added until a parser using it is registered
#syn syntax abbrA := "@ab1" num
#syn syntax "@ab2" abbrA : term
#eval runCat `term ["@ab2 @ab1 3"]
-- macro vs syntax: `,*` is macro-expanded by expandMacroArg before naming
#syn syntax "@mc1" term,* : term
#syn macro "@mc2" term,* : term => `(1)
#syn macro "@mc3" xs:term,* : term => `(1)
#syn macro "@mc4" xs:term* : term => `(1)
#syn macro "@mc5" !"@zz" term : term => `(1)
-- notFollowedBy is registered with the default alias info (stackSz 1): effect on auto-grouping
#syn syntax "@nf1" many(!"@zz" num) : term
#syn syntax "@nf2" many(noWs num) : term
#syn syntax "@nf3" optional(!"@zz" num) : term
#print «term@nf1@zz_»
#print «term@nf2__»
#eval runCat `term ["@nf1 1 2", "@nf2 1", "@nf3 1", "@mc2 1, 2", "@mc4 1 2"]
-- patternIgnore, many1Indent, manyIndent, sepByIndentSemicolon, ppGroup/ppIndent etc.
#syn syntax "@pi" patternIgnore("@pa" <|> "@pb") num : term
#syn syntax "@mi" many1Indent(num) : term
#syn syntax "@mj" manyIndent(num ident) : term
#syn syntax "@sj" sepByIndentSemicolon(num) : term
#syn syntax "@sk" sepBy1IndentSemicolon(num) : term
#syn syntax "@pp" ppGroup(ppIndent(num ppSpace num) ppLine) ppHardSpace ppDedent(num) ppRealGroup(num) ppRealFill(num) ppAllowUngrouped ppDedentIfGrouped(num) ppHardLineUnlessUngrouped : term
#eval runCat `term ["@pi @pa 1", "@pi @pb 1", "@mi 1 2\n 3", "@mi 1\n2", "@mj 1 aa 2 bb", "@sj 1; 2\n    3", "@sj", "@sj 1; 2;", "@sk 1 2", "@sj 1\n 2", "@pp 1 2 3 4 5 6"]
-- recover (binary alias)
#syn syntax "@rc" recover(num, ident) : term
#eval runCat `term ["@rc 1", "@rc aa"]
-- choice node child order vs declaration order (three equal parsers)
syntax "@ch" num : term
syntax "@ch" num : term
syntax "@ch" num : term
#eval runCat `term ["@ch 1"]
-- atom that is a prefix of another token / identifier-like atom shadowing
syntax "@sh" "ab" : term
#eval runCat `term ["@sh ab", "@sh abc", "ab", "abc"]
