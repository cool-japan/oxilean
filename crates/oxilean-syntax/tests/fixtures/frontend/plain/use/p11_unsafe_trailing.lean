import Lean
section
open Lean Parser
unsafe def zzgrf32 : TrailingParser := trailing_parser " zzirf32"
@[term_parser] def zzbrf32 : TrailingParser := trailing_parser " zzkrf32 " >> zzgrf32
end
example (zzkrf32 : Nat) : Nat := zzkrf32
