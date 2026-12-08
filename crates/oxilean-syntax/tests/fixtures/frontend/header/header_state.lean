/-
header_state: real Lean's state after the header of one file, as the command-line frontend
computes it (`Lean.Elab.Frontend`: `Parser.parseHeader`, then `processHeader` with `Elab.async`
off), printed line by line for `tests/frontend_header_lean.rs`:

  MSG\t<error?>\t<line>:<column>\t<first line of the message>   header messages, in order
                                                    (the toolchain's directory written `<sysroot>`)
  MODULE\t<module>\t<hasData>\t<importAll>\t<isExported>\t<irPhases>   `env.header.modules`, in order
  CAT\t<category>                                                    sorted
  TOKEN\t<token>                                                     the token table, sorted
  KIND\t<category>:<kind>                                            every category's kinds, sorted

The token, category and kind lists are computed as `goldparse` (gold-tools-v2) computes its header
record. Run: `lean --run header_state.lean <file.lean>` (one file per process).
-/
import Lean
open Lean Elab

def irPhasesText : IRPhases → String
  | .runtime => "runtime"
  | .comptime => "comptime"
  | .all => "all"

unsafe def main (args : List String) : IO UInt32 := do
  let [path] := args | IO.eprintln "usage: lean --run header_state.lean <file.lean>"; return 2
  -- The toolchain of the running `lean` (`LEAN_SYSROOT` when set, else the directory above the
  -- binary's `bin/`): no `lean` needs to be on the `PATH`.
  let sysroot : System.FilePath ← do
    if let some r ← IO.getEnv "LEAN_SYSROOT" then pure r
    else pure (((← IO.appDir).parent).getD ".")
  initSearchPath sysroot
  let input ← IO.FS.readFile path
  let ictx := Parser.mkInputContext input path
  let (header, _, msgs) ← Parser.parseHeader ictx
  enableInitializersExecution
  let opts : Options := ({} : Options).setBool `Elab.async false
  let (env, msgs) ← processHeader header opts msgs ictx (leakEnv := false) (mainModule := `Probe)
  -- The toolchain's location is written as `<sysroot>` (no absolute path in the fixtures).
  for m in msgs.toList do
    let text := (← m.data.toString).replace sysroot.toString "<sysroot>"
    let first := (text.splitOn "\n").headD ""
    IO.println s!"MSG\t{m.severity == .error}\t{m.pos.line}:{m.pos.column}\t{first}"
  for mod in env.header.modules do
    IO.println s!"MODULE\t{mod.module}\t{mod.hasData}\t{mod.importAll}\t{mod.isExported}\t{irPhasesText mod.irPhases}"
  let st := Parser.parserExtension.getState env
  let cats := (st.categories.foldl (fun acc cat _ => acc.push (toString cat)) #[]).qsort (· < ·)
  for c in cats do IO.println s!"CAT\t{c}"
  for t in (Parser.getTokenTable env).values.qsort (· < ·) do IO.println s!"TOKEN\t{t}"
  let kinds := (st.categories.foldl (fun acc cat c =>
    c.kinds.foldl (fun acc k _ => acc.push (toString cat ++ ":" ++ toString k)) acc) #[]).qsort (· < ·)
  for k in kinds do IO.println s!"KIND\t{k}"
  return 0
