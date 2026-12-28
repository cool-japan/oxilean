import Lean
open Lean
syntax (name := zzK) "zzk " ident : command
@[macro zzK] def zzF : Macro := fun s => pure (Syntax.setKind s `Lean.Parser.Command.namespace)
zzk ZzN
def zzd := 1
end ZzN
example (zzold : Nat) : Nat := ZzN.zzd
syntax "zzold" : term
example (zzold : Nat) : Nat := zzold
