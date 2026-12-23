-- W11 S4v (second run, point 3): a refused definition with a `where` auxiliary. The second
-- `def f` is refused before its body is elaborated: `f.g` is never declared.
def f : Nat := 1
def f : Nat := g where g : Nat := 2
syntax (name := f.g) "zzfg" : term
#check (zzfg)
