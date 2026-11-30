-- Header of every file the lexer oracle generator (`tests/lexer_oracle_test.rs`,
-- `regenerate_lexer_oracle_data`) gives to real Lean. For each case it drives Lean's own tokenizer
-- (`Lean.Parser.tokenFn`, with the token table of the environment the commands before it built)
-- over the input and prints the token stream, one line per case:
--   `@@LEX <index> <token> <token> …`, each token `kind@start-end` (UTF-8 byte offsets), and
--   `ERROR@<offset>` where Lean's tokenizer fails (the stream stops there).
-- Kinds: tok (an atom of the token table), ident, num, sci, str, char, name, field.
-- Context (rule 9 of the W6 lexical rules, the readers Lean's projection and dot-identifier
-- parsers use): right after a `.` token that touches the next character, a field index
-- (`fieldIdxFn`) is read when the `.` also touches the token before it and a digit 1-9 follows,
-- and otherwise a raw identifier (`rawIdentFn`) when an identifier starts there.
import Lean
open Lean Parser Elab Command
set_option quotPrecheck false

def lexKind : Syntax → String
  | .atom .. => "tok"
  | .ident .. => "ident"
  | .node _ k _ =>
    if k == numLitKind then "num"
    else if k == scientificLitKind then "sci"
    else if k == strLitKind then "str"
    else if k == charLitKind then "char"
    else if k == nameLitKind then "name"
    else if k == fieldIdxKind then "field"
    else "node:" ++ toString k
  | .missing => "missing"

def isDotAtom : Syntax → Bool
  | .atom _ v => v == "."
  | _ => false

partial def lexLoop (ictx : InputContext) (pmctx : ParserModuleContext) (tks : TokenTable)
    (s : ParserState) (afterDot : Option Bool) (prevEnd : Option Nat) (fuel : Nat)
    (acc : Array String) : Array String :=
  if fuel == 0 then acc.push "FUEL" else
  if s.pos.byteIdx ≥ ictx.endPos.byteIdx then acc else
  let start := s.pos.byteIdx
  let wsBefore := match prevEnd with
    | none => true
    | some e => start > e
  let c := ictx.get s.pos
  let fn : ParserFn :=
    match afterDot, wsBefore with
    | some dotWs, false =>
      if !dotWs && c.isDigit && c != '0' then fieldIdxFn
      else if isIdFirst c || isIdBeginEscape c then rawIdentFn
      else tokenFn []
    | _, _ => tokenFn []
  let s := fn.run ictx pmctx tks s
  if s.hasError then acc.push s!"ERROR@{start}" else
  let stx := s.stxStack.back
  let stop := (stx.getTailPos?).map (·.byteIdx) |>.getD s.pos.byteIdx
  let acc := acc.push s!"{lexKind stx}@{start}-{stop}"
  let next := if isDotAtom stx then some wsBefore else none
  lexLoop ictx pmctx tks s next (some stop) (fuel - 1) acc

def lexProbe (cases : List (Nat × String)) : CommandElabM Unit := do
  let env ← getEnv
  let tks := getTokenTable env
  for (i, input) in cases do
    let ictx := mkInputContext input "<input>"
    let pmctx : ParserModuleContext := { env, options := {} }
    let s0 := whitespace.run ictx pmctx tks (mkParserState input)
    let out := if s0.hasError then #["ERROR@0"]
      else lexLoop ictx pmctx tks s0 none none 10000 #[]
    IO.println ("@@LEX\t" ++ toString i ++ "\t" ++ " ".intercalate out.toList)
