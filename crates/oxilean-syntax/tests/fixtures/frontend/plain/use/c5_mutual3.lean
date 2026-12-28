import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
syntax (name := zzW) "zzw " command : term
open TSyntax.Compat in
macro_rules (kind := zzW) | `(zzw $c) => `(id $c)
syntax (name := zzD) "zzdef " Lean.Parser.Command.declId : command
@[macro zzD] def zzG : Macro := fun
  | `(zzdef $x:declId) => `(def $x:declId := zzw zzk)
  | _ => Macro.throwUnsupported
@[macro zzK] def zzF : Macro := fun
  | `(zzk) => `(by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1)
  | _ => Macro.throwUnsupported
mutual
zzdef zza
def zzb : Nat := 1
end
example (zzold : Nat) : Nat := zzold
