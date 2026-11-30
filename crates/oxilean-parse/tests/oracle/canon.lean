-- Header of every file the oracle generator (`tests/oracle_test.rs`, `regenerate_oracle_data`)
-- gives to real Lean. It prints Lean's own syntax tree of each case in a canonical bracket form:
--   atom        "text" (Lean string escapes)
--   identifier  its name
--   node        (kind child ...)
--   null node   [child ...]
-- one line per case: `@@ORACLE <index> <tree>` or `@@ORACLE <index> ERROR <message>`.
import Lean
open Lean Elab Command
set_option quotPrecheck false

partial def oracleCanon : Syntax → String
  | .missing => "<missing>"
  | .atom _ v => v.quote
  | .ident _ _ v _ => toString v
  | .node _ k args =>
    if k == nullKind then "[" ++ " ".intercalate (args.toList.map oracleCanon) ++ "]"
    else "(" ++ toString k ++ " " ++ " ".intercalate (args.toList.map oracleCanon) ++ ")"

def oracleProbe (cases : List (Nat × String)) : CommandElabM Unit := do
  let env ← getEnv
  for (i, s) in cases do
    match Lean.Parser.runParserCategory env `term s with
    | .ok stx => IO.println ("@@ORACLE\t" ++ toString i ++ "\t" ++ oracleCanon stx)
    | .error e => IO.println ("@@ORACLE\t" ++ toString i ++ "\tERROR " ++ (e.replace "\n" " "))
