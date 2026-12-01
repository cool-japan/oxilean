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
-- t12: token/identifier ties, invalid atoms, default precedence of atom-like syntax.
-- Sources: isToken / mkIdResult / identFnAux (Basic.lean:934-1010), isValidAtom / processAtom
-- (Elab/Syntax.lean, just above processAtom), isAtomLikeSyntax (Elab/Syntax.lean, after mkNameFromParserSyntax).
-- PREDICTIONS (written before the run):
--  P1 before `"ab"` is a token: ab, ab₁, ab!, ab?, ab.c, ab' are all identifiers.
--  P2 after `syntax "ab" : term`: `ab` -> (termAb "ab"); ab₁ ab! ab? ab.c ab' «ab» stay identifiers
--     (identifier read from the same position is longer in bytes, or no token matches «);
--     `ab+c` -> ab is the token, then + c.
--  P3 token "f!" vs input: `f!` -> token (tie, token wins); `f!x` -> identifier f!x; `f! x` -> token then x.
--  P4 token "q.r" (dotted, identifier-like): `q.r` -> token; `q.rs` and `q.r.s` -> identifiers.
--  P5 invalid atoms give ELABERROR "invalid atom": "", "a b", "1x", "'a", "«x", "`x", "\"x"; valid: "''x", "`(", " @sp " (trimmed).
--  P6 default precedence: "@pa" ("x1" <|> "y1") -> 1022 (orelse is not looked through);
--     "@pc" ("x2" "y2") -> 1024 (paren looked through); "@pd" "x3"? -> 1022; "@pe" &"kw9" "@pe2" -> 1024
--     (only the LAST must be an atom... no: first is "@pe", last "@pe2", both atoms -> 1024).
--  P7 literals/holes: x.1 -> (proj x "." (fieldIdx "1")), _ -> hole, ?_ / ?x -> syntheticHole.
#eval runCat `term ["ab", "ab₁", "ab!", "ab?", "ab.c", "ab'", "f!", "f!x", "q.r", "q.rs"]
#syn syntax "ab" : term
#eval runCat `term ["ab", "ab₁", "ab!", "ab?", "ab.c", "ab'", "«ab»", "ab+c", "ab.1"]
#syn syntax "f!" : term
#eval runCat `term ["f!", "f!x", "f! x", "f!.y"]
#syn syntax "q.r" : term
#eval runCat `term ["q.r", "q.rs", "q.r.s", "q .r"]
#syn syntax "" : term
#syn syntax "a b" : term
#syn syntax "1x" : term
#syn syntax "'a" : term
#syn syntax "«x" : term
#syn syntax "`x" : term
#syn syntax "\"x" : term
#syn syntax "''x" : term
#syn syntax "`(" : term
#syn syntax " @sp " : term
#syn syntax "@pa" ("x1" <|> "y1") : term
#syn syntax "@pc" ("x2" "y2") : term
#syn syntax "@pd" "x3"? : term
#syn syntax "@pe" &"kw9" "@pe2" : term
#syn syntax "@pf" "@pf2" &"kw8" : term
#print «term@paX1»
#print «term@pcX2Y2»
#print «term@pdX3»
#print «term@peKw9@pe2»
#print «term@pf@pf2Kw8»
#eval runCat `term ["x.1", "_", "?_", "?x", "x.1.2", "x.0"]
