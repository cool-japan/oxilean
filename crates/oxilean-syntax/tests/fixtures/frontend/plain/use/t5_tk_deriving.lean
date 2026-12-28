import Lean
open Lean Elab
@[macro Lean.Parser.Command.declaration] def zzF : Macro := fun
  | `(command| instance : Inhabited $_ := $_) => `(notation "zzold" => 5)
  | _ => Macro.throwUnsupported
inductive ZzE | a deriving Inhabited
example (zzold : Nat) : Nat := zzold
