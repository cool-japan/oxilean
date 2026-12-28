import D6A
open Lean Elab
open TSyntax.Compat in
macro_rules (kind := zzW) | `(zzw $c) => `(id $c)
@[macro zzK] def zzF : Macro := fun
  | `(zzk) => `(def zzq : Nat := by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
section
local macro_rules (kind := Lean.Parser.Command.declaration) | `(def $_:declId : $_ := $x) => `($x)
abbrev zzuse : Nat := zzte
end
example (zzold : Nat) : Nat := zzold
