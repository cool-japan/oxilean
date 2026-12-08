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
-- orelse: consumption / atomic / error merge / lone-atom wrapping
syntax "o1" (("x" "y") <|> ("x" "z")) : term
syntax "o2" (atomic("x" "y") <|> ("x" "z")) : term
syntax "o3" ("a" <|> "b" <|> num) : term
syntax "o4" (("a" num) <|> ident) : term
syntax "o5" (&"pa" <|> &"pb") : term
#eval runCat `term ["o1 x y", "o1 x z", "o1 w", "o2 x y", "o2 x z", "o3 a", "o3 b", "o3 7", "o3 q", "o4 a 1", "o4 q", "o5 pa", "o5 pb"]
-- many / many1 / optional
syntax "m1" many(("q")?) : term
syntax "m2" many("a" "b") "c" : term
syntax "m3" many1(num) : term
syntax "m4" ("a" "b")? "a" "c" : term
syntax "m5" (num)? : term
syntax "m6" ("a" num)? : term
syntax "m7" many(num) : term
syntax "m8" many(num ident) : term
syntax "m9" group(num ident) : term
syntax "m10" (num ident) "x" : term
#eval runCat `term ["m1 q", "m1 1", "m2 c", "m2 a b c", "m2 a b a b c", "m2 a b a c", "m3", "m3 1 2", "m4 a c", "m4 a b a c",
  "m5", "m5 1", "m6", "m6 a 1", "m7", "m7 1 2 3", "m8 1 x 2 y", "m8", "m9 1 x", "m10 1 x x"]
-- sepBy / sepBy1 / allowTrailingSep
syntax "s1" sepBy(num, ",") : term
syntax "s2" sepBy1(num, ",") : term
syntax "s3" sepBy(num, ",", ", ", allowTrailingSep) : term
syntax "s4" sepBy(num ident, ";") : term
syntax "s5" sepBy(num, ",", ("," <|> ";")) : term
syntax "s6" num,* "!" : term
#eval runCat `term ["s1", "s1 1", "s1 1, 2", "s1 1,", "s1 1 2", "s2", "s2 1", "s2 1,", "s3", "s3 1,", "s3 1, 2,", "s3 ,",
  "s4 1 x; 2 y", "s5 1, 2; 3", "s6 !", "s6 1, 2 !", "s6 1, !"]
-- symbols, non-reserved symbols, unicode symbols vs identifiers
syntax "n1" &"plain" num : term
syntax "n2" "at" ident : term
syntax "n3" unicode("⇉⇉", "=>=>") num : term
syntax &"kwLead" num : term
syntax "n4" "plain2" : term
#eval runCat `term ["n1 plain 3", "n1 «plain» 3", "n1 plain2 3", "n2 at x", "n2 atx", "n2 at.x", "n3 ⇉⇉ 1", "n3 =>=> 1", "kwLead 1", "n4 plain2"]
-- lookahead / notFollowedBy
syntax "l1" lookahead("z") ident : term
syntax "l2" !"z" ident : term
syntax "l3" (lookahead("a" "b") "a" "b" <|> "a" "c") : term
#eval runCat `term ["l1 z", "l1 y", "l2 z", "l2 y", "l3 a b", "l3 a c"]
-- whitespace checks
syntax "[w" noWs num "]" : term
syntax "[v" ws num "]" : term
syntax "[u" linebreak num "]" : term
#eval runCat `term ["[w3]", "[w 3]", "[v3]", "[v 3]", "[v/- c -/3]", "[u 3]", "[u\n3]", "[u -- c\n3]"]
-- position checks
syntax "c1" withPosition("q" colGt num) : term
syntax "c2" withPosition("q" colGe num) : term
syntax "c3" withPosition("q" colEq num) : term
syntax "c4" withPosition("q" lineEq num) : term
syntax "c5" "q" colGt num : term
syntax "c6" withPosition("q" withoutPosition(colGt num)) : term
#eval runCat `term ["c1 q 1", "c1 q\n1", "c1 q\n 1", "c1 q\n  1", "c2 q\n   1", "c2 q\n   1", "c2 q\n  1", "c3 q\n   1", "c3 q\n    1", "c4 q 1", "c4 q\n 1", "c5 q\n1", "c6 q\n1"]
-- hygieneInfo, num/str/char/name/scientific/hexnum/fieldIdx-like literals
syntax "h1" hygieneInfo num : term
syntax "lit" num str char name scientific : term
syntax "lit2" interpolatedStr(term) : term
#eval runCat `term ["h1 1", "lit 1 \"s\" 'c' `n.m 1.5", "lit 0x1F \"\" 'a' `a 1e3", "lit2 \"a{1+1}b{2}\"", "lit2 \"plain\""]
