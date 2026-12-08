/-
GD.Check: checks of the v2 dump against a real environment.

* `orderCheck` (check (a)): Lean's category tables list the parsers filed under one token newest
  first. A loader rebuilds that order from the dump: tier (builtin before imported), then the
  position of `reg_module` in `<env>.modules.txt`, then `reg_index`. The check rebuilds every
  table of every category of the environment that way from the dump's `parser` records and
  compares it, list by list, with the tables of the real environment. A table entry is a pair
  (parser, priority) without a name, so entries are compared by a fingerprint: priority, first
  tokens, `collectTokens []` and the sorted `collectKinds`. The prediction uses the same
  fingerprint of the dump record's declaration (the compiled builtin constant, or the parser
  Lean compiles from an imported entry).
* `scopedTokensCheck` (check (b)): for every module and every namespace, the scoped token
  entries equal the union of the tokens of the scoped parser entries (and likewise for global
  entries).
-/
import GD.Env
open Lean Meta Elab Command Parser

namespace GD

/-- One table entry's fingerprint. -/
def fingerprint (info : ParserInfo) (prio : Nat) : String :=
  let kinds := (info.collectKinds {}).toList.map (fun (k, _) => toString k) |>.toArray.qsort (· < ·)
  s!"{prio}|{(ftJson info.firstTokens).compress}|{info.collectTokens []}|{kinds}"

def tableLists (cat : ParserCategory) : Array (String × String × List (Parser × Nat)) := Id.run do
  let mut out := #[]
  -- the keys are `Name.mkSimple tk`: take the string back unescaped
  for (tk, l) in cat.tables.leadingTable do out := out.push ("leading", tk.toString (escape := false), l)
  out := out.push ("leadingAny", "", cat.tables.leadingParsers)
  for (tk, l) in cat.tables.trailingTable do out := out.push ("trailing", tk.toString (escape := false), l)
  out := out.push ("trailingAny", "", cat.tables.trailingParsers)
  return out

structure DumpReg where
  cat : Name
  decl : Name
  leading : Bool
  prio : Nat
  ft : FirstTokens
  builtin : Bool
  scope : String
  regModule : Name
  regIndex : Nat

def jsonName (j : Json) : Name :=
  match j with
  | .str s => fromDisplay s
  | .arr cs => cs.foldl (init := Name.anonymous) fun n c => match c with
    | .str s => Name.mkStr n s
    | .num k => Name.mkNum n k.mantissa.toNat
    | _ => n
  | _ => .anonymous

def jsonFt (j : Json) : FirstTokens :=
  let toks : List String := match j.getObjVal? "toks" with
    | .ok (.arr xs) => xs.toList.filterMap fun x => match x with | .str s => some s | _ => none
    | _ => []
  match j.getObjValAs? String "k" with
  | .ok "tokens" => .tokens toks
  | .ok "optTokens" => .optTokens toks
  | .ok "epsilon" => .epsilon
  | _ => .unknown

def readDumpRegs (path : System.FilePath) : IO (Array DumpReg) := do
  let mut out := #[]
  for l in ← IO.FS.lines path do
    let .ok j := Json.parse l | continue
    unless (j.getObjValAs? String "type").toOption == some "parser" do continue
    let get (k : String) : Json := (j.getObjVal? k).toOption.getD .null
    out := out.push {
      cat := jsonName (get "cat"), decl := jsonName (get "decl"),
      leading := (j.getObjValAs? Bool "leading").toOption.getD true,
      prio := (j.getObjValAs? Nat "prio").toOption.getD 0,
      ft := jsonFt (get "first_tokens"),
      builtin := (j.getObjValAs? String "origin").toOption == some "builtin",
      scope := (j.getObjValAs? String "scope").toOption.getD "global",
      regModule := jsonName (get "reg_module"),
      regIndex := (j.getObjValAs? Nat "reg_index").toOption.getD 0 }
  return out

/-- Check (a). Writes one row per table list; prints a summary per category. -/
def orderCheck (imports : Array Name) (dump : System.FilePath) (out : System.FilePath)
    (variant : String := "reg_index") : IO UInt32 := do
  let opts : Options := ({} : Options).set `maxHeartbeats (0 : Nat)
  unsafe enableInitializersExecution
  let env ← importModules (imports.map fun m => { module := m }) opts (loadExts := true) (level := .private)
  let pst := parserExtension.getState env
  let modPos : Std.HashMap Name Nat := env.header.moduleNames.foldl (init := {}) fun m n => m.insert n m.size
  -- only the registrations of modules this environment imports: `--dump` may be the
  -- concatenation of a lower dump (core = Lean + Lake) and an upper one (mathlib), and the upper
  -- environment need not import every module of the lower one (Mathlib imports part of Lake)
  let allRegs := (← readDumpRegs dump).filter (·.scope == "global")
  let regs := allRegs.filter (modPos.contains ·.regModule)
  IO.println s!"ORDER\tdump records (global) of modules outside the environment, skipped: {allRegs.size - regs.size}"
  -- the order a loader computes
  -- `variant` (negative controls, to show that the check can fail): `reg_index` is the rule of
  -- the format; `name` orders the entries of one module by declaration name instead,
  -- `reverse` reverses `reg_index`, `no_module` drops the module position.
  let key (r : DumpReg) : Nat × Nat × Nat :=
    let ri := if variant == "reverse" then 1000000 - r.regIndex else r.regIndex
    let mp := if variant == "no_module" then 0 else modPos.getD r.regModule 0
    (if r.builtin then 0 else 1, mp, ri)
  let lt (a b : DumpReg) : Bool :=
    let (a1, a2, a3) := key a
    let (b1, b2, b3) := key b
    if variant == "name" then
      a1 < b1 || (a1 == b1 && (a2 < b2 || (a2 == b2 && toString a.decl < toString b.decl)))
    else a1 < b1 || (a1 == b1 && (a2 < b2 || (a2 == b2 && a3 < b3)))
  let ordered := regs.qsort lt
  -- fingerprints of the dump records
  let mut fps : Std.HashMap (Name × Name) String := {}
  let mut missing := 0
  for r in ordered do
    let info? : Option ParserInfo :=
      if r.builtin then (evalParser env opts r.decl).toOption.map (·.info)
      else (mkParserOfConstantCore env opts pst.aliases pst.categories r.decl).toOption.map (·.2.info)
    match info? with
    | some info =>
      -- imported entries keep the stored first tokens (what Lean files them under)
      let info := if r.builtin then info else { info with firstTokens := r.ft }
      fps := fps.insert (r.cat, r.decl) (fingerprint info r.prio)
    | none => missing := missing + 1
  -- predicted tables: Lean's addLeadingParser / addTrailingParserAux, newest first
  let mut pred : Std.HashMap (Name × String × String) (List Name) := {}
  for r in ordered do
    let ft := if r.builtin then
        match evalParser env opts r.decl with
        | .ok p => p.info.firstTokens
        | .error _ => .unknown
      else r.ft
    let (tbl, anyTbl) := if r.leading then ("leading", "leadingAny") else ("trailing", "trailingAny")
    match ft with
    | .tokens tks | .optTokens tks =>
      for tk in tks.eraseDups do
        let k := (r.cat, tbl, tk)
        pred := pred.insert k (r.decl :: pred.getD k [])
    | _ =>
      let k := (r.cat, anyTbl, "")
      pred := pred.insert k (r.decl :: pred.getD k [])
  let mut rows : Array String := #["category\ttable\ttoken\treal_len\tpred_len\tequal\tambiguous\tfirst_diff"]
  let mut summary : Std.HashMap Name (Nat × Nat × Nat × Nat × Nat) := {}
  for (cn, cat) in pst.categories do
    for (tbl, tk, l) in tableLists cat do
      if l.isEmpty then continue
      let real := l.toArray.map fun (p, prio) => fingerprint p.info prio
      let predNames := (pred.getD (cn, tbl, tk) []).toArray
      let predFp := predNames.map fun d => fps.getD (cn, d) s!"?{d}"
      let equal := real == predFp
      let ambiguous := real.size != (real.toList.eraseDups).length
      let firstDiff := Id.run do
        for i in [0:max real.size predFp.size] do
          if real[i]? != predFp[i]? then
            return s!"{i}:{(predNames[i]?).getD .anonymous}"
        return ""
      rows := rows.push s!"{cn}\t{tbl}\t{tk}\t{real.size}\t{predFp.size}\t{equal}\t{ambiguous}\t{firstDiff}"
      let (n, eq, multi, multiEq, amb) := summary.getD cn (0, 0, 0, 0, 0)
      summary := summary.insert cn (n + 1, eq + (if equal then 1 else 0),
        multi + (if real.size > 1 then 1 else 0),
        multiEq + (if real.size > 1 && equal then 1 else 0), amb + (if ambiguous then 1 else 0))
  writeLines out rows
  -- the real tables as fingerprints, for a comparison with the same listing made inside the
  -- real `lean` executable (`order_real.lean` next to `run.sh`)
  let mut realRows : Array String := #[]
  for (cn, cat) in pst.categories do
    for (tbl, tk, l) in tableLists cat do
      if l.isEmpty then continue
      let realFps := l.map fun (p, prio) => fingerprint p.info prio
      realRows := realRows.push s!"{cn}\t{tbl}\t{tk}\t{"\x1f".intercalate realFps}"
  writeLines (out.toString ++ ".real") (realRows.qsort (· < ·))
  IO.println s!"ORDER\tcategory\tlists\tequal\tlists_with_2plus\tequal_2plus\tambiguous"
  let mut allOk := true
  for (cn, (n, eq, multi, multiEq, amb)) in summary.toArray.qsort (fun a b => toString a.1 < toString b.1) do
    IO.println s!"ORDER\t{cn}\t{n}\t{eq}\t{multi}\t{multiEq}\t{amb}"
    if eq != n then allOk := false
  IO.println s!"ORDER\tdump records (global) {regs.size}, without fingerprint {missing}"
  return if allOk then 0 else 1

/-- Check (b). One row per (module, scope, namespace) with a difference; summary on stdout. -/
def scopedTokensCheck (imports : Array Name) (out : System.FilePath) : IO UInt32 := do
  let opts : Options := ({} : Options).set `maxHeartbeats (0 : Nat)
  unsafe enableInitializersExecution
  let env ← importModules (imports.map fun m => { module := m }) opts (loadExts := true) (level := .private)
  let pst := parserExtension.getState env
  let mut rows : Array String := #["module\tscope\tnamespace\ttoken_entries\tparser_tokens\tonly_entries\tonly_parsers"]
  let mut groups := 0
  let mut bad := 0
  let mut scopedTok := 0
  for h : i in [0:env.header.moduleNames.size] do
    let m := env.header.moduleNames[i]
    let mut toks : Std.HashMap (String × Name) (Array String) := {}
    let mut ptoks : Std.HashMap (String × Name) (Array String) := {}
    for e in parserExtension.ext.getModuleEntries env i do
      let (scope, ns, oe) := match e with
        | .global oe => ("global", Name.anonymous, oe)
        | .scoped ns oe => ("scoped", ns, oe)
      match oe with
      | .token tk =>
        if scope == "scoped" then scopedTok := scopedTok + 1
        toks := toks.insert (scope, ns) ((toks.getD (scope, ns) #[]).push tk)
      | .parser _ decl _ _ _ =>
        let ts := match mkParserOfConstantCore env opts pst.aliases pst.categories decl with
          | .ok (_, p) => (p.info.collectTokens []).toArray
          | .error _ => #["<eval error>"]
        ptoks := ptoks.insert (scope, ns) ((ptoks.getD (scope, ns) #[]) ++ ts)
      | _ => pure ()
    let keys := (toks.toArray.map (·.1) ++ ptoks.toArray.map (·.1)).toList.eraseDups
    for k in keys do
      groups := groups + 1
      let a := (toks.getD k #[]).toList.eraseDups
      let b := (ptoks.getD k #[]).toList.eraseDups
      let onlyA := a.filter (!b.contains ·)
      let onlyB := b.filter (!a.contains ·)
      unless onlyA.isEmpty && onlyB.isEmpty do
        bad := bad + 1
        rows := rows.push s!"{m}\t{k.1}\t{k.2}\t{a.length}\t{b.length}\t{onlyA}\t{onlyB}"
  writeLines out rows
  IO.println s!"STOKENS\tgroups(module,scope,ns)={groups}\twith_difference={bad}\tscoped_token_entries={scopedTok}"
  return if bad == 0 then 0 else 1

end GD
