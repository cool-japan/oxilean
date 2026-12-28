import Lean
open Lean
syntax (name := zzR) "zzr " command : term
macro_rules | `(zzr @[$a:attrInstance] def $x:ident : $t:term := $v:term) => `(let rec @[$a:attrInstance] $x:ident : $t := $v; 1)
macro (name := X.quot) "zzq " c:command : term => `(zzr $c)
macro "zzp" : term => `(zzq @[term_parser] def zzP : Lean.Parser.Parser := Lean.Parser.symbol "zzold")
def zzuse : Nat := zzp
example (zzold : Nat) : Nat := zzold
