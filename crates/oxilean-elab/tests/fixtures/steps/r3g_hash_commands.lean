def two : Nat := Nat.succ (Nat.succ Nat.zero)

theorem two_eq : two = two := rfl

#check two

#check two_eq

#check Nat.succ

#check (Nat.succ two)

#check fun (n : Nat) => Nat.succ n

#check ∀ p : Prop, p → p

#check And.intro

#eval two

#reduce two

#print two

#print axioms two_eq

#check nope_name

#synth Inhabited Nat

theorem after_commands : two = two := rfl
