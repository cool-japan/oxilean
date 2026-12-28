import Lean
open Lean.Parser.Command.InternalSyntax
macro "zzkeep" : command => `(end_local_scope 1)
section
zzkeep
local notation "zzold" => Nat
end
example (zzold : Nat) : Nat := zzold
