-- Term-mode proofs: `match`, `calc` and `show`.

theorem or_comm_match (p q : Prop) (h : p ∨ q) : q ∨ p :=
  match h with
  | Or.inl hp => Or.inr hp
  | Or.inr hq => Or.inl hq

theorem pred_le_match : (n : Nat) → Nat.pred n ≤ n
  | 0 => Nat.le_refl 0
  | n + 1 => Nat.le_succ n

theorem le_chain (a b c : Nat) (h₁ : a ≤ b) (h₂ : b ≤ c) : a ≤ c :=
  calc a ≤ b := h₁
    _ ≤ c := h₂

theorem eq_chain (a b c : Nat) (hab : a = b) (hbc : b = c) : a = c :=
  calc a = b := hab
    _ = c := hbc

theorem add_zero_show (n : Nat) : n + 0 = n :=
  show n = n from rfl
