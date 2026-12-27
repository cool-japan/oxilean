syntax (name := pp) "inRoot" : term
namespace N
syntax (name := pp) "inN" : term
end N
namespace A
macro_rules | `(export N (pp)) => `(def yy := 1) in
export N (pp)
syntax "kk" pp : term
macro_rules | `(kk inRoot) => `(3)
example : Nat := kk inRoot
end A
