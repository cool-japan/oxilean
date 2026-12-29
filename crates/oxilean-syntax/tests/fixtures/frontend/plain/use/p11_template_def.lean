import Lean
section
open Lean Parser
macro "zzmd " n:ident : command => `(def $n : Parser := leading_parser "zzin2")
end
zzmd zzq
syntax "zzkd " zzq : term
example (zzkd : Nat) : Nat := 0
