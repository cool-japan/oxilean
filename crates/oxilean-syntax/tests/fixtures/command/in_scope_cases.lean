/-
Fixture generator for `crates/oxilean-syntax/tests/command_in_scope_lean.rs` (task 4.3).

Run with Lean v4.37.0-rc1 (toolchain only) and keep the data lines:
  lean command/in_scope_cases.lean | grep -E '^T\t' > command/in_scope_cases.out
(exit code 1: case i09 is an error of the command)

`#w43tok "<id>" "<token>"` prints `T <id> <1 | 0>`: whether the token is in the token table of
the environment at that point. The cases settle what `C₁ in C₂` (`expandInCmd`:
`section C₁ end_local_scope 1 C₂ end`) leaves of a syntax-defining `C₂`:
* i01-i04: a `local` registration inside `… in` is in force after the command, up to the end of
  the enclosing scope (`end_local_scope 1` clears the section's `delimitsLocal`, so
  `stateStackModify` adds the entry to the enclosing state too);
* i05-i07: a `scoped` registration inside `… in` (current namespace active) is in force after the
  command and after the namespace is re-opened, not after `end`;
* i08-i10: the registration sees the scope of `C₁`: a parser name resolved through `open … in`
  (`whereStructInst` = `Lean.Parser.Command.whereStructInst`, which no global name reaches),
  the same name without the prefix is an error and registers nothing, and a global registration inside `open … in` survives.
-/
import Lean

section Tool
open Lean Elab Command
elab "#w43tok " id:str tk:str : command => do
  let has := (Parser.getTokenTable (← getEnv)).find? tk.getString |>.isSome
  IO.println s!"T\t{id.getString}\t{if has then "1" else "0"}"
end Tool

section S1
open Nat in local notation "w43tokL1" => 1
#w43tok "i01" "w43tokL1"
set_option hygiene false in local notation "w43tokL2" => 2
#w43tok "i02" "w43tokL2"
end S1
#w43tok "i03" "w43tokL1"
#w43tok "i04" "w43tokL2"

namespace W43C
open Nat in scoped notation "w43tokS1" => 3
#w43tok "i05" "w43tokS1"
end W43C
#w43tok "i06" "w43tokS1"
open W43C
#w43tok "i07" "w43tokS1"

open Lean.Parser.Command in syntax "w43tokP1" whereStructInst : term
#w43tok "i08" "w43tokP1"
syntax "w43tokP2" whereStructInst : term
#w43tok "i09" "w43tokP2"
open Nat in syntax "w43tokP3" term : term
#w43tok "i10" "w43tokP3"
