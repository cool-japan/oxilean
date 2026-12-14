-- W11 S4t (A-F2, probe P1Names.lean): the auxiliary function `instReprS.repr`
-- (`Lean/Elab/Deriving/Repr.lean:103-105`) registers the namespace `instReprS`; `open instReprS N` is
-- accepted by Lean and N's scoped token is active.
structure S where
  x : Nat
deriving Repr
namespace N
scoped syntax "zzscoped" : term
end N
open instReprS N
#check zzscoped
