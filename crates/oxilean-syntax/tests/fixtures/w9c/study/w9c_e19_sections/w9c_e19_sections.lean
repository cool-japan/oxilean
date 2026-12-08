def a1 := (· + 1 + ·)
def a2 := (·.succ)
def a3 (f g : Nat → Nat → Nat) := (f · (g · 1))
def a4 := (· , ·)
def a5 := ((·) : Nat → Nat)
def a6 := fun x ↦ x + 1
def a7 := fun (x : Nat) ↦ fun y ↦ x + y
def a8 := (1).succ
def a9 := (1, 2).fst.succ
def a10 := Nat.succ (.succ .zero)
def a11 : Option Nat := .some 1
def a12 := (.some 1 : Option Nat)
def a13 (x : Nat × Nat × Nat) := x.2.2.succ
def a14 := [1, 2] |>.map (· + 1) |>.foldl (· + ·) 0
def a15 := Nat.succ <| Nat.succ <| fun x => x <| 1
def a16 (f : Nat → Nat) := f <| f <| 1 + 1
def a17 := ((1 : Nat) |> fun x => x + 1)
def a18 := x₁ + x' + «weird name» + α! + foo? + _x
def a19 := 1 + /- inline -/ 2 -- trailing
def a20 := /- /- nested -/ -/ 3
def a21 : Sort (max 1 2) := Nat
def a22 : Type _ := Nat
def a23 := (?_ : Nat)
def a24 : Nat := sorry
def a25 := assert! true; 1
def a26 := dbg_trace "x"; 1
def a27 : Nat := panic! "p"
def a28 := (decide (1 = 1) : Bool)
def a29 := 2.foo
def a30 := @Nat.rec (motive := fun _ => Nat) 0 (fun _ ih => ih) 3
def a31 (x : Nat) := x |>.succ |>.succ
def a32 := id <| id <| (· + ·) 1 2
def a33 := ⟨_, rfl⟩ = (⟨1, rfl⟩ : { n : Nat // n = 1 })
def a34 : { n : Nat // n > 0 } := ⟨1, by decide⟩
def a35 := Function.const _ 1
def a36 := #[1,2,3].foldr (init := 0) (· + ·)
def a37 := (fun (x : Nat) (y := 2) => x + y) 1
def a38 := fun (x : Nat) {y : Nat} ⦃z : Nat⦄ [Inhabited Nat] => x
def a39 := [1, 2, 3][1]'(by decide)
def a40 := (1 : Nat).succ.pred.succ
def a41 := (Nat.add 1 ·) <$> some 2
def a42 := Id.run do let x := 1; return x
def a43 := (show Nat from 1) + (show Nat by exact 2)
def a44 := ‹Nat›
def a45 (h : 1 = 1) := ‹1 = 1›
def a46 := Nat.succ $ Nat.succ $ 1
def a47 := (1 : Fin 3).val
def a48 := (· ∘ ·) id id 1
