import Lean
open Lean.Parser.Command.InternalSyntax
section
open Nat in end_local_scope 2
local notation "zzold" => Nat
end
example (zzold : Nat) : Nat := zzold
