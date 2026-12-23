-- W11 S4v, sixth run: the parent of `structure N.B extends C` is resolved inside `namespace N`
-- (`expandDeclNamespace?`, `Lean/Elab/Declaration.lean:90-100,150-158`), and `N.C` of the file
-- is the only candidate at every stage of Lean's resolution (no root `C`), so the record of
-- `N.B` is made: `N.B.x` and a free name register, the inherited field `N.B.y` is refused.
-- (`pl_gen_parentsns` has a root `C` as a second candidate and gets no record since this run.)
namespace N
structure C where
  y : Nat
end N
structure N.B extends C where
  b : Nat
syntax (name := N.B.x) "tokNd" : term
#check (tokNd)
syntax (name := N.B.free_name) "tokNe" : term
#check (tokNe)
syntax (name := N.B.y) "tokNf" : term
#check (tokNf)
