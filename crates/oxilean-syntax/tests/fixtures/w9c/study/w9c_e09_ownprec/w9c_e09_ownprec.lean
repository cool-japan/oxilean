syntax:65 term:66 " +++ " term:65 : term
syntax:70 term:70 " *** " term:71 : term
syntax:max "‹‹" term "››" : term
syntax:arg "lift! " term:arg : term
syntax:lead "leadop " term : term
syntax:min term:min " ⊣⊣ " term:min : term
syntax:60 "pre! " term:60 : term
syntax:1024 term:1024 "!!!" : term
syntax:50 term:51 " ≈≈ " term:51 : term
macro_rules | `($a +++ $b) => `($a + $b)
macro_rules | `($a *** $b) => `($a * $b)
macro_rules | `(‹‹$a››) => `($a)
macro_rules | `(lift! $a) => `($a)
macro_rules | `(leadop $a) => `($a)
macro_rules | `($a ⊣⊣ $b) => `($a)
macro_rules | `(pre! $a) => `($a)
macro_rules | `($a !!!) => `($a)
macro_rules | `($a ≈≈ $b) => `($a = $b)
def u01 := 1 +++ 2 +++ 3
def u02 := 1 *** 2 *** 3
def u03 := 1 +++ 2 *** 3
def u04 := 1 *** 2 +++ 3
def u05 := ‹‹1 +++ 2›› *** 3
def u06 := lift! 1 +++ 2
def u07 := Nat.succ lift! 1
def u08 := leadop 1 + 2
def u09 := 1 ⊣⊣ 2 ⊣⊣ 3
def u10 := pre! 1 +++ 2
def u11 := pre! 1 + 2
def u12 := 1 !!! !!!
def u13 := Nat.succ 1 !!!
def u14 := 1 ≈≈ 2 ≈≈ 3
def u15 := (1 ≈≈ 2) ∧ True
def u16 := 1 + 2 +++ 3 * 4
def u17 := fun x => x +++ 1
def u18 := 1 +++ fun x => x
def u19 := ‹‹ ‹‹ 1 ›› ››
def u20 := 2 ^ 3 *** 4
syntax:max "tpost" : term
syntax:65 term:65 " ⊕⊕ " term:66 : term
def u21 := 1 ⊕⊕ 2 ⊕⊕ 3
syntax "nolhs " term:max : term
def u22 := nolhs 1 2
infixl:65 " +l+ " => Nat.add
infixr:67 " +r+ " => Nat.add
infix:50 " =n= " => Eq
prefix:max "√√" => Nat.succ
postfix:max "⁺⁺" => Nat.succ
def u23 := 1 +l+ 2 +l+ 3
def u24 := 1 +r+ 2 +r+ 3
def u25 := 1 =n= 2
def u26 := √√ 1 ⁺⁺
def u27 := 1 +l+ 2 +r+ 3
def u28 := 1 =n= 2 =n= 3
