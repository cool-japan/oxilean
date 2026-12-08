theorem u1 (p q : Prop) (h : p → q) (hnq : ¬q) : ¬p := fun hp => hnq (h hp)

theorem u2 (p : Prop) (hp : p) : ¬¬p := fun hn => absurd hp hn

theorem u3 (a b : Nat) (h : a ≠ b) : ¬(b = a) := fun e => h (Eq.symm e)

theorem u4 (p : Prop) (h : ¬p) (hp : p) : False := absurd hp h

def NotP (p : Prop) : Prop := ¬p

theorem u5 (p : Prop) (h : NotP p) (hp : p) : False := h hp

theorem u6 (p : Prop) (hp : p) : NotP (¬p) := fun hn => hn hp

theorem u7 (a b : Nat) (h : a ≠ b) : b ≠ a := Ne.symm h

theorem u8 (p q : Prop) (hnp : ¬p) : p → q := fun hp => absurd hp hnp

theorem u9 (a : Nat) (h : a ≠ a) : False := h rfl

theorem u10 (p : Prop) (h : ¬¬¬p) : ¬p := fun hp => h (fun hnp => hnp hp)
