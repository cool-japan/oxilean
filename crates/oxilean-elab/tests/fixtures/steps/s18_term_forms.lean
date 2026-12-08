-- Term-mode code: `let`, term-mode `have`, `if … then … else`, `match` on several scrutinees,
-- nested `fun`, structure instances and a `where` clause.

def addThree (a b c : Nat) : Nat :=
  let ab := a + b
  let abc := ab + c
  abc

theorem and_imp_term (p q r : Prop) (hpq : p → q) (hqr : q → r) : p → r :=
  fun hp =>
    have hq : q := hpq hp
    hqr hq

def maxOf (a b : Nat) : Nat :=
  if a ≤ b then b else a

def bothZero (m n : Nat) : Bool :=
  match m, n with
  | 0, 0 => true
  | _, _ => false

def addPairs (p q : Nat × Nat) : Nat × Nat :=
  match p, q with
  | (a, b), (c, d) => (a + c, b + d)

def compose (f : Nat → Nat) (g : Nat → Nat) : Nat → Nat :=
  fun x => (fun y => f y) (g x)

def curryAdd : Nat → Nat → Nat :=
  fun a => fun b => a + b

structure Pair where
  fst : Nat
  snd : Nat

def swapPair (p : Pair) : Pair :=
  { fst := p.snd, snd := p.fst }

def sumSquares (x y : Nat) : Nat :=
  square x + square y
where
  square (n : Nat) : Nat := n * n

theorem id_fun (α : Type) (x : α) : (fun (y : α) => y) x = x :=
  rfl

theorem shadow_term (p : Prop) (h : p) : p ∧ (p → p) :=
  And.intro h (fun h => h)
