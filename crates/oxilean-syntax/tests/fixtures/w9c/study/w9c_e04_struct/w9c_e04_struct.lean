structure P where
  x : Nat
  y : Nat := 2
deriving Repr
def s01 : P := ⟨1, 2⟩
def s02 : P := { x := 1, y := 3 }
def s03 : P := { x := 1 }
def s04 (p : P) : P := { p with x := 5 }
def s05 (p : P) : P := { p with }
def s06 : P := { x := 1, .. }
def s07 (p : P) : P := { p with x := 1, y := 2 : P }
def s08 (p q : P) : P := { p, q with x := 0 }
def s09 : P := {
  x := 1
  y := 4
}
def s10 : P := { x := 1, y := 2, }
def s11 (p : P) := p.x + p.1 + p.2
def s12 := (s01 : P)
def s13 := (s01 :)
def s14 := @id Nat 1
def s15 := @id (α := Nat) 1
def s16 := id (α := Nat) 1
def s17 := (1, 2).1 + (1, (2, 3)).2.1
def s18 := [1, 2, 3] |>.map (· + 1)
def s19 := Nat.succ <| Nat.succ <| 0
def s20 := 0 |> Nat.succ |> Nat.succ
def s21 := [1, 2].map fun x => x * 2
def s22 := (· + ·) 1 2
def s23 := (Nat.add · 1)
def s24 (h : 1 = 2) (p : 1 = 1) : 2 = 1 := h ▸ p
def s25 := Nat.succ (n := 1)
def s26 (p : P) := p |>.x
def s27 := s01.x.succ.succ
def s28 := ({ x := 1 } : P).y
def s29 : Nat × Nat := ⟨1, 2⟩
def s30 : Nat × Nat × Nat := ⟨1, 2, 3⟩
def s31 := (⟨1, 2⟩ : P)
def s32 (f : Nat → Nat) := f $ f 1
def s33 := [1,2,3][0]!
def s34 := #[1,2,3][1]?
def s35 (a : Array Nat) (i : Fin a.size) := a[i]
def s36 := (1 : Int)
def s37 := ((1 : Nat) : Int)
def s38 := (· . x) s01
def s39 := s01 |>.y |>.succ
def s40 := Function.comp (· + 1) (· * 2)
def s41 := ({ s01 with y := 7 }).y
structure Q extends P where
  z : Nat
def s42 : Q := { x := 1, z := 2 }
def s43 : Q := { s01 with z := 0 }
def s44 (q : Q) := q.toP.x
