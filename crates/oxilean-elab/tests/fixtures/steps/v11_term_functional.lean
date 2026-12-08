-- Term proofs and functional code.

theorem and_comm_term (p q : Prop) : p ∧ q → q ∧ p :=
  fun h => ⟨h.2, h.1⟩

theorem or_comm_term (p q : Prop) (h : p ∨ q) : q ∨ p :=
  match h with
  | Or.inl hp => Or.inr hp
  | Or.inr hq => Or.inl hq

theorem have_term (p q r : Prop) (hpq : p → q) (hqr : q → r) (hp : p) : r :=
  have hq : q := hpq hp
  hqr hq

def maxNat (a b : Nat) : Nat :=
  if a ≤ b then b else a

def sumThree (a b c : Nat) : Nat :=
  let ab := a + b
  let abc := ab + c
  abc

structure Pair where
  fst : Nat
  snd : Nat

def swapPair (p : Pair) : Pair :=
  { fst := p.snd, snd := p.fst }

def origin : Pair := ⟨0, 0⟩

def isZero : Nat → Bool
  | 0 => true
  | _ + 1 => false

def len : List α → Nat
  | [] => 0
  | _ :: xs => 1 + len xs

def area (w h : Nat) : Nat :=
  go w
where
  go (x : Nat) : Nat := x * h

def compose (f : β → γ) (g : α → β) : α → γ :=
  fun x => f (g x)

theorem id_term (α : Type) (x : α) : id x = x := rfl
