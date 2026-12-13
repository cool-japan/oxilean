/-
GD.CmdKinds: the command kinds of an environment with the elaborators and macros Lean's
`elabCommand` would find for them (dump format 2, side file `<env>.cmdkinds.jsonl`).

`elabCommand` (`Lean/Elab/Command.lean`, about lines 774-860) elaborates a command of kind `k`
by trying first the macros of `k` (`expandMacroImpl?`, `Lean/Elab/Util.lean`, about line 160:
the entries of `macroAttribute` for `k`, newest first, the next one after
`Macro.Exception.unsupportedSyntax`), then the elaborators of `k` (the entries of
`commandElabAttribute` for `k`, newest first, the next one after
`throwUnsupportedSyntax`), and logs "elaboration function for `k` has not been implemented"
when there is none. Both attributes are `KeyedDeclsAttribute`s
(`Lean/KeyedDeclsAttribute.lean`): their state's `table` maps a kind to its entries, newest
first, builtin entries (`builtin_command_elab`, `builtin_macro`) included.

One JSON record per line, kinds sorted by their `Name.toString`:

    {"type":"cmdkind","kind":K,"command_cat":B,"macros":[E…],"elabs":[E…],
     "decl":D?,"scoped_in":[N…]?,"scoped_macros":[S…]?,"scoped_elabs":[S…]?}
    E = {"decl":D,"module":M,"refs":[R…]}
    S = {"ns":N,"decl":D,"module":M,"refs":[R…]}

* `kind`: the key `elabCommand` looks the command up by, the node kind as parsed: for a parser of
  the `command` category declared as a `ParserDescr` / `TrailingParserDescr` (`syntax`, `macro`,
  `notation`, …) the kind of its outermost `node` / `trailingNode`, which is not the parser's
  declaration name when it was named `_root_.X` inside a namespace (`macro (name :=
  _root_.Lean.Parser.Command.registerSymSimpAttr)` in namespace `Lean.Meta.Sym.Simp` parses to
  `Lean.Meta.Sym.Simp._root_.Lean.Parser.Command.registerSymSimpAttr`, and `macroAttribute` is
  keyed by that); for a `Parser`-typed declaration (`leading_parser`) its declaration name; and
  every key of the command elaborator table (a kind may have elaborators and no parser);
* `decl`: the parser's declaration, present only when it differs from `kind`;
* `command_cat`: whether the parser is one of the global `command` category;
* `scoped_in`: the namespaces whose scoped parser entries (`scoped syntax`, Lake's DSL) add a
  parser of the `command` category of this kind (absent when none);
* `macros`, `elabs`: the global table entries for `kind`, in the table's order (newest first,
  the order `elabCommand` tries them); `module` is the module of `decl`
  (`env.getModuleIdxFor?`), `null` when the environment does not say;
* `scoped_macros`, `scoped_elabs`: the scoped entries of the two attributes for `kind`, by the
  namespace that puts them in force (`ScopedEnvExtension.StateStack.scopedEntries`, in the
  order `activateScoped` adds them);
* `refs`: a cross-check for the reader, not a decision: which of the constants listed in
  `refTargets` the entry's declaration reaches through its own value and the values of the
  constants of the same module it uses (auxiliary definitions, helpers), up to 4,000 constants.

Local attribute entries are never exported and are not listed. Modules listed by
`--exclude-modules` (the lower environment's `.modules.txt`) still count for kinds, but an entry
whose module is excluded is left out, so `--import Mathlib --exclude-modules core.modules.txt`
lists the entries Mathlib and its packages add.
-/
import GD.Env
open Lean

namespace GD

/-- One entry of an attribute table as JSON. -/
def cmdEntryJson (env : Environment) (decl : Name) : Json :=
  let module := match env.getModuleIdxFor? decl with
    | some idx => match env.header.moduleNames[idx.toNat]? with
      | some m => jname m
      | none => Json.null
    | none => Json.null
  Json.mkObj [("decl", jname decl), ("module", module)]

/-- The module of `decl`, if the environment says. -/
def cmdEntryModule (env : Environment) (decl : Name) : Option Name :=
  env.getModuleIdxFor? decl >>= fun idx => env.header.moduleNames[idx.toNat]?

/-- The constants whose use the `refs` field reports (a cross-check of a reading of the
elaborators, not a decision): elaborating a carried command, evaluating code, declaring,
applying attributes, the parser extension. -/
def refTargets : Array Name := #[
  ``Lean.Elab.Command.elabCommand, ``Lean.Elab.Command.elabCommandTopLevel,
  ``Lean.Environment.evalConst, ``Lean.evalConst, ``Lean.Environment.evalConstCheck,
  ``Lean.evalConstCheck, ``Lean.Meta.evalExpr, ``Lean.Meta.evalExpr', ``Lean.Elab.Term.evalTerm,
  ``Lean.Elab.Command.elabDeclaration, ``Lean.addDecl, ``Lean.Elab.Term.applyAttributes,
  ``Lean.Elab.Term.applyAttributesAt, ``Lean.Parser.parserExtension, ``Lean.Parser.addToken,
  ``Lean.Parser.registerBuiltinParserAttribute, ``Lean.Parser.addSyntaxNodeKind,
  ``Lean.Elab.Command.elabSyntax, ``Lean.Environment.registerNamespace, ``Lean.Elab.macroAttribute,
  ``Lean.Elab.Command.commandElabAttribute, ``Lean.Elab.Command.liftTermElabM,
  ``Lean.Elab.Command.runTermElabM, ``Lean.Elab.Command.liftCoreM]

/-- The targets of `refTargets` that `decl` reaches through the values of the constants of its
own module (see the module documentation). -/
def entryRefs (env : Environment) (decl : Name) : Array Name := Id.run do
  let home := env.getModuleIdxFor? decl
  let targets : NameSet := refTargets.foldl (fun s n => s.insert n) {}
  let mut seen : NameSet := {}
  let mut todo : Array Name := #[decl]
  let mut found : NameSet := {}
  let mut steps := 0
  while h : todo.size > 0 do
    let c := todo.back
    todo := todo.pop
    if seen.contains c || steps ≥ 4000 then continue
    seen := seen.insert c
    steps := steps + 1
    let some info := env.find? c | continue
    let some v := info.value? (allowOpaque := true) | continue
    for u in v.getUsedConstants do
      if targets.contains u then found := found.insert u
      else if !seen.contains u && env.getModuleIdxFor? u == home then todo := todo.push u
  return refTargets.filter found.contains

/-- One entry of an attribute table as JSON. -/
def cmdEntryJsonRefs (env : Environment) (decl : Name) (ns? : Option Name) : Json :=
  let module := match env.getModuleIdxFor? decl with
    | some idx => match env.header.moduleNames[idx.toNat]? with
      | some m => jname m
      | none => Json.null
    | none => Json.null
  let refs := Json.arr ((entryRefs env decl).map jname)
  match ns? with
  | some ns => Json.mkObj [("ns", jname ns), ("decl", jname decl), ("module", module), ("refs", refs)]
  | none => Json.mkObj [("decl", jname decl), ("module", module), ("refs", refs)]

/-- The scoped entries of an attribute for the key `k`: (namespace, declaration), by namespace
in the order of its entries. -/
def scopedEntriesOf {γ : Type} (s : ScopedEnvExtension.ScopedEntries (KeyedDeclsAttribute.AttributeEntry γ))
    (k : Name) (keep : Name → Bool) : Array (Name × Name) := Id.run do
  let mut out : Array (Name × Name) := #[]
  for (ns, es) in s.map.toList do
    for e in es.toArray do
      if e.key == k && keep e.declName then out := out.push (ns, e.declName)
  return out.qsort (fun a b => toString a.1 < toString b.1)

structure CmdKindsCfg where
  imports : Array Name
  out : System.FilePath
  excludeModules : Option System.FilePath := none
  command : String := ""

/-- The node kind a parser declaration parses to: the outermost `node` / `trailingNode` of a
`ParserDescr` / `TrailingParserDescr`, the declaration itself otherwise (`leading_parser`). -/
unsafe def parsedKindUnsafe (env : Environment) (opts : Options) (decl : Name) : Name :=
  match env.find? decl with
  | some info =>
    if info.type.isConstOf ``ParserDescr || info.type.isConstOf ``TrailingParserDescr then
      match env.evalConst ParserDescr opts decl (checkMeta := false) with
      | .ok (.node k _ _) => k
      | .ok (.trailingNode k _ _ _) => k
      | _ => decl
    else decl
  | none => decl

unsafe def dumpCmdKindsUnsafe (cfg : CmdKindsCfg) : IO UInt32 := do
  let exclMods ← readNameSet cfg.excludeModules
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  enableInitializersExecution
  let env ← importModules (cfg.imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let cats := (Parser.parserExtension.getState env).categories
  -- The global `command` category: parser declaration -> parsed kind.
  let mut parsed : Std.HashMap Name Name := {}
  match Parser.getCategory cats `command with
  | some c =>
    for (d, _) in c.kinds.toList do
      parsed := parsed.insert (parsedKindUnsafe env opts d) d
  | none => pure ()
  -- The scoped parser entries of the `command` category, by namespace.
  let mut scopedIn : Std.HashMap Name (Array Name) := {}
  let pstack := Parser.parserExtension.ext.getState (asyncMode := .local) env
  for (ns, es) in pstack.scopedEntries.map.toList do
    for e in es.toArray do
      if let .parser catName declName .. := e then
        if catName == `command then
          let k := parsedKindUnsafe env opts declName
          scopedIn := scopedIn.insert k (((scopedIn.get? k).getD #[]).push ns)
          unless parsed.contains k do
            parsed := parsed.insert k declName
  let elabTable := (Elab.Command.commandElabAttribute.ext.getState env).table
  let macroTable := (Elab.macroAttribute.ext.getState env).table
  let elabScoped := (Elab.Command.commandElabAttribute.ext.ext.getState (asyncMode := .local) env).scopedEntries
  let macroScoped := (Elab.macroAttribute.ext.ext.getState (asyncMode := .local) env).scopedEntries
  let keep := fun (decl : Name) =>
    match cmdEntryModule env decl with
    | some m => !exclMods.contains m
    | none => true
  let mut kinds : NameSet := parsed.fold (fun s k _ => s.insert k) {}
  for (k, _) in elabTable.toList do
    kinds := kinds.insert k
  let globalCmd : NameSet := match Parser.getCategory cats `command with
    | some c => c.kinds.foldl (fun s d _ => s.insert (parsedKindUnsafe env opts d)) {}
    | none => {}
  let sorted := kinds.toArray.qsort (fun a b => toString a < toString b)
  let mut lines : Array String := #[]
  let mut nMacro := 0
  let mut nElab := 0
  let mut nScoped := 0
  let mut nRenamed := 0
  for k in sorted do
    let macros := ((macroTable.find? k).getD []).filter (fun e => keep e.declName)
    let elabs := ((elabTable.find? k).getD []).filter (fun e => keep e.declName)
    let sMacros := scopedEntriesOf macroScoped k keep
    let sElabs := scopedEntriesOf elabScoped k keep
    nMacro := nMacro + macros.length
    nElab := nElab + elabs.length
    nScoped := nScoped + sMacros.size + sElabs.size
    let mut fields : List (String × Json) := [("type", jstr "cmdkind"), ("kind", jname k),
      ("command_cat", Json.bool (globalCmd.contains k)),
      ("macros", Json.arr (macros.map (fun e => cmdEntryJsonRefs env e.declName none)).toArray),
      ("elabs", Json.arr (elabs.map (fun e => cmdEntryJsonRefs env e.declName none)).toArray)]
    if let some d := parsed.get? k then
      if d != k then
        fields := fields ++ [("decl", jname d)]
        nRenamed := nRenamed + 1
    if let some nss := scopedIn.get? k then
      fields := fields ++ [("scoped_in", Json.arr (nss.map jname))]
    unless sMacros.isEmpty do
      fields := fields ++ [("scoped_macros",
        Json.arr (sMacros.map (fun (ns, d) => cmdEntryJsonRefs env d (some ns))))]
    unless sElabs.isEmpty do
      fields := fields ++ [("scoped_elabs",
        Json.arr (sElabs.map (fun (ns, d) => cmdEntryJsonRefs env d (some ns))))]
    lines := lines.push (Json.mkObj fields).compress
  writeLines cfg.out lines
  IO.println s!"COUNTS\tkinds={sorted.size}\tcommand_cat={globalCmd.size}\tmacros={nMacro}\telabs={nElab}\tscoped_entries={nScoped}\trenamed={nRenamed}\tscoped_kinds={scopedIn.size}"
  IO.println s!"COMMAND\t{cfg.command}"
  return 0

@[implemented_by dumpCmdKindsUnsafe]
opaque dumpCmdKinds (cfg : CmdKindsCfg) : IO UInt32

end GD
