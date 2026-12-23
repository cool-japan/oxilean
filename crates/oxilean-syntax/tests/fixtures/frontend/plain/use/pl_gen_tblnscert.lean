-- W11 S4v, seventh run (found in its review): a CERTAIN hit reached through an entry of the
-- port's open table that Lean does not have. `structure Simp` inside `namespace Meta` is
-- refused by Lean (a field written twice), so `Meta.Simp` is no namespace and `open Simp
-- (Config)` opens the root `Simp.Config`; the port holds `Meta.Simp`, whose `Config` its
-- resolution finds as the toolchain's `Lean.Meta.Simp.Config` (through `open Lean`). So `R`
-- inherits `Glob` in Lean. Control: `R0.Other` (a toolchain parent, nothing else asked)
-- registers; `Meta.R.Other` (accepted by Lean) stands after the refused name.
open Lean
structure R0 extends Lean.Meta.Simp.Config where
  y0 : Nat
syntax (name := R0.Other) "zzC0" : term
#check (zzC0)
structure Simp.Config where
  Glob : Nat
namespace Meta
structure Simp where
  a : Nat
  a : Nat
open Simp (Config)
structure R extends Config where
  y : Nat
end Meta
syntax (name := Meta.R.Glob) "zzA1" : term
#check (zzA1)
syntax (name := Meta.R.Other) "zzC1" : term
#check (zzC1)
#check @Meta.R.toConfig
