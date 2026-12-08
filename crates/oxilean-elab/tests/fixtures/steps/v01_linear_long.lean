-- A long linear tactic proof, one tactic per line.

theorem chain_long (a b c d e : Prop) (hab : a → b) (hbc : b → c) (hcd : c → d) (hde : d → e) :
    a → (a ∧ b) ∧ (c ∧ (d ∧ e)) := by
  intro ha
  have hb : b := hab ha
  have hc : c := hbc hb
  have hd : d := hcd hc
  have he : e := hde hd
  refine ⟨⟨?_, ?_⟩, ?_⟩
  exact ha
  exact hb
  refine ⟨hc, ?_⟩
  constructor
  exact hd
  exact he

theorem or_shuffle (p q r : Prop) : p ∨ q ∨ r → r ∨ q ∨ p := by
  intro h
  rcases h with hp | hq | hr
  right
  right
  exact hp
  right
  left
  exact hq
  left
  exact hr

theorem iff_trans' (a b c : Prop) (h1 : a ↔ b) (h2 : b ↔ c) : a ↔ c := by
  constructor
  intro ha
  apply h2.mp
  apply h1.mp
  exact ha
  intro hc
  apply h1.mpr
  apply h2.mpr
  exact hc

example (x y : Nat) (h : x = y) : y = x := by
  symm
  exact h
