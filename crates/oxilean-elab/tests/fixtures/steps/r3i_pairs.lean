-- Pairs (round 4, S2-05): Lean's `(a, b)` is `Prod.mk a b` with its implicit types; the anonymous
-- constructor against Prod, And, Exists, Sigma, Subtype; projections; pairs in `let`, patterns and
-- arguments.

def mk (a b : Nat) : Nat × Nat := (a, b)

def swap2 (p : Nat × Nat) : Nat × Nat := (p.2, p.1)

def triple (a : Nat) : Nat × Nat × Nat := (a, a, a)

def nested (a : Nat) : (Nat × Nat) × Nat := ((a, a), a)

def fstOf (p : Nat × Nat) : Nat := p.1

def sndOf (p : Nat × Nat) : Nat := p.snd

def fstName (p : Nat × Nat) : Nat := p.fst

def anon (a b : Nat) : Nat × Nat := ⟨a, b⟩

theorem and_anon (p q : Prop) (hp : p) (hq : q) : p ∧ q := ⟨hp, hq⟩

theorem ex_anon : ∃ n : Nat, n = n := ⟨0, rfl⟩

def sig_anon : (n : Nat) × Fin (n + 1) := ⟨0, 0⟩

def sub_anon : { n : Nat // n = 0 } := ⟨0, rfl⟩

def let_pair (a : Nat) : Nat :=
  let p := (a, a)
  p.1

def arg_pair (a : Nat) : Nat := Prod.fst (a, a)

def pat_pair (p : Nat × Nat) : Nat :=
  match p with
  | (x, _) => x

theorem pair_eq (a b : Nat) : (a, b).1 = a := rfl

def no_expected := ⟨1, 2⟩
