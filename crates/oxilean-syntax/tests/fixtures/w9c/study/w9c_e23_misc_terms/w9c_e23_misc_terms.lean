def t1 : Nat → Nat → Nat := fun a b => a + b
def t2 := Nat.add (Nat.add 1 2) (Nat.add 3 4)
def t3 := (fun x => x : Nat → Nat)
def t4 := [1, 2, 3].map (fun x => x * 2) |>.filter (· > 2)
def t5 : List (Nat × String) := [(1, "a"), (2, "b")]
def t6 := #[(1 : Nat), 2]
def t7 : Array (List Nat) := #[[1], [], [2, 3]]
def t8 := "a" ++ "b" ++ toString 1
def t9 := 'c'.toNat
def t10 := (3 : Int) - 5
def t11 := -3
def t12 := (-3 : Int).natAbs
def t13 := 2 ^ 10 % 7
def t14 := 10 / 3 * 3 + 10 % 3
def t15 := max 1 2 + min 3 4
def t16 := if 1 < 2 ∧ 2 < 3 then "y" else "n"
def t17 := (1 == 1) && !(2 == 3)
def t18 : Prop := ∀ (a b : Nat), a + b = b + a
def t19 : Prop := ∃ a, ∀ b, a ≤ b
def t20 : Type := Nat → Nat × Nat
def t21 : Type 1 := Type
def t22 := Prop → Prop
def t23 := (Nat → Prop) → Prop
def t24 : Nat → Prop := fun n => n = n
def t25 := Fin.mk 0 (by decide : 0 < 1)
def t26 := (⟨0, by decide⟩ : Fin 1)
def t27 := Subtype.mk (p := fun n : Nat => n = 0) 0 rfl
def t28 := @Eq.refl Nat 0
def t29 := @Eq.mpr _ _ rfl rfl
def t30 := Nat.lt_irrefl 0
def t31 := (Nat.succ_le_succ (Nat.zero_le 0) : 1 ≤ 1)
def t32 := List.length (α := Nat) []
def t33 := (List.range 10).reverse.head!
def t34 := String.join ["a", "b"]
def t35 := "abc".length + "abc".data.length
def t36 := (1.5 : Float) * 2.0
def t37 := Float.sqrt 2.0
def t38 := (0x10 : UInt8) + 0b1
def t39 := (255 : UInt8).toNat
def t40 := ((1 : Nat), (2 : Int), (3.0 : Float))
def t41 := id (id (id (id (id 1))))
def t42 := Nat.succ (Nat.succ (Nat.succ (Nat.succ 0)))
def t43 := ((((((1))))))
def t44 := [[[[1]]]]
def t45 := fun a => fun b => fun c => a + b + c
def t46 := let a := 1; let b := 2; let c := 3; a + b + c
def t47 := have a : Nat := 1; have b : Nat := 2; a + b
def t48 := show Nat from show Nat from 1
def t49 := (1 : Nat) + (2 : Nat) * (3 : Nat)
def t50 := ((fun x => x) 1, (fun x => x) 2)
