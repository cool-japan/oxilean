-- W11 S4v (entry 4): a name another command puts right below a structure without parents. An
-- instance written inside `namespace SI` is `SI.instToString` (`mkInstName`): refused; the
-- port's rule (b) (an instance-name generator ran in `SI`). Control `SI.free_name`. (The
-- `deriving` handlers put nothing right below a structure: their instances are named in the
-- current namespace, their auxiliary functions below the instance,
-- `Lean/Elab/Deriving/Util.lean:116-122`, their matchers are hygienic,
-- `Lean/Elab/Deriving/BEq.lean:119`; real Lean's list of the constants below such a structure
-- is the step's probe, kept outside the crate.)
structure SI where
  x : Nat
namespace SI
instance : ToString SI := ⟨fun _ => ""⟩
end SI
syntax (name := SI.free_name) "zzsifree" : term
#check (zzsifree)
syntax (name := SI.instToString) "zzsiinst" : term
#check (zzsiinst)
