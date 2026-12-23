-- A constant a `syntax` command names itself: `open N hiding termFoo` finds `N.termFoo`.
namespace N
syntax "foo" : term
namespace Sub
scoped syntax "zzq" : term
end Sub
end N
namespace M
namespace Sub2
scoped syntax "zzr" : term
end Sub2
end M
open N hiding termFoo
open Sub
macro_rules | `(zzq) => `(5)
example : Nat := zzq
-- Control: a name that is no constant; `M` stays closed.
#guard_msgs (drop error) in
open M hiding termNone
#guard_msgs (drop error) in
open Sub2
example (zzr : Nat) : Nat := zzr
