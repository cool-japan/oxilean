-- W11 S4v (the variant reviewer A did not run): a `where` auxiliary `f.termGo` takes the name
-- the generated kind name of `syntax "go" : term` would get in `namespace f`.
def f : Nat := termGo
where termGo := 1
namespace f
syntax "go" : term
end f
#check go
