import Lean
open Lean
macro "zzm" : command => `(notation "zza" => 0)
zzm
example (zza : Nat) : Nat := zza
syntax (name := zzR) "zzr" : term
macro_rules | `(zzr) => `(1)
notation "zzb" => zzr
example (zzb : Nat) : Nat := zzb
register_option zz.opt : Bool := { defValue := true, descr := "d" }
infixl:65 " zzp " => Nat.add
example (zzp : Nat) : Nat := zzp
open Nat in
notation "zzc" => 0
example (zzc : Nat) : Nat := zzc
mutual
def zzE : Nat → Bool | 0 => true | n+1 => zzO n
def zzO : Nat → Bool | 0 => false | n+1 => zzE n
end
def ZzN.zzD : Nat := 1
example : ZzN.zzD = 1 := rfl
