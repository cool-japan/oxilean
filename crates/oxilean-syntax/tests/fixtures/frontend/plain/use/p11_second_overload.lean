import Lean
syntax zzra6 := "zzinr6"
namespace Ar6
def zzra6 : Nat := 0
end Ar6
open Ar6 in
syntax "zzkr6 " (_root_.zzra6)? sepBy(_root_.zzra6, ",") : term
example (zzkr6 : Nat) : Nat := zzkr6
