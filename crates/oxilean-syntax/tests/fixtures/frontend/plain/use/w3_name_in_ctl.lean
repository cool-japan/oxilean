syntax (name := pp) "inRoot" : term
namespace A
syntax (name := qq) "inA" : term in
syntax "kk" pp : term
macro_rules | `(kk inRoot) => `(3)
example : Nat := kk inRoot
end A
