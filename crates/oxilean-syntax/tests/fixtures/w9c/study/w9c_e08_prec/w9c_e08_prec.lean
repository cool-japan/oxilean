def p01 (a b c d e f g h : Nat) := a + b * c - d / e % f ^ g ^ h
def p02 (a b c d e : Prop) := a ∧ b ∨ c → d ↔ e
def p03 (a b : Nat) := ¬ a = b
def p04 (x : Int) := -x ^ 2
def p05 (x : Int) := - - x
def p06 (a b : Option Nat) := a <|> b
def p07 (x : Option Nat) (f g : Nat → Option Nat) := x >>= f >>= g
def p08 (f g h : Nat → Nat) := f ∘ g ∘ h
def p09 (a : Nat) (b c : List Nat) := a :: b ++ c
def p10 (x y z : Nat) := x ≤ y ∧ y < z
def p11 (f g : Nat → Nat) (x y z : Nat) := f x + g y * f z
def p12 (a b c d : Bool) := a == b && c || !d
def p13 (a b : Nat) := a != b
def p14 (a b c : Nat) := a - b - c
def p15 (a b c : Nat) := a ^ b ^ c
def p16 (a b c : Prop) := a → b → c
def p17 (x : Nat) := x.succ + Nat.succ x * 2
def p18 (a b : Nat) := (a + b) * (a - b)
def p19 (f : Nat → Nat → Nat) (a b : Nat) := f a b + f (a + 1) b
def p20 (a b : Nat) := a < b ∨ a = b ∨ a > b
def p21 (xs : List Nat) := xs ++ xs ++ [1] ++ []
def p22 (a b : Nat) := a ∣ b
def p23 (a : Nat) (h : a ∈ [1]) := h
def p24 (a b c : Nat) := a * b / c * a
def p25 (a b : Nat) := a ≠ b ∧ ¬(a ≥ b)
def p26 (f : Nat → Nat) (a : Nat) := f <| a + 1
def p27 (a b c : Nat) := a + (b + c) + a * (b * c)
def p28 (p q r : Prop) := (p ↔ q) ↔ r
def p29 (a b : Nat) := a >>> b <<< 1 ||| a &&& b ^^^ a
def p30 (a : Nat) := ↑a + (a : Int)
def p31 (x y : Nat) := x = y = (x = y)
def p32 (x : Nat) := (x, x, x).2.2
def p33 (m : Nat → Option Nat) := m 1 >>= m <&> (· + 1)
def p34 (a b : IO Unit) := a *> b <* a
def p35 (f : Nat → Nat) (xs : List Nat) := f <$> xs.head? <|> none
def p36 (a b : Nat) := a ∈ [b] ∧ a ∉ [b + 1]
def p37 (P Q : Nat → Prop) := ∀ x, P x → ∃ y, Q y ∧ P x
def p38 (a b c : Nat) := a + b = c → c - b = a
def p39 (s t : List Nat) := s ⊆ t
def p40 (x : Nat) := x * -1
def p41 (a b c : Nat) := a + b <= c
def p42 := 2 + 3 * 4 ^ 2 - 1
def p43 (b : Bool) := !b && b || !!b
def p44 (f : Nat → Nat) := f 1 |>.succ
def p45 (a b : Nat) := a % b ∣ b
