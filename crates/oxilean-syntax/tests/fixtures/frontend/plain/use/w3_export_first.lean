syntax (name := pp) "inRoot" : term
namespace N
syntax (name := pp) "inN" : term
end N
namespace A
export N (pp) in
syntax "kk" pp : term
macro_rules | `(kk inN) => `(3)
example : Nat := kk inN
end A
