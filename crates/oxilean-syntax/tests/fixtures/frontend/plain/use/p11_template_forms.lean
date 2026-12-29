import Lean
namespace N6
syntax instReprS := "zzin6"
namespace A
structure S where
  x : Nat
  deriving Repr
macro "zzm61" : command => `(syntax "zzk61 " instReprS : term)
end A
end N6
zzm61
example (zzk61 : Nat) : Nat := zzk61
namespace N7
def instReprS : Lean.Parser.Parser := leading_parser "zzin7"
namespace A
structure S where
  x : Nat
  deriving Repr
macro "zzm71" : command => `(@[term_parser] def zzd : Lean.Parser.Parser := leading_parser "zzk71 " >> instReprS)
end A
zzm71
end N7
example (zzk71 : Nat) : Nat := zzk71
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
macro "zzm3" : command => `(@[term_parser] def X.zzp : Parser := leading_parser "zzk3 " >> zzp)
zzm3
example (zzk3 : Nat) : Nat := zzk3
def zzfP (p : Parser) : Parser := p
def zzfP.parenthesizer (p : Lean.PrettyPrinter.Parenthesizer) : Lean.PrettyPrinter.Parenthesizer := p
def zzfP.formatter (p : Lean.PrettyPrinter.Formatter) : Lean.PrettyPrinter.Formatter := p
macro "zzmal" : command => `(initialize register_parser_alias "zzfa" zzfP)
zzmal
initialize register_parser_alias "zzfb" zzfP
end A
end
notation (name := num.antiquot) "zza" "zzb" "zzc" => Nat.zero
syntax:60 "zzk8 " term : term
example (zzk8 : Nat) : Nat := zzk8
