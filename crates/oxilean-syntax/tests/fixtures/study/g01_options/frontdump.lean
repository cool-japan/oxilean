/-
w7b-engine-gaps: run Lean's own frontend loop (`Lean.Elab.IO.processCommands`, which parses every
command with `{ env, options := scope.opts, currNamespace, openDecls }` of the current scope,
Elab/Frontend.lean:64-77) over a test file and report, per command, how each doc comment body was
parsed. This is the frontend's behaviour, not a re-implementation.

usage: lean --run w7/lean/gaps/frontdump.lean <file.lean> [-D name=value]...
Output per command:  CMD <line> <kind>
  then for each docComment / moduleDoc node, in tree order:  DOC <kind> <VERSO|PLAIN> <first 40 chars>
  then `TREE <canonical tree>` when the command contains `#w7tree` in a comment after it is not needed;
  error messages:  MSG <line>:<col> <severity> <text>
-/
import Lean
open Lean Elab

partial def docs (stx : Syntax) (acc : Array String) : Array String :=
  match stx with
  | .node _ k args =>
    let acc :=
      if k == ``Lean.Parser.Command.docComment || k == ``Lean.Parser.Command.moduleDoc then
        let verso := args.any (·.isOfKind ``Lean.Parser.Command.versoCommentBody)
        let txt := (stx.reprint.getD "").replace "\n" "⏎"
        acc.push s!"DOC {k} {if verso then "VERSO" else "PLAIN"} {(txt.take 60).toString}"
      else acc
    args.foldl (fun a c => docs c a) acc
  | _ => acc

def main (args : List String) : IO UInt32 := do
  let (file, rest) ← match args with
    | f :: r => pure (f, r)
    | _ => throw <| IO.userError "usage: frontdump <file.lean> [-D name=value]..."
  initSearchPath (← findSysroot)
  let mut opts : Options := ({} : Options).setBool `Elab.async false
  let mut r := rest
  while true do
    match r with
    | "-D" :: kv :: r' =>
      match kv.splitOn "=" with
      | [k, v] =>
        let dv : DataValue := if v == "true" then .ofBool true else if v == "false" then .ofBool false
          else match v.toNat? with | some n => .ofNat n | none => .ofString v
        opts := opts.insert k.toName dv
      | _ => throw <| IO.userError "bad -D"
      r := r'
    | _ => break
  let input ← IO.FS.readFile file
  let ictx := Parser.mkInputContext input file
  let (header, pstate, hmsgs) ← Parser.parseHeader ictx
  unsafe enableInitializersExecution
  let (env, msgs) ← processHeader header opts hmsgs ictx (leakEnv := true)
  let cmdState := Command.mkState env msgs opts
  let s ← IO.processCommands ictx pstate cmdState
  let st := s.commandState
  for cmd in s.commands do
    let pos := ictx.fileMap.toPosition (cmd.getPos?.getD 0)
    IO.println s!"CMD {pos.line} {cmd.getKind}"
    for d in docs cmd #[] do IO.println s!"  {d}"
  for m in st.messages.toList do
    let sev := match m.severity with | .error => "error" | .warning => "warning" | .information => "info"
    IO.println s!"MSG {m.pos.line}:{m.pos.column} {sev} {(← m.data.toString).replace "\n" "⏎"}"
  return 0
