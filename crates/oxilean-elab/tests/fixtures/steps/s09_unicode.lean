-- Non-ASCII identifiers and notation, including characters outside the Basic Multilingual Plane
-- (their UTF-16 column differs from their code-point column).

theorem forall_exists_swap {α β : Type} (R : α → β → Prop)
    (h₁ : ∃ b, ∀ a, R a b) : ∀ a, ∃ b, R a b := by
  intro a
  obtain ⟨b, hb⟩ := h₁
  exact ⟨b, hb a⟩

theorem iff_not_not (p : Prop) (hₚ : p) : ¬¬p ↔ True := by
  constructor
  · intro _; trivial
  · intro _ hₙ; exact hₙ hₚ

theorem ne_le (m n : Nat) (h₁ : m ≠ n) (h₂ : m ≤ n) : m < n := by
  omega

theorem and_or_mix (α β : Prop) (hα : α) : (α ∨ β) ∧ (β → α) := by
  exact ⟨Or.inl hα, fun _ => hα⟩

theorem astral (𝔸 𝔹 : Prop) (h𝔸 : 𝔸) (h𝔹 : 𝔹) : 𝔸 ∧ 𝔹 := by
  constructor; exact h𝔸; exact h𝔹

theorem astral_comment (p : Prop) (hp : p) : p ∧ p := by
  /- 🦀 -/ constructor <;> exact hp
