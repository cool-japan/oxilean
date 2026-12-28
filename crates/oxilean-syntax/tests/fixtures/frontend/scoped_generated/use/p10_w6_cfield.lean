import Lean
macro "zzmk " c:ident : command => `(inductive zzE where
    | $c:ident (a : Nat)
  with
    @[computed_field] zzhash : zzE → Nat
      | _ => 0)
namespace zzN
zzmk zzc
end zzN
@[term_parser] def zzN : Lean.Parser.Parser := leading_parser "zzk55"
example (zzk55 : Nat) : Nat := zzk55
