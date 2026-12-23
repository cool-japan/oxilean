-- W11 S4v (finding B-F1, control): without the deriving the root abbreviation is found.
syntax instReprT := "zz"
namespace A
structure T where
  x : Nat
syntax "foo" instReprT : term
end A
#check foo zz
