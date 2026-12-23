-- W11 S4v, seventh run (found in its review): a CERTAIN hit reached through an `export` alias
-- Lean does not have. `structure Simp` inside `namespace Meta` is refused by Lean (a field
-- written twice), so `export Simp (Config)` finds no namespace and adds no alias: `R` extends
-- the root `Config`. The port's alias `Meta.Config` (to the toolchain's
-- `Lean.Meta.Simp.Config`, found through `open Lean`) hides the root one. Control: `R0.Other`
-- (a parent written in full) registers; `Meta.R.Other` stands after the refused name.
open Lean
structure R0 extends Lean.Meta.Simp.Config where
  y0 : Nat
syntax (name := R0.Other) "zzC0" : term
#check (zzC0)
structure Config where
  Glob : Nat
namespace Meta
structure Simp where
  a : Nat
  a : Nat
export Simp (Config)
structure R extends Config where
  y : Nat
end Meta
syntax (name := Meta.R.Glob) "zzA1" : term
#check (zzA1)
syntax (name := Meta.R.Other) "zzC1" : term
#check (zzC1)
#check @Meta.R.toConfig
