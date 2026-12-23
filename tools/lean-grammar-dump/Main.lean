/-
grammardump: the grammar of a Lean environment as data, in dump format 2.

The format is specified by the documentation of the Rust module `oxilean_syntax::grammar`
(`crates/oxilean-syntax/src/grammar/{mod,records,tree}.rs`); this tool is its writer.

Subcommands (exactly one environment or one source file per process: an imported environment is
never freed, so a process that loops over files grows by a few GB per file):

  grammardump prims  --import Lean --out FILE
      candidate primitives (parser-typed constants of `Lean.Parser.*` written against parser
      functions); `primitives.txt` is the list of the rows classified `primitive`.

  grammardump env    --import M1,M2 --out DIR/<env>.jsonl --prims primitives.txt --tag <env>
                     [--exclude-modules LOWER.modules.txt] [--exclude-records LOWER.jsonl]
                     [--exclude-defs LOWER.defs.txt]
      the environment dump: `<env>.jsonl` and its side files (`.aliases.jsonl`, `.consts.jsonl`,
      `.namespaces.jsonl`, `.mappings.jsonl`, `.modules.txt`, `.tokens.txt`, `.tokens.tsv`,
      `.defs.txt`). `core` is `--import Lean,Lake --tag core`; `mathlib` is
      `--import Mathlib --tag mathlib --exclude-modules core.modules.txt --exclude-records core.jsonl`.
      Prints a report (LEAVES/LEAF/COUNTS/SKIPPED_LOWER_DEF lines). Exit code 3 when a subterm is
      outside the v2 vocabulary (an `expr` leaf would remain): the files are written, but are not
      a valid v2 dump.

  grammardump ptyped --import M1,M2 --out FILE.tsv --prims primitives.txt
                     [--exclude-modules LOWER.modules.txt]
      every parser-typed constant of the environment (type `Parser`, `TrailingParser`,
      `ParserDescr`, `TrailingParserDescr`, or a function type ending in one of them), found
      independently of the dump's walk, with the dump's classification (`GD/PTyped.lean`); the
      check that the dump has a record (or a native-table entry) for each.

  grammardump order  --import M1,M2 --out FILE.tsv --dump DIR/<env>.jsonl [--variant V]
      check (a) of the v2 work: whether (tier, module order, reg_index) of the dump's parser
      records reproduces the order of the entries in Lean's real category tables. V (negative
      controls): `name`, `reverse`, `no_module` replace the rule by a wrong one. Also writes
      `FILE.tsv.real`, the real tables as fingerprints; `order_real.lean` (run by the `lean`
      executable) writes the same listing, and the two must be identical.

  grammardump stokens --import M1,M2 --out FILE.tsv
      check (b): every scoped token entry is a token of a scoped parser entry of the same module
      and namespace (so `<env>.tokens.tsv` needs no scoped column).

  grammardump decls  --import M1,M2 --out DIR/<env> --tag <env> [--exclude-modules LOWER.modules.txt]
      the declarations name resolution reads (`resolveId`, `resolveGlobalName`): every constant
      per module with its `protected` flag and whether the module's exported `.olean` part has it
      (`<env>.declnames.tsv`), and the aliases `export` adds (`<env>.exports.jsonl`). Format in
      `GD/Decls.lean` and the rustdoc of `oxilean_syntax::grammar`. `core` is
      `--import Lean,Lake --tag core`; `mathlib` is
      `--import Mathlib --tag mathlib --exclude-modules core.modules.txt`.

  grammardump file   --src DIR --out DIR --prims primitives.txt [--mode auto|scoped|full]
                     [--force] [--no-mathlib-options] [-D name=value]… [--module NAME]
                     [--exclude-records LOWER.jsonl]… <rel/File.lean>
      the per-file dump of one source file (`<out>/<rel>.jsonl`): what the file itself registers.
      The file's `const` and `namespaces` records are written only by a full-mode run (scoped mode
      replaces declarations by placeholders, so its constants and namespaces are not Lean's); use
      `--mode full` when they are needed.

  grammardump imports --import M1,M2 --out FILE.jsonl [--all-oleans] [--exclude-modules L]
      the import edges of every module as its `.olean` header records them (`ModuleData.imports`
      with `all`, `exported`, `meta`, and `isModule`), one record per module (GD/Imports.lean):
      first the modules of the environment in `env.header.moduleNames` order, then with
      `--all-oleans` every other `.olean` of the toolchain's `lib/lean`, sorted. `core` is
      `--import Lean,Lake --all-oleans --out core.imports.jsonl`; shipped as
      `data/core.imports.jsonl` of the crate.

  grammardump builtintokens --out FILE
      the token table `Lean.Parser.parseHeader` starts from: `getTokenTable` of
      `mkEmptyEnvironment`, which is the builtin token table (the tokens of every builtin parser of
      the toolchain, registered by the module initializers), sorted, one per line. No module is
      imported (`--import` is not read); `parseHeader` adds the tokens of `Module.header` to it
      (`Module.updateTokens`). Shipped as `data/core.builtin-tokens.txt` of the crate.

  grammardump signatures --import M1,M2 --out FILE.jsonl --prims primitives.txt [--exclude-modules L]
      the binders of every constant whose type ends in `Parser` / `TrailingParser`: binder info,
      whether a parameter is a parser or a proof, its printed type, its `optParam` default walked
      in the vocabulary of the walk (earlier parameters as `param` leaves), its `autoParam` tactic
      (GD.Signatures). Shipped as `data/core.signatures.jsonl` of the crate (`--import Lean,Lake`).

  grammardump cmdkinds --import M1,M2 --out FILE.jsonl [--exclude-modules LOWER.modules.txt]
      every command kind with the macros and elaborators `elabCommand` finds for it (the global
      entries of `macroAttribute` and `commandElabAttribute`, newest first, with their modules;
      `GD/CmdKinds.lean`); `--import Lean,Lake` is shipped as `data/core.cmdkinds.jsonl`.

  grammardump classes --import M1,M2 --out FILE.jsonl
      every type class with its out- and semi-out-parameters, every instance (global and scoped)
      with its priority, the heads of its conclusion's arguments and the premises of its stored
      synthesis order, the default instances, and the reducible type formers that may unfold to a
      class (`GD/Classes.lean`, the format); `--import Lean,Lake` is shipped as
      `data/core.classes.jsonl`. Exit code 4 when an instance's type could not be read.

  grammardump structures --import M1,M2 --out FILE.jsonl
      every structure (`isStructure`) with its direct fields, its subobject fields, its parents
      and its flattened fields, as Lean's structure extension records them
      (`GD/Structures.lean`, the format); `--import Lean,Lake` is shipped as
      `data/core.structures.jsonl`. Exit code 4 when a field or projection name is not a
      one-component string name.

  grammardump doors --import Lean,Lake --seeds doors/doors.seeds.tsv --sites doors/doors.sites.tsv
                    --regs doors/doors.reg.tsv --out FILE.tsv --report REPORT.tsv
                    [--reg-search bounded|fixpoint] [--value-edges off|on] [--why C1,C2] [--why-file F]
      the door table of the user-code rule (`GD/Doors.lean`, the legend; `GD/DoorsCore.lean` and the
      other `GD/Doors*.lean` modules): toolchain syntax kinds whose elaborator or macro reaches an
      evaluation primitive on code taken from the command (`kind K C site [condition]`), attributes
      that evaluate the tagged constant (`attr A R …`, `R undecided`, `R-if-simproc`) or not (`attr A
      N attrnot:<source>`, only from a hand row), registration fields with their run times (`reg`),
      and the evaluation sites a declaration form feeds (`site`, times including `parse`). Shipped as
      `data/doors.tsv` of the crate; `doors/run-doors.sh` runs it. Exit code 4 when a door-like
      extern, a registry, an evaluation site or an attribute is left unclassified. `--reg-search
      bounded` (the default) is the registry search of the shipped table (premise REG-BOUND);
      `fixpoint` is a measurement only (the run-graph fixpoint, not decided) and its table is not
      the shipped one. The value level (`--value-edges on`) is unfinished and off by default.

  grammardump doorsprobe --import Lean,Lake NAME…
      an exploration helper of the door rounds (`GD/DoorsProbe.lean`): counts of the IR entries of
      the imported modules and what it prints for the named declarations; not used by the table.

  grammardump summaries --out ROOT --prims primitives.txt
      the summary tables `primitives.tsv`, `opaque.tsv`, `categories.tsv` of the dump root ROOT,
      computed from its records (`core.*`, `mathlib.*`, `local/**`; no environment is imported).
      Exit code 1 when a `prim` node names a constant `primitives.txt` does not list.

Locations come from the command line; the search path from `LEAN_PATH` (the toolchain's own
library is added from the sysroot). `run.sh` next to this file sets both from environment
variables and runs every Lean process under the machine's memory guard.
-/
import GD.Env
import GD.File
import GD.Check
import GD.Summaries
import GD.Decls
import GD.PTyped
import GD.Signatures
import GD.Imports
import GD.CmdKinds
import GD.Classes
import GD.Structures
import GD.DoorsProbe
import GD.Doors
open Lean GD

structure Args where
  mode : String := ""
  imports : Array Name := #[]
  out : String := ""
  prims : String := "primitives.txt"
  tag : String := "env"
  exclMods : Option String := none
  exclDefs : Option String := none
  exclRecords : Array String := #[]
  dump : String := ""
  variant : Option String := none
  src : String := "."
  fileMode : String := "auto"
  force : Bool := false
  mathlibOpts : Bool := true
  extraOpts : Array (Name × DataValue) := #[]
  moduleName : Option Name := none
  allOleans : Bool := false
  files : Array String := #[]
  seeds : String := ""
  sites : String := ""
  regs : String := ""
  report : String := ""
  why : Array String := #[]
  valueEdges : String := "off"
  -- the shipped table is made with `bounded` (premise REG-BOUND); `fixpoint` is a measurement
  regSearch : String := "bounded"

def parseDataValue (v : String) : DataValue :=
  if v == "true" then .ofBool true
  else if v == "false" then .ofBool false
  else match v.toNat? with
    | some n => .ofNat n
    | none => .ofString v

partial def parseArgs : List String → Args → IO Args
  | [], a => pure a
  | "--import" :: v :: r, a => parseArgs r { a with imports := (v.splitOn ",").toArray.map String.toName }
  | "--out" :: v :: r, a => parseArgs r { a with out := v }
  | "--prims" :: v :: r, a => parseArgs r { a with prims := v }
  | "--tag" :: v :: r, a => parseArgs r { a with tag := v }
  | "--exclude-modules" :: v :: r, a => parseArgs r { a with exclMods := some v }
  | "--exclude-defs" :: v :: r, a => parseArgs r { a with exclDefs := some v }
  | "--exclude-records" :: v :: r, a => parseArgs r { a with exclRecords := a.exclRecords.push v }
  | "--seeds" :: v :: r, a => parseArgs r { a with seeds := v }
  | "--sites" :: v :: r, a => parseArgs r { a with sites := v }
  | "--regs" :: v :: r, a => parseArgs r { a with regs := v }
  | "--why" :: v :: r, a => parseArgs r { a with why := a.why ++ ((v.splitOn ",").filter (· != "")).toArray }
  | "--why-file" :: f :: r, a => do
      let ls ← IO.FS.lines f
      parseArgs r { a with why := a.why ++ (ls.map (fun l => l.trimAscii.toString) |>.filter (fun l => !l.isEmpty && !l.startsWith "#")) }
  | "--value-edges" :: v :: r, a => parseArgs r { a with valueEdges := v }
  | "--reg-search" :: v :: r, a => parseArgs r { a with regSearch := v }
  | "--report" :: v :: r, a => parseArgs r { a with report := v }
  | "--dump" :: v :: r, a => parseArgs r { a with dump := v }
  | "--variant" :: v :: r, a => parseArgs r { a with variant := some v }
  | "--src" :: v :: r, a => parseArgs r { a with src := v }
  | "--mode" :: v :: r, a => parseArgs r { a with fileMode := v }
  | "--all-oleans" :: r, a => parseArgs r { a with allOleans := true }
  | "--force" :: r, a => parseArgs r { a with force := true }
  | "--no-mathlib-options" :: r, a => parseArgs r { a with mathlibOpts := false }
  | "--module" :: v :: r, a => parseArgs r { a with moduleName := some v.toName }
  | "-D" :: kv :: r, a =>
    match kv.splitOn "=" with
    | k :: rest@(_ :: _) =>
      parseArgs r { a with extraOpts := a.extraOpts.push (k.toName, parseDataValue ("=".intercalate rest)) }
    | _ => throw (IO.userError s!"-D expects name=value, got {kv}")
  | "--list" :: f :: r, a => do
      let ls ← IO.FS.lines f
      let ls := ls.map (fun l => l.trimAscii.toString) |>.filter (fun l => !l.isEmpty)
      parseArgs r { a with files := a.files ++ ls }
  | x :: r, a => if a.mode.isEmpty then parseArgs r { a with mode := x } else parseArgs r { a with files := a.files.push x }

def main (argv : List String) : IO UInt32 := do
  let a ← parseArgs argv {}
  initSearchPath (← findSysroot)
  match a.mode with
  | "prims" => listPrims a.imports a.out; return 0
  | "env" =>
    if a.exclRecords.size > 1 then
      IO.eprintln "env mode takes at most one --exclude-records"
      return 2
    dumpEnv { imports := a.imports, out := a.out, prims := a.prims, tag := a.tag,
              excludeModules := a.exclMods.map (·), excludeDefs := a.exclDefs.map (·),
              excludeRecords := a.exclRecords[0]?.map System.FilePath.mk,
              command := " ".intercalate argv }
  | "decls" =>
    dumpDecls { imports := a.imports, out := a.out, tag := a.tag,
                excludeModules := a.exclMods.map (·), command := " ".intercalate argv }
  | "imports" =>
    dumpImports { imports := a.imports, out := a.out, allOleans := a.allOleans,
                  excludeModules := a.exclMods.map (·), command := " ".intercalate argv }
  | "ptyped" => listParserTyped a.imports a.out a.prims (a.exclMods.map (·))
  | "signatures" => dumpSignatures a.imports a.out a.prims (a.exclMods.map (·))
  | "order" => orderCheck a.imports a.dump a.out (a.variant.getD "reg_index")
  | "stokens" => scopedTokensCheck a.imports a.out
  | "cmdkinds" =>
    dumpCmdKinds { imports := a.imports, out := a.out, excludeModules := a.exclMods.map (·),
                   command := " ".intercalate argv }
  | "classes" =>
    dumpClasses { imports := a.imports, out := a.out, command := " ".intercalate argv }
  | "structures" =>
    dumpStructures { imports := a.imports, out := a.out, command := " ".intercalate argv }
  | "doorsprobe" => doorsProbe a.imports (a.files.map fun f => if f.startsWith "~" then Name.mkSimple f else f.toName)
  | "doors" =>
    GD.Doors.run { imports := a.imports, out := a.out, seeds := a.seeds, sites := a.sites,
                   regs := a.regs, report := a.report, command := " ".intercalate argv,
                   why := a.why, valueEdges := a.valueEdges, regSearch := a.regSearch }
  | "summaries" => Summaries.writeSummaries a.out a.prims
  | "builtintokens" => dumpBuiltinTokens a.out; return 0
  | "file" =>
    -- one file per process (memory rule of 2026-11-30): an imported environment is never freed,
    -- so a process that loops over files grows by a few GB per file
    if a.files.size != 1 then
      IO.eprintln s!"file mode takes exactly one file per process (got {a.files.size}); run one process per file (run.sh)"
      return 2
    let prims ← readPrims a.prims
    let mut rc : UInt32 := 0
    for f in a.files do
      try
        handleFile { src := a.src, out := a.out, mode := a.fileMode, force := a.force,
                     mathlibOpts := a.mathlibOpts, extraOpts := a.extraOpts,
                     moduleName := a.moduleName, excludeRecords := a.exclRecords } prims f
      catch e =>
        IO.println s!"FAIL\t{f}\t{e}"
        rc := 1
      (← IO.getStdout).flush
    return rc
  | m => IO.eprintln s!"unknown mode {m}"; return 2
