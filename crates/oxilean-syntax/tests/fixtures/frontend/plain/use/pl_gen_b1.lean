-- W11 S4t (finding B1 of the S4b review, probe p2_anon_instance.lean): an antiquotation term naming
-- the generated instance's projection `instMkNat.f`.
import Lean
open Lean

class Mk (α : Type) where
  f : Name → Name

instance : Mk Nat := ⟨fun n => n⟩

macro "mk_tok" x:ident : command => `(def $(mkIdent (instMkNat.f x.getId)) := 1
notation "zzz" => 5)

mk_tok foo

def t := zzz
#print t
