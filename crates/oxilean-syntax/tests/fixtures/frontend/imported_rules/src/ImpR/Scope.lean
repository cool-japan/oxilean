import Lean
open Lean

-- Templates whose expansions declare hygienic kinds (step S4d, entry 1): the scope number of
-- an importer's nested use and of a use under `… in` is the importer's `nextMacroScope`.
namespace ImpS

macro "imp_inner" : command => `(syntax (name := kki) "toki" : term)
macro "imp_outer" : command => `(imp_inner)
macro "imp_direct" : command => `(syntax (name := kkd) "tokd" : term)
-- `initialize` before a `syntax (name := k)` in one expansion: both take the expansion's scope.
macro "imp_init" : command => `(initialize kkx : IO.Ref Nat ← IO.mkRef 0
  syntax (name := kkn) "tokn" : term)

end ImpS
