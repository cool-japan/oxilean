-- W11 S4v, seventh run (finding F-a2 of the check of the sixth run, its probe P2): the open
-- table read by the certainty test of a structure's parent. `structure N.Glob` is refused by
-- Lean (its field name `N.Glob.x` exists), so Lean's `open N (Glob)` finds `Z.N.Glob` through
-- the alias `O.N.Glob`, and `R extends Glob` inherits `Foo`; the port holds `N.Glob` and
-- cannot know: no record, the wide rule below `R`. Control: `R0.Other` (a parent of the file,
-- the only candidate) registers; `R.Other` (accepted by Lean) stands after the refused name.
structure P0 where
  a : Nat
structure R0 extends P0 where
  b : Nat
syntax (name := R0.Other) "zzC0" : term
#check (zzC0)
structure Z.N.Glob where
  Foo : Nat
namespace O
export Z (N.Glob)
end O
open O
def N.Glob.x : Nat := 1
structure N.Glob where
  x : Nat
open N (Glob)
structure R extends Glob where
  y : Nat
syntax (name := R.Foo) "zzA1" : term
#check (zzA1)
syntax (name := R.Other) "zzC1" : term
#check (zzC1)
#check @R.toGlob
