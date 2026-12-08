-- Definitions Lean's compiler rejects (no executable code for `Classical.choice`, for a
-- `noncomputable` definition, for an axiom that is no proposition), beside the forms it accepts.
def pick0 (α : Type) (h : Nonempty α) : α := Classical.choice h

open Classical in
def pick1 (α : Type) (h : Nonempty α) : α := choice h

noncomputable def base (α : Type) (h : Nonempty α) : α := Classical.choice h

def pick3 (α : Type) (h : Nonempty α) : α := base α h

namespace Classical
def pick6 (α : Type) (h : Nonempty α) : α := choice h
end Classical

axiom someNat : Nat

def useAxiom : Nat := someNat

axiom someFact : True

def useFact : Nat := (fun (_ : True) => Nat.zero) someFact

noncomputable def ok0 (α : Type) (h : Nonempty α) : α := Classical.choice h

theorem t0 (α : Type) (h : Nonempty α) : Nonempty α := ⟨Classical.choice h⟩

example (α : Type) (h : Nonempty α) : α := Classical.choice h

theorem after (p : Prop) (hp : p) : p := hp
