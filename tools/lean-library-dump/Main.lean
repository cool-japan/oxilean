/-
librarydump: a Lean 4.37 library (a root module such as `Init` or `Std` and everything it imports)
as data for OxiLean (plan `PLAN-elab-core.md`, D7, wave E0 part 1b). `R` below is the root module's
name text (`--root R`).

  librarydump dump --level private --root R --out DIR
      `importModules #[R]` at `OLeanLevel.private` (what a non-module file with `import R`
      sees). Writes DIR/R.ndjson (every safe constant, through the toolchain's LeanExport with
      `exportMData` on; lean4export format 3.1.0), DIR/R.extra.ndjson (pool records the tables
      need beyond the export, numbering continued), DIR/tables.private/*.jsonl, DIR/modules.txt
      and DIR/root-module.txt (the root's name key).
  librarydump dump --level exported --root R --modules DIR/modules.txt --out DIR
      every module of `modules.txt` as a plain `public import` at `OLeanLevel.exported`. Writes
      DIR/R.exported.ndjson, DIR/R.exported.extra.ndjson and DIR/tables.exported/*.jsonl,
      including `visibility.jsonl`; needs the private run's files in DIR (same root).
  librarydump dump --level server --root R --modules DIR/modules.txt --out DIR
      the same import at `OLeanLevel.server` (what the language server gives a module file): the
      tables of the `.olean.server` parts, DIR/tables.server/*.jsonl and DIR/R.server.extra.ndjson
      (pool records continuing the exported export's numbering; its declarations are the exported
      level's, written to DIR/R.server.ndjson, which run.sh compares with the exported export
      byte for byte and removes).

  librarydump dump --level L --root R --base DIR [--base DIR]… …
      a layered dump (RECORDS.md section 3, "Layered dumps"): DIR is the dump directory of a base
      library (its `root-module.txt` and `modules.txt` are read), lowest library first. The
      private level imports the bases' roots and then R; the exported and server levels every
      module of the bases' `modules.txt` and then of `--modules`. The dump holds the modules after
      the bases' (its own) only. Exit 7 when the bases' modules are not the exact prefix of the
      environment's module list.

Further subcommands (one environment each; record shapes in `RECORDS.md`):
  premise, file, hash-vectors, olean-names, pp (wave E0, see the usage text and RECORDS.md 6-9);
  export-names (section 11) and mdata-syntax (section 12) (wave E1, step S2).

The record types: `RECORDS.md`. Exactly one environment per process (an imported environment is
never freed); `run.sh` runs each process under the machine's memory guard.
-/
import LD.Run
import LD.Premise
import LD.File
import LD.Hash
import LD.Pp
import LD.ExportNames
import LD.MdataSyntax
open Lean

def usage : String :=
  "usage: librarydump dump --level private|exported|server --root MODULE [--base DIR]… [--modules FILE] [--no-visibility] --out DIR\n" ++
  "       librarydump premise --src FILE --module NAME --out DIR [-D name=value]…\n" ++
  "       librarydump file --src FILE --out DIR --async true|false [--macro-calls true|false] [--main-module NAME] [-D name=value]…\n" ++
  "       librarydump hash-vectors --out FILE [--texts FILE] [--name-arrays FILE] [--ids-only]\n" ++
  "       librarydump export-names --names FILE --import MODULE [--import MODULE]… [--level private|exported] --out DIR\n" ++
  "       librarydump mdata-syntax --root MODULE [--base DIR]… --out FILE\n" ++
  "       librarydump olean-names --root DIR --out FILE\n" ++
  "       librarydump pp --names FILE --out FILE --import MODULE [--import MODULE]… [--values] [-D name=value]…"

/-- `-D name=value` options (value `true`, `false`, a natural number, or a string). -/
def parseDefs : List String → Array (Name × DataValue)
  | "-D" :: kv :: rest =>
    let more := parseDefs rest
    match kv.splitOn "=" with
    | [k, v] =>
      let dv : DataValue := if v == "true" then .ofBool true else if v == "false" then .ofBool false
        else match v.toNat? with | some m => .ofNat m | none => .ofString v
      #[(k.toName, dv)] ++ more
    | _ => more
  | _ :: rest => parseDefs rest
  | [] => #[]

def main (argv : List String) : IO UInt32 := do
  initSearchPath (← findSysroot)
  let rec get (k : String) : List String → Option String
    | a :: b :: r => if a == k then some b else get k (b :: r)
    | _ => none
  match argv with
  | "dump" :: _ =>
    let some out := get "--out" argv | IO.eprintln "--out DIR required"; return 2
    let level ← match get "--level" argv with
      | some "private" => pure OLeanLevel.private
      | some "exported" => pure OLeanLevel.exported
      | some "server" => pure OLeanLevel.server
      | _ => IO.eprintln "--level private|exported|server required"; return 2
    let some root := get "--root" argv | IO.eprintln "--root MODULE required (the library's root module)"; return 2
    let rec bases : List String → Array System.FilePath
      | "--base" :: d :: r => #[System.FilePath.mk d] ++ bases r
      | _ :: r => bases r
      | [] => #[]
    LD.run { level, root := root.toName, out, modules := (get "--modules" argv).map System.FilePath.mk,
             bases := bases argv,
             visibility := !argv.contains "--no-visibility",
             command := " ".intercalate argv }
  | "premise" :: _ =>
    let some src := get "--src" argv | IO.eprintln "--src FILE required"; return 2
    let some mod := get "--module" argv | IO.eprintln "--module NAME required"; return 2
    let some out := get "--out" argv | IO.eprintln "--out DIR required"; return 2
    LD.Premise.run src mod.toName out (parseDefs argv)
  | "file" :: _ =>
    let some src := get "--src" argv | IO.eprintln "--src FILE required"; return 2
    let some out := get "--out" argv | IO.eprintln "--out DIR required"; return 2
    let async ← match get "--async" argv with
      | some "true" => pure true
      | some "false" => pure false
      | _ => IO.eprintln "--async true|false required (false: the infoview oracle's mode, true: lean -o)"; return 2
    let calls ← match get "--macro-calls" argv with
      | none | some "true" => pure true
      | some "false" => pure false
      | _ => IO.eprintln "--macro-calls true|false"; return 2
    LD.File.run src out ((get "--main-module" argv).map String.toName) (parseDefs argv) async calls
  | "hash-vectors" :: _ =>
    let some out := get "--out" argv | IO.eprintln "--out FILE required"; return 2
    LD.Hash.run out ((get "--texts" argv).map System.FilePath.mk) ((get "--name-arrays" argv).map System.FilePath.mk)
      (argv.contains "--ids-only")
  | "export-names" :: _ =>
    let some names := get "--names" argv | IO.eprintln "--names FILE required"; return 2
    let some out := get "--out" argv | IO.eprintln "--out DIR required"; return 2
    let rec exportImports : List String → Array Name
      | "--import" :: m :: r => #[m.toName] ++ exportImports r
      | _ :: r => exportImports r
      | [] => #[]
    if (exportImports argv).isEmpty then IO.eprintln "--import MODULE required"; return 2
    let level ← match get "--level" argv with
      | none | some "private" => pure OLeanLevel.private
      | some "exported" => pure OLeanLevel.exported
      | _ => IO.eprintln "--level private|exported"; return 2
    LD.ExportNames.run names (exportImports argv) level out
  | "mdata-syntax" :: _ =>
    let some out := get "--out" argv | IO.eprintln "--out FILE required"; return 2
    let some root := get "--root" argv | IO.eprintln "--root MODULE required"; return 2
    let rec syntaxBases : List String → Array System.FilePath
      | "--base" :: d :: r => #[System.FilePath.mk d] ++ syntaxBases r
      | _ :: r => syntaxBases r
      | [] => #[]
    LD.MdataSyntax.run root.toName (syntaxBases argv) out
  | "olean-names" :: _ =>
    let some root := get "--root" argv | IO.eprintln "--root DIR required"; return 2
    let some out := get "--out" argv | IO.eprintln "--out FILE required"; return 2
    LD.OleanNames.run root out
  | "pp" :: _ =>
    let some names := get "--names" argv | IO.eprintln "--names FILE required"; return 2
    let some out := get "--out" argv | IO.eprintln "--out FILE required"; return 2
    let rec imports : List String → Array Name
      | "--import" :: m :: r => #[m.toName] ++ imports r
      | _ :: r => imports r
      | [] => #[]
    if (imports argv).isEmpty then IO.eprintln "--import MODULE required"; return 2
    LD.Pp.run names out (imports argv) (argv.contains "--values") (parseDefs argv)
  | _ => IO.eprintln usage; return 64
