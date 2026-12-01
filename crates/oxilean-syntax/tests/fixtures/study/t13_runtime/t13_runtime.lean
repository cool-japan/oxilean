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
-- t13: runtime behaviour that the source does not make certain.
-- PREDICTIONS (written before the run):
--  Q0 «term@paX1Y1» (from t12: "@pa" ("x1" <|> "y1")) has default precedence 1022 (isAtomLikeSyntax does not look through orelse).
--  Q1 leading checkPrec: with syntax:10 "@lo" num: `@lo 1` OK; `f @lo 1` FAIL (argument is term:max, checkPrec 10 fails
--     without consuming, app gets no argument); `f (@lo 1)` OK; `@lo 1 + 2` FAIL (lhsPrec 10 < 65, + not applied);
--     `1 + @lo 2` FAIL (rhs is term:66).
--  Q2 longestMatch: score = end position first. "@lm" num  and  "@lm" num "!" num : `@lm 1` OK (first parser);
--     `@lm 1 ! 2` OK (second); `@lm 1 ! x` FAIL "expected numeral" (the failed candidate got further than the success).
--  Q3 linebreak reads stack.back: "@lb" (num)? linebreak ident fails on "@lb\nzz" (back = empty null node, no trailing
--     info); "@lc" linebreak ident on "@lc\nzz" OK; ws uses pickNonNone: "@ld" (num)? ws ident on "@ld zz" OK.
--  Q4 columns count code points: "@αβγ" withPosition(num many(colGt num)): `@αβγ 1\n      5` OK ([5] in the many; column 6 > 5);
--     `@αβγ 1\n     5` FAIL (column 5 = 5).
--  Q5 saved position = start of the next token: "@cp" withPosition(colGt num): `@cp 1` FAIL.
--  Q6 colGt without saved position always succeeds: "@cg" colGt num on "@cg\n1" OK.
--  Q7 sepBy separator failure is always backtracked even if it consumed:
--     "@sb" sepBy(num, "@s1", ("@s1" "@s2")) ("@s1" "@x")? on `@sb 1 @s1 @x` OK; `@sb 1 @s1 @s2 2` OK;
--     many: "@sm" many("@s1" "@s2") ("@s1" "@x")? on `@sm @s1 @x` FAIL (many fails after consuming).
--  Q8 forbidden token vs warm token cache: "@fw" termBeforeDo on `@fw do 1` FAIL (do is forbidden);
--     "@fz" lookahead("do") termBeforeDo on `@fz do 1` OK if the token cache (keyed by position only, filled by the
--     lookahead outside the forbidden region) bypasses the forbidden check, FAIL otherwise. Source says OK.
--  Q9 `open NS in` inside a term activates scoped syntax of NS (withOpenDecl, Command.lean:1106):
--     `%%sco 1` FAIL; `open W7S in %%sco 1` OK; `open W7S (foo) in %%sco 1` FAIL (openOnly does not activate scoped);
--     `open scoped W7S in %%sco 1` OK.
#print «term@paX1Y1»
#syn syntax:10 "@lo" num : term
#eval runCat `term ["@lo 1", "f @lo 1", "f (@lo 1)", "@lo 1 + 2", "1 + @lo 2"]
#syn syntax "@lm" num : term
#syn syntax "@lm" num "!" num : term
#eval runCat `term ["@lm 1", "@lm 1 ! 2", "@lm 1 ! x", "@lm 1 !"]
#syn syntax "@lb" (num)? linebreak ident : term
#syn syntax "@lc" linebreak ident : term
#syn syntax "@ld" (num)? ws ident : term
#eval runCat `term ["@lb\nzz", "@lb 1\nzz", "@lc\nzz", "@lc zz", "@ld zz", "@ld 1 zz", "@ldzz"]
#syn syntax "@αβγ" withPosition(num many(colGt num)) : term
#eval runCat `term ["@αβγ 1\n      5", "@αβγ 1\n     5", "@αβγ 1 2 3"]
#syn syntax "@cp" withPosition(colGt num) : term
#syn syntax "@cg" colGt num : term
#eval runCat `term ["@cp 1", "@cg\n1", "@cg 1"]
#syn syntax "@sb" sepBy(num, "@s1", ("@s1" "@s2")) ("@s1" "@x")? : term
#syn syntax "@sm" many("@s1" "@s2") ("@s1" "@x")? : term
#eval runCat `term ["@sb 1 @s1 @x", "@sb 1 @s1 @s2 2", "@sb 1", "@sm @s1 @x", "@sm @s1 @s2 @s1 @x"]
#syn syntax "@fw" termBeforeDo : term
#syn syntax "@fz" lookahead("do") termBeforeDo : term
#eval runCat `term ["@fw do 1", "@fz do 1", "@fw x"]
namespace W7S
def foo := 1
scoped syntax "%%sco" num : term
end W7S
#eval runCat `term ["%%sco 1", "open W7S in %%sco 1", "open W7S (foo) in %%sco 1", "open scoped W7S in %%sco 1", "open W7S hiding foo in %%sco 1"]
