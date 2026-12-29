import Lean
namespace N
local syntax (name := L1.c) "zzl1" : term
macro "zzm1" : command => `(local notation (name := L2.c) "zzl2" => 1)
zzm1
macro "zzm2" : command => `(scoped notation (name := L3.c) "zzl3" => 1)
zzm2
private def L4.x := 1
macro "zzm5" : command => `(private def L5.x := 1)
zzm5
macro "zzm7" : command => `(structure L7.S where (a : Nat))
zzm7
theorem L9._b : True := trivial
scoped syntax (name := X.c) "zznx" : term
end N
scoped syntax (name := X.c) "zzrx" : term
namespace N.X
scoped syntax "zznxi" : term
end N.X
