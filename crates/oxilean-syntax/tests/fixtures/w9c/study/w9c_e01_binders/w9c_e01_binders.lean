/-! Binders of every form (w9c, verifier 1 of W9). -/
def b01 (x : Nat) (y z : Nat) : Nat := x + y + z
def b02 {α : Type} (a : α) : α := a
def b03 ⦃α : Type⦄ (a : α) : α := a
def b04 {{α : Type}} (a : α) : α := a
def b05 [Inhabited α] : α := default
def b06 [inst : Inhabited α] : α := inst.default
def b07 (x : Nat := 3) : Nat := x
def b08 (h : 1 = 1 := by rfl) : Nat := 0
def b09 (x) (y : Nat) := y
def b10 {α β : Type u} (f : α → β) (a : α) : β := f a
theorem b11 : ∀ (n : Nat), n = n := fun _ => rfl
theorem b12 : ∀ n m : Nat, n + m = n + m := fun _ _ => rfl
theorem b13 : ∀ {n : Nat} (h : n = 0), n = 0 := fun h => h
theorem b14 : ∃ n : Nat, n = 0 := ⟨0, rfl⟩
theorem b15 : ∃ (n : Nat) (m : Nat), n = m := ⟨0, 0, rfl⟩
theorem b16 : ∃ n m, n + m = (0 : Nat) := ⟨0, 0, rfl⟩
def b17 := fun x => x + 1
def b18 := fun (x : Nat) => x + 1
def b19 := fun (x y : Nat) (z : Nat) => x + y + z
def b20 := fun {α : Type} (a : α) => a
def b21 := fun ⟨a, b⟩ => (a + b : Nat)
def b22 : Nat → Nat
  | 0 => 1
  | n + 1 => n
def b23 := fun
  | 0 => true
  | _ => false
def b24 := fun (x : Nat) [Inhabited Nat] => x
def b25 := λ x y => x + y + (1 : Nat)
def b26 := fun _ _ => (0 : Nat)
def b27 := fun (_ : Nat) => (0 : Nat)
def b28 := fun x : Nat => x
def b29 : (n : Nat) → Fin (n + 1) := fun n => ⟨0, Nat.succ_pos n⟩
def b30 : {α : Type} → α → α := fun a => a
def b31 : ⦃α : Type⦄ → α → α := fun _ a => a
def b32 : [Inhabited Nat] → Nat := default
def b33 := Σ n : Nat, Fin n
def b34 := (n : Nat) × Fin n
def b35 := (n : Nat) ×' Fin n
def b36 := Σ' n : Nat, Fin n
def b37 (f : (x : Nat) → (y : Nat) → x = y → Nat) := f
example : ∀ x, x = x := fun x => rfl
example := fun (x : Nat) (h : x = x := rfl) => h
example : (∀ x : Nat, ∃ y, x = y) := fun x => ⟨x, rfl⟩
variable (n : Nat) {m : Nat} [Inhabited Nat] ⦃k : Nat⦄
example := n + m
