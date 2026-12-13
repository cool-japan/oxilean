import Lean
open Lean

-- Templates of `macro` commands that importers instantiate (step S4c, entry 1 (b)).
namespace ImpT

-- The shape of Aesop's `declare_aesop_exception` (`Aesop/Exception.lean`): a scoped macro whose
-- expansion is several commands, with `$(quote $ `NS ++ x.getId)`, `initialize` and a `def` with
-- match arms.
scoped macro "decl_exc" excName:ident idName:ident testName:ident : command =>
  `(initialize $idName : InternalExceptionId ←
      Lean.registerInternalExceptionId $(quote $ `ImpT ++ excName.getId)

    def $excName : Exception :=
      .internal $idName

    def $testName : Exception → Bool
      | .internal id _ => id == $idName
      | _ => false)

-- A scoped macro whose expansion declares a notation (the parser state changes).
scoped macro "mk_tn" : command => `(notation "zzt" => (7 : Nat))

end ImpT

-- A global macro whose expansion is a command of another imported macro (nested).
macro "mk_inner" : command => `(notation "zzo" => (8 : Nat))
macro "mk_outer" : command => `(mk_inner)
