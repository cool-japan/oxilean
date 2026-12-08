import Lean
-- The command `with_weak_namespace` of the toolchain, a second parser of the same text (as
-- Mathlib's `Mathlib/Util/WithWeakNamespace.lean` adds), and how Lean elaborates the choice node
-- the two make (toolchain only).
open Lean Elab Command in
elab "#ctx" : command => do
  let s ← getScope
  logInfo m!"ns={s.currNamespace} depth={(← get).scopes.length} opens={s.openDecls.map toString}"
open Lean Elab Command in
elab "#isns " n:ident : command => do
  logInfo m!"isNamespace {n.getId} = {(← getEnv).isNamespace n.getId}"
open Lean Elab Command in
elab "#kinds " s:str : command => do
  match Parser.runParserCategory (← getEnv) `command s.getString with
  | .ok stx =>
    let alts := if stx.isOfKind choiceKind then stx.getArgs.map (·.getKind) else #[]
    logInfo m!"kind {stx.getKind} alternatives {alts} args {stx.getArgs.map (·.getKind)}"
  | .error e => logInfo m!"error {e}"
-- 1. the toolchain's own parser
#kinds "with_weak_namespace A.B #ctx"
with_weak_namespace A.B #ctx
#ctx
#isns A.B
namespace N
with_weak_namespace _root_.R #ctx
with_weak_namespace S #ctx
end N
#isns R
#isns N.S
-- 2. a second parser of the same text, of the kind Mathlib's `Mathlib/Util/WithWeakNamespace.lean`
-- adds (`Lean.Elab.Command.commandWith_weak_namespace__`); its elaborator hands the command to the
-- toolchain's elaborator of `with_weak_namespace` (the same effect; no function body copied)
namespace Lean.Elab.Command
elab "with_weak_namespace " ns:ident cmd:command : command => do
  elabCommand (← `(Lean.Parser.Command.withWeakNamespace| with_weak_namespace $ns:ident $cmd))
end Lean.Elab.Command
#kinds "with_weak_namespace C #ctx"
with_weak_namespace C #ctx
#ctx
#isns C
-- 2b. a third parser of the same text, without an elaborator: the first alternative now
syntax (name := wwnX) "with_weak_namespace " ident command : command
#kinds "with_weak_namespace D #ctx"
with_weak_namespace D #ctx
#ctx
#isns D
-- 3. a choice whose first alternative has no elaborator: the second is not tried
syntax (name := cA) "#cc " ident : command
syntax (name := cB) "#cc " ident : command
open Lean Elab Command in
@[command_elab cA] def elabA : CommandElab := fun stx => logInfo m!"A {stx[1].getId}"
#kinds "#cc x"
#cc x
-- 3'. the first alternative with an elaborator
syntax (name := cE) "#ce " ident : command
syntax (name := cF) "#ce " ident : command
open Lean Elab Command in
@[command_elab cE] def elabE : CommandElab := fun stx => logInfo m!"E {stx[1].getId}"
open Lean Elab Command in
@[command_elab cF] def elabF : CommandElab := fun stx => logInfo m!"F {stx[1].getId}"
#kinds "#ce z"
#ce z
-- 4. a choice whose first alternative's elaborator throws `unsupportedSyntax`
syntax (name := cC) "#cd " ident : command
syntax (name := cD) "#cd " ident : command
open Lean Elab Command in
@[command_elab cC] def elabC : CommandElab := fun stx => logInfo m!"C {stx[1].getId}"
open Lean Elab Command in
@[command_elab cD] def elabD : CommandElab := fun _ => throwUnsupportedSyntax
#kinds "#cd y"
#cd y
