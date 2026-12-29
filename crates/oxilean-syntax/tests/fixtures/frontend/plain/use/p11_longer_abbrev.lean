import Lean
namespace Nlo2
syntax zzblo2.rename := ident " zztlo2 " ident
syntax zzblo2.erase := "-" ident
syntax zzblo2.prefix := &"as_prefix " ident
syntax zzblo2 := zzblo2.prefix <|> zzblo2.rename <|> zzblo2.erase
syntax "zzklo2 " "(" zzblo2,+ ")" : term
macro_rules
  | `(zzklo2 ($_:zzblo2,*)) => `(0)
example : Nat := zzklo2 (a zztlo2 b, -c, as_prefix d)
end Nlo2
example (zztlo2 : Nat) : Nat := zztlo2
