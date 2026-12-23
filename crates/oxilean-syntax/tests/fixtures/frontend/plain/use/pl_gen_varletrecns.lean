-- The `let rec Nq.go` of a `variable` binder is the root constant `Nq.go` and registers `Nq`.
namespace Foo
scoped syntax "zzq" : term
end Foo
section
variable (x : Fin (let rec Nq.go : Nat → Nat := fun n => n; Nq.go 1))
def dx : Nat := x.val
end
open Nq Foo
macro_rules | `(zzq) => `(5)
example : Nat := zzq
