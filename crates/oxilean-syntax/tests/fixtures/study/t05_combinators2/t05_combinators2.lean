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
-- redo of polluted cases: identifier-like atoms become reserved tokens (so we use non-identifier atoms here)
syntax "m8" many(num ident) : term
syntax "m9" group(num ident) : term
syntax "m10" (num ident) "%%" : term
syntax "s4" sepBy(num ident, ";") : term
syntax "n2" "@at" ident : term
syntax "l1" lookahead("@z") "@z" : term
syntax "l2" !"@z" ident : term
syntax "l3" ((lookahead("@a" "@b") "@a" "@b") <|> ("@a" "@c")) : term
syntax "l4" ((atomic(lookahead("@a" "@b")) "@a" "@b") <|> ("@a" "@c")) : term
syntax "l5" (("@a" "@b") <|> ("@a" "@c")) : term
#eval runCat `term ["m8 1 xx 2 yy", "m9 1 xx", "m10 1 xx %%", "s4 1 xx; 2 yy", "n2 @at xx", "l1 @z", "l1 @y", "l2 @z", "l2 yy",
  "l3 @a @b", "l3 @a @c", "l4 @a @b", "l4 @a @c", "l5 @a @c", "l5 @d"]
-- error merging: both alternatives fail at the same position / at different positions
syntax "e1" (("@p" num) <|> ("@q" str) <|> ident) : term
#eval runCat `term ["e1 @p", "e1 @r", "e1 @q 1"]
-- longest match between leading parsers with the same first token; priority; choice nodes
syntax "lm" num : term
syntax "lm" num num : term
syntax "ln" num : term
syntax "ln" num : term
syntax (priority := high) "lp" num : term
syntax "lp" num : term
syntax (priority := high) "lq" num : term
syntax "lq" num num : term
#eval runCat `term ["lm 1", "lm 1 2", "ln 1", "lp 1", "lq 1", "lq 1 2"]
-- trailing: lhsPrec / precedence checks
syntax:50 term:51 " <<+>> " term:51 : term
syntax:60 term:60 " <<*>> " term:61 : term
syntax term:max " ⁂" : term
#eval runCat `term ["1 <<+>> 2", "1 <<+>> 2 <<+>> 3", "1 <<*>> 2 <<*>> 3", "1 <<+>> 2 <<*>> 3", "f x ⁂", "(f x) ⁂", "x ⁂ ⁂"]
-- antiquotations at quotation depth 0 (runParserCategory starts at depth 0)
#eval runCat `term ["$x", "$x + 1", "f $x", "f $ x", "$x:term", "$x:ident", "$(f 1)", "$_", "$$x", "[$x,*]", "[$xs,*]", "$[x]*", "f $x*", "($x)", "fun $x => 1", "$ x"]
-- forbidden token (built-in termBeforeDo = withForbidden "do" term)
syntax "fb" termBeforeDo "do" num : term
syntax "fc" withoutForbidden(termBeforeDo) : term
#eval runCat `term ["fb f x do 1", "fb (f do) do 1", "fb f (x) do 1", "fb do do 1"]
