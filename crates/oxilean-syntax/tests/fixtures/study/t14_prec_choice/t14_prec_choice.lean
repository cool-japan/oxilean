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
-- t14: default precedence through <|>, checkPrec inside longestMatch, choice child order with unindexed parsers.
-- PREDICTIONS (written before the run):
--  R0 "@pa" ("x1" <|> "y1") -> ParserDescr.node ... 1022 (isAtomLikeSyntax does not look through orelse).
--  R1 syntax:10 "@lq" num  and  syntax:max "@lq" num "%%" : `f @lq 1 %%` OK via the max one (the prec-10 candidate fails
--     at the start position and loses); `f @lq 1` FAIL.
--  R2 choice child order = candidate list order: leading candidates are leadingParsers (unindexed) ++ indexed, each list
--     newest first. With an OLDER unindexed `colGt "@co"` and a NEWER indexed `"@co"`, `@co` gives
--     (choice («term_@co» ...) («term@co» ...)) : the older one first.
--  R3 two indexed parsers on the same token, declared A then B: (choice B A) (newest first).
#syn syntax "@pa" ("x1" <|> "y1") : term
#print «term@paX1Y1»
#syn syntax:10 "@lq" num : term
#syn syntax:max "@lq" num "%%" : term
#eval runCat `term ["f @lq 1 %%", "f @lq 1", "@lq 1"]
#syn syntax colGt "@co" : term
#syn syntax "@co" : term
#eval runCat `term ["@co"]
#syn syntax (name := w7A) "@cA" : term
#syn syntax (name := w7B) "@cA" : term
#eval runCat `term ["@cA"]
