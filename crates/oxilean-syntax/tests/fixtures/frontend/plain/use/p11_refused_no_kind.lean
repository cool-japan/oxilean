import Lean
macro (name := Nat.succ) "zzB21 " t:term : command => `(notation "zzold21" => $t)
example (zzold21 : Nat) : Nat := zzold21
