import Lean
section
open Lean Parser
namespace A
def zzp : Parser := leading_parser "zzina"
macro "zzm1" : command => `(@[term_parser] def zzd : Parser := leading_parser "zzk1 " >> zzp)
zzm1
example : Nat := zzk1 zzina
macro "zzm3" : command => `(@[term_parser] def X.zzp : Parser := leading_parser "zzk3 " >> zzp)
zzm3
example (zzk3 : Nat) : Nat := zzk3
