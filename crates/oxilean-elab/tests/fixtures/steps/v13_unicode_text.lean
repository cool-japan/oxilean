-- Non-ASCII identifiers and notation on every line; astral, combining, CJK, tab.

theorem αβ_comm (α β : Prop) (hα : α) (hβ : β) : β ∧ α := by
  constructor
  · exact hβ  -- 日本語のコメント：β を先に
  · exact hα  -- 🦀 astral char in a comment

theorem 𝔸𝔹 (𝔸 𝔹 : Prop) (h𝔸 : 𝔸) (h𝔹 : 𝔹) : 𝔸 ∧ 𝔹 := by
  exact ⟨h𝔸, h𝔹⟩

theorem café (p₁ p₂ : Prop) (h₁ : p₁) (h₂ : p₂) : p₂ ∧ p₁ := by
  refine ⟨?_, ?_⟩
  · exact h₂
  · exact h₁

theorem café (x : Prop) (hx : x) : x ∨ ¬x := by
  left
  exact hx

def 名前 : String := "日本語の文字列 🦀 é"

theorem 定理 (命題 : Prop) (証明 : 命題) : 命題 := by
  intro_never_mind
  exact 証明

theorem ω_imp (ω ψ : Prop) (h : ω → ψ) (hω : ω) : ψ := by
  apply h
  exact hω

def tabbed : Nat := 1	-- a tab before this comment

theorem after_tab (p : Prop) (hp : p) : p := by
	exact hp
