import Lean
open Lean Elab
syntax (name := zzK) "zzk" : command
def zzG : Macro := fun _ => `(notation "zzold" => 0)
@[term_parser] def zzP : Parser.Parser := Parser.leadingNode `X.simp Parser.maxPrec (Parser.symbol "zzt " >> Parser.termParser)
namespace Q
scoped macro_rules (kind := X.simp) | `(zzt $x) => `($x)
end Q
syntax (name := X.simp) "zzt " attr : attr
macro "zzmk " k:ident : term => `(let rec @[zzt macro $k] zzF : Macro := zzG; 1)
open Q
def zzuse : Nat := zzmk zzK
zzk
example (zzold : Nat) : Nat := zzold
