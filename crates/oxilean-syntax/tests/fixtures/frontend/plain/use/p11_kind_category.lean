import Lean
namespace N
declare_syntax_cat N.N.Y
macro (name := N.Y.quot) "zzk11" : command => `(notation "zzold11" => 0)
zzk11
end N
example (zzold11 : Nat) : Nat := zzold11
