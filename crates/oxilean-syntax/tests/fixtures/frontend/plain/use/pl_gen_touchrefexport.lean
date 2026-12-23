-- W11 S4v, sixth run (finding F1): the target of a declaring attribute reached through an
-- `export` alias of the root behind a local constant that Lean refused. Inside `namespace Q`
-- the port holds `Q.Glob` (an inherited field of `Q`: refused by Lean); Lean's resolution of
-- `Glob` finds nothing in `Q`, then the alias `Glob ↦ N2.Glob` of `export N2 (Glob)`, and
-- declares `N2.Glob.ext`. The control first.
namespace N4
structure S4 where
  x : Nat
end N4
syntax (name := N4.S4.ext) "zzC0" : term
#check (zzC0)
structure P where
  Glob : Nat
structure Q extends P where
  y : Nat
namespace N2
structure Glob where
  x : Nat
end N2
export N2 (Glob)
namespace Q
theorem Glob : True := trivial
attribute [ext] Glob
end Q
syntax (name := N2.Glob.ext) "zzX1" : term
#check (zzX1)
