theorem b1 : true = true := by rfl

theorem b2 : Bool.true = true := by rfl

theorem b3 (b : Bool) : b = b := by
  cases b
  · rfl
  · rfl

theorem n1 (n : Nat) : n = n := by
  cases n
  · rfl
  · rfl

theorem n2 (n : Nat) : n = n := by
  induction n with
  | zero => rfl
  | succ k ih => rfl

theorem u1 (u : Unit) : u = () := by
  cases u
  rfl

theorem o1 (α : Type) (o : Option α) : o = o := by
  cases o
  · rfl
  · rfl

theorem l1 (α : Type) (l : List α) : l = l := by
  cases l
  · rfl
  · rfl

theorem pr (α β : Type) (x : α × β) : x = x := by
  cases x
  rfl

theorem e1 (p q : Prop) (h : p ∧ q) : q := by
  cases h
  assumption

theorem e2 (p : Nat → Prop) (h : ∃ (n : Nat), p n) : ∃ (m : Nat), p m := by
  cases h with
  | intro w hw => exact ⟨w, hw⟩

theorem f1 (p : Prop) (h : False) : p := by
  cases h

theorem eq1 (α : Type) (a b : α) (h : a = b) : b = a := by
  cases h
  rfl

theorem i1 (p q : Prop) (h : p ↔ q) (hp : p) : q := by
  cases h with
  | intro mp mpr => exact mp hp

theorem or3 (p q r : Prop) (h : p ∨ q ∨ r) : r ∨ q ∨ p := by
  rcases h with hp | hq | hr
  · right; right; exact hp
  · right; left; exact hq
  · left; exact hr

theorem ob (p q : Prop) (h : p ∧ q) : q ∧ p := by
  obtain ⟨hp, hq⟩ := h
  exact ⟨hq, hp⟩
