import Lean
open Lean Elab Command

-- A command macro (finding A-F1, probe W11RA of the S4b review): its expansion declares a notation.
macro "mk_zzz" : command => `(notation "zzz" => (1 : Nat))

-- A command elaborated by Lean code (class 3).
syntax "mk_e" : command
elab_rules : command
  | `(mk_e) => pure ()

-- A command with no macro and no elaborator.
syntax "mk_none" : command

-- A command whose only rule is local: not exported.
syntax "mk_loc" : command
local macro_rules
  | `(mk_loc) => `(notation "zzl" => (3 : Nat))

-- A command whose rule is scoped in the namespace `ImpR`.
syntax "mk_sc" : command
namespace ImpR
scoped macro_rules
  | `(mk_sc) => `(notation "zzs" => (4 : Nat))
end ImpR
