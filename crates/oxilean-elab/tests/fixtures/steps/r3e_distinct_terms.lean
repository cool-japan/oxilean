def dp (p q : Prop) (hq : q) : p := hq

theorem ea (p q : Prop) (hp : p) (hq : q) : p := (fun (h : p) => h) hq

theorem eb (p q : Prop) (hq : q) : p → p := fun h => hq

theorem ec (p q : Prop) (hp : p) (hq : q) : q ∧ p := And.intro hq hp

theorem ed (p q : Prop) (hp : p) : p ∧ q := ⟨hp, hp⟩
