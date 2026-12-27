syntax (name := pp) "inRoot" : term
namespace N
syntax (name := qq) "inN" : term
end N
namespace A
export N (qq) in
syntax "kk" pp : term
macro_rules | `(kk inRoot) => `(3)
example : Nat := kk inRoot
end A
