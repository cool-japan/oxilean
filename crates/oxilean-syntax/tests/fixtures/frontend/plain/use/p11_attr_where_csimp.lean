import Lean
open Lean Parser
def zzpCcb15 : Parser := ident
def zzpDcb15 : Parser := ident >> ident
set_option Elab.async false in
theorem zzocb15 : @zzpDcb15 = @zzpDcb15 := rfl
where
  @[csimp] zzccb15 : @zzpCcb15 = @zzpDcb15 := sorry
def zzpUcb15 : Parser := zzpCcb15
syntax "csusecb15 " zzpUcb15 : term
#check csusecb15 a
example : Nat := 1
