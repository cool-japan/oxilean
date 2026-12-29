import Lean
namespace Lean.Parser.Category
macro "zzmk" : command => `(
  declare_syntax_cat zzcat
  @[term_parser] def zzcat : Lean.Parser.Parser := leading_parser "zzk80")
zzmk
example (zzk80 : Nat) : Nat := 0
end Lean.Parser.Category
namespace ZzP
macro "zzab" : command => `(
  syntax _root_.ZzP.zzabbr := "zzx"
  @[term_parser] def zzabbr : Lean.Parser.Parser := leading_parser "zzk81")
zzab
example (zzk81 : Nat) : Nat := 0
end ZzP
