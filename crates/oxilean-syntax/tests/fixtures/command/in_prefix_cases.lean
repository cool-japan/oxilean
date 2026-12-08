/-
Fixture generator for `crates/oxilean-syntax/tests/command_in_scope_lean.rs` (the W9
gatekeeper's fix GK-3).

Run with Lean v4.37.0-rc1 (toolchain only) and keep the data lines:
  lean command/in_prefix_cases.lean | grep -E '^T\t' > command/in_prefix_cases.out

`C₁ in C₂` is `section C₁ end_local_scope 1 C₂ end` (`expandInCmd`,
`Lean/Elab/BuiltinCommand.lean:555-565`): `C₁` is elaborated, so a syntax-defining `C₁` registers
its parsers; its global and scoped registrations stay after the `end`, its local ones end with the
section (they were made before `end_local_scope`). `#w9ptok "<id>" "<token>"` prints
`T <id> <1 | 0>` (the token is in the token table); `#w9pcat "<id>" <name>` prints `T <id> <1 | 0>`
(the category exists).
* p01: `syntax` in `#check` (a `C₂` without a parser effect);
* p02, p03: `local syntax` in `#check`, inside a section: not in force after the command;
* p04-p06: `scoped syntax` inside a namespace: in force after the command, not after `end`,
  again after `open`;
* p07: `notation` in `#check`;
* p08: `declare_syntax_cat` in `#check`: the category exists after the command;
* p09, p10: a nested `A in B in #check`: both registered;
* p11: `syntax` in `def`;
* p12, p13: `local syntax` in `local syntax`: the prefix's local registration ends, the inner one
  stays up to the end of the enclosing scope;
* p14: a syntax abbreviation of the prefix used by the inner `syntax`.
-/
import Lean

section Tool
open Lean Elab Command
elab "#w9ptok " id:str tk:str : command => do
  let has := (Parser.getTokenTable (← getEnv)).find? tk.getString |>.isSome
  IO.println s!"T\t{id.getString}\t{if has then "1" else "0"}"
elab "#w9pcat " id:str c:ident : command => do
  let has := Parser.isParserCategory (← getEnv) c.getId
  IO.println s!"T\t{id.getString}\t{if has then "1" else "0"}"
end Tool

syntax "w9pA" : term in
#check 1
#w9ptok "p01" "w9pA"

section S1
local syntax "w9pB" : term in
#check 1
#w9ptok "p02" "w9pB"
end S1
#w9ptok "p03" "w9pB"

namespace W9P
scoped syntax "w9pC" : term in
#check 1
#w9ptok "p04" "w9pC"
end W9P
#w9ptok "p05" "w9pC"
open W9P
#w9ptok "p06" "w9pC"

notation "w9pD" => 1 in
#check 1
#w9ptok "p07" "w9pD"

declare_syntax_cat w9pcat in
#check 1
#w9pcat "p08" w9pcat

syntax "w9pE1" : term in
syntax "w9pE2" : term in
#check 1
#w9ptok "p09" "w9pE1"
#w9ptok "p10" "w9pE2"

syntax "w9pF" : term in
def w9pf := 1
#w9ptok "p11" "w9pF"

section S2
local syntax "w9pG" : term in
local syntax "w9pH" : term
#w9ptok "p12" "w9pG"
#w9ptok "p13" "w9pH"
end S2

syntax w9pAbbr := "w9pI" in
syntax "w9pJ" w9pAbbr : term
#w9ptok "p14" "w9pJ"
