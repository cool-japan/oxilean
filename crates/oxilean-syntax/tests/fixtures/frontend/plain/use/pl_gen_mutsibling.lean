-- Eighth run: Lean elaborates every parent of a `mutual` block before it adds a constant of the
-- block, so `Q` of `extends Q` is the root `Q`, not `Foo.Q` of the block through `open Foo`.
structure Q where
  Glob : Nat
namespace Foo
end Foo
open Foo
mutual
structure Foo.Q where
  b : Nat
structure T extends Q where
  t : Nat
end
syntax (name := T.Other) "zzC0" : term
#guard_msgs (drop error) in
syntax (name := T.Glob) "zzD0" : term
example (zzD0 : Nat) : Nat := zzD0
