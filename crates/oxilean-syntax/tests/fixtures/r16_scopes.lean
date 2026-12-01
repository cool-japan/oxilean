import Lean
open Lean Elab Command in
elab "#ctx" : command => do
  let s ← getScope
  logInfo m!"ns={s.currNamespace} depth={(← get).scopes.length} opens={s.openDecls.map toString}"
open Lean Elab Command in
elab "#isns " n:ident : command => do
  logInfo m!"isNamespace {n.getId} = {(← getEnv).isNamespace n.getId}"
open Lean Elab Command in
elab "#opt " n:ident : command => do
  logInfo m!"option {n.getId} = {repr ((← getScope).opts.find n.getId)}"
-- an invalid scope (a numeric component in the middle): nothing is added
open Lean in
macro "mkns" : command => `(namespace $(mkIdent (Name.mkStr (Name.mkNum `A 1) "B")))
mkns
#ctx
#isns A
#isns B
-- coinductive with a dotted name: no expandNamespacedDeclaration
coinductive CoA._x : Prop where
  | intro : CoA._x → CoA._x
#isns CoA
coinductive CoB.y : Prop where
  | intro : CoB.y → CoB.y
#isns CoB
#isns CoB.y
-- a string gap followed by U+00A0
set_option trace.profiler.output "a\
  b"
#opt trace.profiler.output
set_option trace.profiler.output "a\
 b"
#opt trace.profiler.output
