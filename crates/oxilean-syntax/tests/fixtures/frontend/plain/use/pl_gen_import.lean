import Lean
-- W11 S4t: the reviewer probe P3Import.lean of the check of S4s, in the context of drv_clause_inst.
-- Q5 probe in the context of the fixture drv_clause_inst (import Lean, open Lean Parser), where the
-- port decides a later `syntax` after `deriving Repr` in a KNOWN state.
open Lean Parser
structure S where
  x : Nat
  deriving Repr
syntax (name := instReprS) "zzclause" : term
#check zzclause

inductive U where
  | a
  | b
deriving instance Repr for U
syntax (name := instReprU) "zzcommand" : term
#check zzcommand

structure W where
  x : Nat
instance : Repr W := ⟨fun _ _ => "w"⟩
syntax (name := instReprW) "zzanon" : term
#check zzanon

namespace N
scoped syntax "zzscoped" : term
end N
section
open NoSuchNs N
#check zzscoped
end
section
open instReprS N
#check zzscoped
end

syntax (name := instReprFree) "zzfree" : term
#check zzfree
