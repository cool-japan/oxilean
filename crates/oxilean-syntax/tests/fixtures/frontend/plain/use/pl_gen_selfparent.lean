-- Eighth run, finding A-H6b: `structure P extends P` in a namespace. Lean's parent is the local
-- of the structure being declared: "Structure extends itself; skipping" (a warning).
structure P where
  a : Nat
structure Q1 where
  a : Nat
namespace M
structure P extends P where
  b : Nat
end M
structure R extends h : M.P, Q1 where
  r : Nat
structure R2 extends R where
  c : Nat
syntax (name := R2.other) "zzS0" : term
#guard_msgs (drop error) in
syntax (name := R2.toQ1) "zzS1" : term
example (zzS1 : Nat) : Nat := zzS1
