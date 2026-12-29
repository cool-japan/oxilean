import Lean
-- a23_root_kinds
section
theorem _root_.zzA1._root_.b : True := trivial
open zzA1
instance _root_.zzA2._root_.b : Inhabited Nat := ⟨0⟩
open zzA2
axiom _root_.zzA3._root_.b : Nat
open zzA3
opaque _root_.zzA4._root_.b : Nat
open zzA4
abbrev _root_.zzA5._root_.b := Nat
open zzA5
structure _root_.zzA6._root_.b where x : Nat
open zzA6
inductive _root_.zzA7._root_.b where | x
open zzA7
class _root_.zzA8._root_.b where x : Nat
open zzA8
/-- doc -/ @[simp] private def _root_.zzA9._root_.b := 1
open zzA9
class inductive _root_.zzA10._root_.b where | x
open zzA10
section
end
def _root_.zzA11.b := 1
open zzA11
end
-- a23_coind
section
coinductive _root_.zzA12._root_.P : Nat → Prop where
  | mk : P 0 → P 0
open zzA12
end
