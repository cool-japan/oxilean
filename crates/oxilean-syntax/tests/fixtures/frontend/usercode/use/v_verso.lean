import Lean
/-! S-U2 check, probe V: does a Verso docstring's `lean` code block run compiled user code?
`hij a k` (as in the builder's probe) redirects the parser alias `a` to `ident` from its COMPILED
code only. `#check pX abc` after `syntax "pX " a : term` shows "elaboration function ... has not
been implemented" only if the compiled code ran; otherwise "unexpected identifier".
The door table has no C kind for a declaration with a docstring. -/
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- control: nothing ran yet
syntax "pc0 " num : term
#check pc0 abc

set_option doc.verso true

-- V1: a `lean` code block in a Verso docstring of a def
/--
A doc.

```lean
#eval hij `num 1
```
-/
def v1 : Nat := 1

syntax "pv1 " num : term
#check pv1 abc

-- V2: a `lean` code block in a Verso module docstring
/-!
```lean
#eval hij `str 2
```
-/

syntax "pv2 " str : term
#check pv2 abc
