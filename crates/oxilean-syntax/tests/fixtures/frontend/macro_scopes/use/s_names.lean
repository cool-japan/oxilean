-- The hygienic names Lean gives the kinds of the other fixtures' shapes, listed by an `#eval`.
import Lean
macro "inner_a" : command => `(syntax (name := kka) "toka" : term)
macro "outer_a" : command => `(inner_a)
macro "inner3" : command => `(syntax (name := kk3) "tok3" : term)
macro "mid3" : command => `(inner3)
macro "outer3" : command => `(mid3)
macro "inner_b" : command => `(syntax (name := kkb) "tokb" : term)
macro "outer_b" : command => `(inner_b)
macro "inner_m" : command => `(syntax (name := kkm) "tokm" : term)
macro "two_then" : command => `(open Nat
inner_m)
macro "inner_l" : command => `(syntax (name := kkl) "tokl" : term)
macro "leaf_then" : command => `(def zzq := 1
inner_l)
syntax "two_r" : command
macro_rules | `(two_r) => `(syntax (name := kkr) "tokr" : term)
macro_rules | `(two_r) => Lean.Macro.throwUnsupported
outer_a
outer3
open Nat in outer_b
two_then
leaf_then
two_r
open Lean Elab Command in
#eval show CommandElabM Unit from do
  let env ← getEnv
  let ns := env.constants.foldStage2 (fun acc n _ => if n.eraseMacroScopes.toString.startsWith "kk" then acc.push n else acc) (#[] : Array Lean.Name)
  for n in ns.qsort (fun a b => a.toString < b.toString) do logInfo m!"{n}"
