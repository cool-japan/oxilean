-- W11 S4t (group R3, the narrowing of rule (a)): a component right below a constant of the file
-- that starts with an uppercase letter and is no written `where` / `let rec` / parent name is no
-- generator's (every suffix the generators append starts with a lowercase letter or `_`), so
-- the conclusions from its absence are Lean's: `syntax (name := S.Free)` registers, and
-- `open Other N` inside `namespace S` is dropped whole ('unknown namespace').
structure S where
  x : Nat
def S.f (n : Nat) : Nat := Go n
where Go (k : Nat) : Nat := k
namespace N
scoped syntax "zzfreen" : term
end N
syntax (name := S.Free) "zzfree" : term
#check zzfree
namespace S
open Other N
#check zzfreen
end S
-- a written `where` name: Lean declared `S.f.Go`, the syntax is refused and `zzgo` is no token.
syntax (name := S.f.Go) "zzgo" : term
#check zzgo
