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
-- t15 (agent 3): trailing choice order, left recursion through parens / inside aliases, forbidden non-token,
-- first-atom nonReserved rule in a `both` category, no-candidate failure inside <|>.
-- PREDICTIONS (written before the run):
--  S1 trailing candidates = trailingTable[tok] ++ trailingParsers (Basic.lean:1976): with an OLDER unindexed
--     trailing `term:65 colGt "@tr"` and a NEWER indexed `term:65 "@tr"`, `1 @tr` gives
--     (choice («term_@tr» ...) («term__@tr» ...)) : indexed one first (opposite of the leading case, t14).
--  S2 `syntax ("@lp0" <- no) ...`: left recursion is detected through a parenthesised first item:
--     `syntax (w7r "@lp1") "@lp2" : w7r` is TRAILING (decl leading=false).
--  S3 `syntax atomic(w7r "@at") : w7r` elaborates (withNestedParser sets first:=false, so neither checkLeftRec nor
--     processParserCategory complains) and gives a LEADING parser with first tokens unknown.
--  S4 `syntax w7r : w7r` -> error "invalid atomic left recursive syntax".
--  S5 withForbidden of a text that is NOT a token has no effect on identifiers: `@fq f zzq` parses zzq as an app
--     argument; after `syntax "zzq" : term` it is a token and the term stops before it.
--  S6 tactic (behavior both): `syntax "w7tacA" num : tactic` adds no token (first atom nonReserved);
--     `syntax ppSpace "w7tacB" num : tactic` adds token w7tacB (first item is ppSpace, so the atom is not first).
--  S7 no-candidate failure is non-consuming even inside <|> in the middle of a sequence:
--     "@nc" (w7r <|> ident) on `@nc zz` OK (ident branch) -- also when w7r has no parser starting with ident.
declare_syntax_cat w7r
syntax "@k" : w7r
#syn syntax:65 term:65 colGt "@tr" : term
#syn syntax:65 term:65 "@tr" : term
#eval runCat `term ["1 @tr", "1 @tr @tr"]
#syn syntax (w7r "@lp1") "@lp2" : w7r
#eval runCat `w7r ["@k @lp1 @lp2"]
#syn syntax atomic(w7r "@at") : w7r
#syn syntax w7r : w7r
meta def w7fq : Lean.Parser.Parser := Lean.Parser.withForbidden "zzq" Lean.Parser.termParser
#syn syntax "@fq" w7fq : term
#eval runCat `term ["@fq f zzq", "@fq f yy"]
#syn syntax "zzq" : term
#eval runCat `term ["@fq f zzq", "zzq"]
#syn syntax "w7tacA" num : tactic
#syn syntax ppSpace "w7tacB" num : tactic
#syn syntax "@nc" (w7r <|> ident) : term
