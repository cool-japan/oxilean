import Lean
section
open Lean Parser
namespace A
def zzp : Parser := leading_parser "zzina"
macro "zzm1" : command => `(@[term_parser] def zzd : Parser := leading_parser "zzk1 " >> zzp)
zzm1
example : Nat := zzk1 zzina
def zzfP (p : Parser) : Parser := p
def zzfP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
def zzfP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
macro "zzmal" : command => `(initialize register_parser_alias "zzfa" zzfP)
zzmal
initialize register_parser_alias "zzfb" zzfP
end A
end
namespace N
syntax (name := num) "zzk4 " term : term
macro_rules (kind := num) | `(zzk4 $x) => `($x)
example : Nat := zzk4 3
end N
syntax (name := hexnum) "zzk5 " term : term
macro_rules (kind := hexnum) | `(zzk5 $x) => `($x)
example : Nat := zzk5 3
example (zzk5 : Nat) : Nat := 0
macro (name := fieldIdx) "zzk6 " x:term : term => `($x)
example : Nat := zzk6 3
example (zzk6 : Nat) : Nat := 0
example (zzk7 : Nat) : Nat := zzk7
notation (name := num.antiquot) "zza" "zzb" "zzc" => Nat.zero
syntax:60 "zzk8 " term : term
example (zzk8 : Nat) : Nat := zzk8
