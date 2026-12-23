-- `with_decl_name% ?Yed.In e` names below the current namespace, which a namespaced declaration
-- opens: `A.B.Yed.In.go` registers the namespace `A.B.Yed`, and `open Yed N` opens both.
namespace N
scoped syntax "zzN" : term
macro_rules | `(zzN) => `(3)
end N
namespace A
def B.f : Nat := with_decl_name% ?Yed.In (let rec go : Nat → Nat := fun n => n; go 1)
#check @A.B.Yed.In.go
namespace B
section
open N
example : Nat := zzN
end
open Yed N
example : Nat := zzN
end B
end A
