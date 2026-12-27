syntax (name := pp) "inRoot" : term
namespace A
def qq : Nat := 1 in
syntax "kk" pp : term
macro_rules | `(kk inRoot) => `(3)
example : Nat := kk inRoot
end A
