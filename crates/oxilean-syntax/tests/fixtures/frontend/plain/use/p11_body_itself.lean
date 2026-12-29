import Lean
section
open Lean Parser
namespace A
def zzp : Parser := leading_parser "zzina"
macro "zzm1" : command => `(@[term_parser] def zzd : Parser := leading_parser "zzk1 " >> zzp)
zzm1
example : Nat := zzk1 zzina
macro "zzm2" : command => `(@[term_parser] def zzp : Parser := leading_parser "zzk2 " >> zzp)
zzm2
example (zzk2 : Nat) : Nat := zzk2
