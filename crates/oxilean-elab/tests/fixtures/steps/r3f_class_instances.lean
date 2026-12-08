class Shape (α : Type) where
  area : α → Nat

instance : Shape Nat := ⟨fun n => n⟩

instance shapeBool : Shape Bool := ⟨fun _ => Nat.zero⟩

instance (priority := low) shapeUnit : Shape Unit := ⟨fun _ => Nat.zero⟩

def areaOf {α : Type} [Shape α] (a : α) : Nat := Shape.area a

theorem area_nat (n : Nat) : Shape.area n = n := rfl

instance myNat : Nat := Nat.zero

theorem my_nat_eq : myNat = Nat.zero := rfl
