-- Term-mode proofs: `fun`, anonymous constructors and `show … from`.

theorem and_swap_term (p q : Prop) : p ∧ q → q ∧ p :=
  fun ⟨hp, hq⟩ => ⟨hq, hp⟩

theorem or_swap_term (p q : Prop) : p ∨ q → q ∨ p :=
  fun h => h.elim (fun hp => Or.inr hp) (fun hq => Or.inl hq)

theorem iff_refl_term (p : Prop) : p ↔ p :=
  ⟨fun h => h, fun h => h⟩

theorem exists_succ (n : Nat) : ∃ m, m = n + 1 :=
  ⟨n + 1, rfl⟩

theorem comp_apply_term {α β γ : Type} (f : β → γ) (g : α → β) (x : α) :
    (fun y => f (g y)) x = f (g x) :=
  show f (g x) = f (g x) from rfl

def twice (f : Nat → Nat) : Nat → Nat :=
  fun x => f (f x)

theorem twice_succ (n : Nat) : twice Nat.succ n = n + 2 :=
  rfl
