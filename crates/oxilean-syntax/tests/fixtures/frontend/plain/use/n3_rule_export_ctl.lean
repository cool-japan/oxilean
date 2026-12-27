syntax (name := pp) "inRoot" : term
namespace N
syntax (name := pp) "inN" : term
end N
namespace A
macro_rules | `(export N (qq)) => `(def yy := 1) in
export N (pp)
syntax "kk" pp : term
macro_rules | `(kk inN) => `(3)
example : Nat := kk inN
end A
