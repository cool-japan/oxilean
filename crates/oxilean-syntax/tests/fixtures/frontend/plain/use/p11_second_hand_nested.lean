import Lean
namespace Nt13
syntax zzst13 := "zzinat13"
namespace Nt13
syntax zzst13 := "zzinbt13"
end Nt13
syntax "zzkat13 " Nt13.zzst13 : term
syntax "zzkbt13 " zzst13 : term
end Nt13
example : Nat := zzkbt13 zzinat13
example : Nat := zzkbt13 zzinbt13
