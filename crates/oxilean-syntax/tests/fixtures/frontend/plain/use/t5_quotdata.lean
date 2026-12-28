import Lean
open Lean Elab
declare_syntax_cat zzc
syntax "zzi " term : zzc
namespace ZzN
declare_syntax_cat Zz.zzd
syntax "zzj " term : Zz.zzd
end ZzN
def zzq1 : MacroM Syntax := `(zzc| zzi (by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1))
def zzq2 : MacroM Syntax := `(zzd| zzj (by_elab do Lean.Parser.addToken "zzold" .global; return Lean.mkNatLit 1))
notation "zznew" => 5
example (zzold : Nat) : Nat := zzold
example (zznew : Nat) : Nat := zznew
