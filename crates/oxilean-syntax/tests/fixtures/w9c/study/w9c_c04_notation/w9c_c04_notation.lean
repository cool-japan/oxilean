notation "nn1" => 1
def n1 := nn1
notation:65 a " ⊕₁ " b:66 => a + b
def n2 := 1 ⊕₁ 2 ⊕₁ 3
notation:max "⌊" a "⌋₁" => a
def n3 := ⌊ 5 ⌋₁
notation a " ⊗₁ " b => a * b
def n4 := 2 ⊗₁ 3
notation:50 a:51 " ≺₁ " b:51 => a < b
def n5 := 1 ≺₁ 2
notation (name := nn6) "nn6" x => x + 1
def n6 := nn6 3
notation (priority := high) "nn7" => 7
def n7 := nn7
notation:arg "nn8" x:arg => x
def n8 := Nat.succ nn8 1
notation:lead "nn9 " x => x
def n9 := nn9 1
notation:min a " ⟹₁ " b:min => a → b
def n10 := Nat ⟹₁ Nat
notation "[|" x " | " y "|]" => (x, y)
def n11 := [| 1 | 2 |]
notation:1000 "nn12" => 12
def n12 := nn12
notation:max "nn13(" x ")" => x
def n13 := nn13(4)
infixl:65 " ⊕₂ " => Nat.add
def n14 := 1 ⊕₂ 2 ⊕₂ 3
infixr:66 " ⊕₃ " => Nat.add
def n15 := 1 ⊕₃ 2 ⊕₃ 3
infix:50 " ≼₂ " => LE.le
def n16 := 1 ≼₂ 2
prefix:100 "√₂" => Nat.succ
def n17 := √₂ 3
postfix:max "!₂" => Nat.succ
def n18 := 3 !₂
infixl:65 (name := myAdd) " +₄ " => Nat.add
def n19 := 1 +₄ 2
infixl:65 (priority := low) " +₅ " => Nat.add
def n20 := 1 +₅ 2
prefix:max (name := neg2) "−₂" => Int.neg
def n21 := −₂ 3
postfix:1000 "⁺₂" => Nat.succ
def n22 := 2⁺₂⁺₂
binder_predicate x " >₂ " y:term => `($x > $y)
def n23 := ∃ x >₂ 0, x = 1
binder_predicate x " ≠₂ " y:term => `($x ≠ $y)
def n24 := ∀ x ≠₂ 0, x = x
notation "nn25" => (25 : Nat)
def n25 := nn25 + nn25
notation:65 lhs:65 " ∸ " rhs:66 => lhs - rhs
def n26 := 5 ∸ 2 ∸ 1
infix:65 " ∸₂ " => Nat.sub
def n27 := 5 ∸₂ 2
local notation "nn28" => 28
def n28 := nn28
local infixl:65 " +₆ " => Nat.add
def n29 := 1 +₆ 2
notation "∑₁ " x ", " f => List.foldl (· + ·) 0 (List.map f x)
def n30 := ∑₁ [1, 2], (· * 2)
