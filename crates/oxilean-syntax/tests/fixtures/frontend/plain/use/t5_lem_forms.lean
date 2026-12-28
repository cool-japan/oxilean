import Lean
open Lean
syntax (name := zzLem) (priority := default + 1) declModifiers
  group("zzlem " declId ppIndent(declSig) declVal) : command
@[macro zzLem] def expandZzlem : Macro := fun stx =>
  let stx := stx.modifyArg 1 fun stx =>
    let stx := stx.modifyArg 0 (mkAtomFrom · "theorem" (canonical := true))
    stx.setKind ``Parser.Command.theorem
  pure <| stx.setKind ``Parser.Command.declaration
/-- a doc comment -/
@[simp] zzlem zza1 (n : Nat) : n + 0 = n := by simp
@[simp] protected zzlem ZzN.zza2 {n : Nat} (h : n = 1) : n + 0 = 1 := by first | exact h
                                                                               | rfl
private zzlem zza3 : 1 = 1 := by have h : 1 = 1 := rfl
                                 exact h
zzlem zza4 : (n : Nat) → n = n
  | 0 => rfl
  | n + 1 => by
    rfl
zzlem zza5 (n : Nat) : n = n := by
  exact zzh
where
  zzh : n = n := rfl
zzlem zza6 (n : Nat) : 0 ≤ n := by
  cases n with
  | zero => exact Nat.le_refl 0
  | succ n =>
    have := zza6 n
    exact Nat.zero_le _
termination_by n
decreasing_by all_goals omega
zzlem zza7.{u} {α : Type u} (a : α) :
    a = a := calc
  a = a := rfl
  _ = a := rfl
-- a comment
zzlem /- c -/ zza8 : ∀ x : Nat, x = x := fun x ↦ (Eq.refl x : x = x)
notation "zzold" => 5
example (zzold : Nat) : Nat := zzold
