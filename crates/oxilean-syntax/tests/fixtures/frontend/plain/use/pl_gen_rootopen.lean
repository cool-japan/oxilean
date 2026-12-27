-- `syntax (name := _root_.X.y)` inside `namespace A` adds no namespace `A._root_.X`: `open _root_.X` is the root's.
namespace X
scoped syntax "zzq" : term
end X
namespace A
syntax (name := _root_.X.y) "zza" : term
open _root_.X
macro_rules | `(zzq) => `(5)
example : Nat := zzq
end A
