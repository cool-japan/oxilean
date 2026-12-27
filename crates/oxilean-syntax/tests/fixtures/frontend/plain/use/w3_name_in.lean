syntax (name := pp) "inRoot" : term
namespace A
syntax (name := pp) "inA" : term in
syntax "kk" pp : term
macro_rules | `(kk inA) => `(3)
example : Nat := kk inA
end A
