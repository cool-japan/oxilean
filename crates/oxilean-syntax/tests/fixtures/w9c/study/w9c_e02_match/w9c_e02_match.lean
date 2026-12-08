def m01 (n : Nat) : Nat :=
  match n with
  | 0 => 0
  | n + 1 => n
def m02 (a b : Nat) : Bool :=
  match a, b with
  | 0, 0 => true
  | 0, _ | _, 0 => false
  | _, _ => true
def m03 (n : Nat) : n = n :=
  match h : n with
  | 0 => rfl
  | _ + 1 => rfl
def m04 (n : Nat) : Fin (n + 1) :=
  match (motive := (n : Nat) → Fin (n + 1)) n with
  | 0 => 0
  | k + 1 => Fin.last (k + 1)
def m05 (x : Option Nat) : Nat := match x with | some y => y | none => 0
def m06 (h : False) : Nat := nomatch h
def m07 : False → Nat := nofun
def m08 (x : Nat × Nat) : Nat := match x with | (a, b) => a + b
def m09 (x : List Nat) : Nat :=
  match x with
  | [] => 0
  | [a] => a
  | a :: b :: _ => a + b
def m10 (x : Nat) : Nat :=
  match x, rfl : (y : Nat) → y = x → Nat with
  | y, _ => y
def m11 (a : Option (Option Nat)) := match a with
  | .some (.some n) => n
  | .some .none => 1
  | .none => 2
def m12 (n : Nat) := match generalizing := false n with | _ => 0
def m13 (n : Nat) := match n with
  | x@(y + 1) => x + y
  | _ => 0
def m14 (s : String) : Nat := match s with | "a" => 1 | "b" => 2 | _ => 3
def m15 (c : Char) : Nat := match c with | 'a' => 1 | _ => 0
def m16 (n : Nat) : Nat := match n with
  | 0 => 0 | 1 => 1
  | _ => 2
def m17 := fun (p : Nat × Nat) => match p with | ⟨a, _⟩ => a
def m18 (n : Nat) : Nat := match n with
| .zero => 0
| .succ k => k
def m19 (xs : Array Nat) := match xs with | #[a, b] => a + b | _ => 0
def m20 (n : Int) := match n with | -1 => 0 | .ofNat k => k | _ => 1
