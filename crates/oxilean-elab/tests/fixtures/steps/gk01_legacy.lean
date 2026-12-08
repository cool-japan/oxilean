theorem k_simp_none (p : Prop) (hp : p) : p := by
  simp

theorem k_simp_all (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  simp_all

theorem k_decide (p : Prop) (hp : p) : p := by
  decide

theorem k_omega (p : Prop) (hp : p) : p := by
  omega

theorem k_exfalso (p : Prop) (hp : p) : p := by
  exfalso
  exact hp

theorem k_contradiction (p : Prop) (hp : p) (hn : ¬p) : False := by
  contradiction

theorem k_split (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  split

theorem k_clear (p q : Prop) (hp : p) (hq : q) : q := by
  clear hp
  exact hq

theorem k_revert (p q : Prop) (hp : p) (hq : q) : q := by
  revert hq
  intro h
  exact h

theorem k_subst (α : Type) (a b : α) (p : α → Prop) (h : a = b) (hb : p b) : p a := by
  subst h
  exact hb

theorem k_symm (α : Type) (a b : α) (h : a = b) : b = a := by
  symm
  exact h

theorem k_funext (α : Type) (f g : α → α) (h : ∀ (x : α), f x = g x) : f = g := by
  funext x
  exact h x

theorem k_change (p : Prop) (hp : p) : p := by
  change p
  exact hp

theorem k_done (p : Prop) (hp : p) : p := by
  done

theorem k_trivial_true : True := by
  trivial

theorem k_trivial_and (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  trivial

theorem k_absurd (p q : Prop) (hp : p) (hn : ¬p) : q := by
  absurd hp
  exact hn

theorem k_congr (α : Type) (f : α → α) (a b : α) (h : a = b) : f a = f b := by
  congr

theorem k_grind (p q : Prop) (hp : p) : q := by
  grind

theorem k_exact_q (p q : Prop) (hp : p) : q := by
  exact?

theorem k_native (p : Prop) (hp : p) : p := by
  native_decide

theorem k_simp_at (p q : Prop) (h : p ∧ True) (hq : q) : q := by
  simp at h
  exact hq

theorem k_exists (p : Prop) (hp : p) : ∃ (h : p), True := by
  exists hp

theorem k_trans (α : Type) (a b c : α) (h1 : a = b) (h2 : b = c) : a = c := by
  trans b
  exact h1
  exact h2

theorem k_ext (p q : Prop) (h : p ↔ q) : p = q := by
  ext
  exact h

theorem k_and_comm (p q : Prop) (h : p ∧ q) : q ∧ p := by
  simp [h]

theorem k_or_false (p : Prop) (h : p ∨ False) : p := by
  simpa using h
