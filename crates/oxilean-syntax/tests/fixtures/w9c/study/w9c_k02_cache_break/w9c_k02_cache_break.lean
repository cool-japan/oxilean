def k1 (xs : List Nat) : IO Unit := do
  for x in xs.map fun y => y do
    IO.println x
  unless xs.isEmpty do
    IO.println "n"
  while false do
    pure ()
  if xs.length > 0 then IO.println "a" else pure ()
  match xs with
  | [] => pure ()
  | _ => pure ()
def k2 (xs : List Nat) : IO Unit := do
  for x in xs, y in xs do
    IO.println (x + y)
  let r ← if true then pure 1 else pure 2
  IO.println r
open Lean in
def k3 : MacroM Syntax := do
  let a ← `(1 + 2)
  let b ← `($a + $(a) * 3)
  let c ← `(fun x => $b x)
  let d ← `(`($$c))
  `(do let y ← $d; return y)
open Lean in
def k4 (e : Term) : MacroM Term := `(if $e then $e else ($e : Nat))
def k5 := fun (x : Nat) (y : Nat := 3) => x + y
def k6 (n : Nat) : Nat := n |> fun m => m + 1 |> id
def k7 := ∀ x > 0, ∃ y < x, x = y + 1
def k8 := (· + ·) 1 2 |>.succ
def k9 (o : Option Nat) : Nat := if let some v := o then v else 0
def k10 : IO Unit := do
  let mut s := 0
  for i in [0:10] do
    if i % 2 == 0 then continue
    s := s + i
  IO.println s
def k11 (a b : Nat) := a - b - -a ^ b ^ 2
def k12 := show Nat from have h : 1 = 1 := rfl; 3
theorem k13 (p q : Prop) (hp : p) (hq : q) : p ∧ q := by
  constructor <;> first | exact hp | exact hq
theorem k14 : ∀ n : Nat, n + 0 = n := by
  intro n; induction n with
  | zero => rfl
  | succ k ih => simp
