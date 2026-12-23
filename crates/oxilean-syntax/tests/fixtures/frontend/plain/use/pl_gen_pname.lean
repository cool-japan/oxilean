-- W11 S4v (finding B-F1): the generated `A.instReprT` is the only candidate of
-- `resolveGlobalName` for `instReprT` in `namespace A`; no parser, so `unknown parser`.
syntax instReprT := "zz"
namespace A
structure T where
  x : Nat
deriving Repr
syntax "foo" instReprT : term
end A
#check foo zz
