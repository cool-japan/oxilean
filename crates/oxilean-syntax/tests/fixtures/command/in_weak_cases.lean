/-
Fixture generator for `crates/oxilean-syntax/tests/command_in_scope_lean.rs` (task 4.4, C-q).

Run with Lean v4.37.0-rc1 (toolchain only) and keep the data lines:
  lean command/in_weak_cases.lean | grep -E '^T\t' > command/in_weak_cases.out
(exit code 1: cases v02 and v05 are errors of the command)

`with_weak_namespace NS (C₁ in C₂)` is the toolchain's own command (`Lean.Parser.Command.
withWeakNamespace`, the same function as Mathlib's, `Mathlib/Util/WithWeakNamespace.lean`): `C₁ in
C₂` expands to `section C₁ end_local_scope 1 C₂ end` and is elaborated with the current namespace
`resolveNamespace old NS`, so the prefix `C₁` sees the weak namespace. `#w44tok "<id>" "<token>"`
prints `T <id> <1 | 0>`: whether the token is in the token table afterwards. The syntax
`whereStructInst` is reached only through `open Lean.Parser.Command`.
* v01: `open Parser.Command` is resolved relative to the weak namespace `Lean`;
* v02: the same name without a prefix is an error (the weak namespace opens nothing);
* v03: a weak namespace with `_root_` is absolute, `open Lean.Parser.Command` resolves from there;
* v04: `open Command` relative to the weak namespace `Lean.Parser`;
* v05: `open Command` relative to a weak namespace that does not contain it is an error;
* v06: a chain of two prefixes `open Parser in open Command in` under the weak namespace `Lean`.
-/
import Lean

section Tool
open Lean Elab Command
elab "#w44tok " id:str tk:str : command => do
  let has := (Parser.getTokenTable (← getEnv)).find? tk.getString |>.isSome
  IO.println s!"T\t{id.getString}\t{if has then "1" else "0"}"
end Tool

with_weak_namespace Lean open Parser.Command in syntax "w44tokV1" whereStructInst : term
#w44tok "v01" "w44tokV1"
with_weak_namespace Lean syntax "w44tokV2" whereStructInst : term
#w44tok "v02" "w44tokV2"
with_weak_namespace _root_.Nat open Lean.Parser.Command in syntax "w44tokV3" whereStructInst : term
#w44tok "v03" "w44tokV3"
with_weak_namespace Lean.Parser open Command in syntax "w44tokV4" whereStructInst : term
#w44tok "v04" "w44tokV4"
with_weak_namespace Nat open Command in syntax "w44tokV5" whereStructInst : term
#w44tok "v05" "w44tokV5"
with_weak_namespace Lean open Parser in open Command in syntax "w44tokV6" whereStructInst : term
#w44tok "v06" "w44tokV6"
