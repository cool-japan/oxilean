/-
GD.DoorsGraph: stage 1 of the door table (the IR call graph: declarations, closed values, references, externs, keyed tables, interprocedural name values, kind-literal and kind-part edges).
Split of round six from the former single `runUnsafe` of GD/Doors.lean; the code is unchanged.
-/
import GD.DoorsRun
open Lean Lean.IR

namespace GD.Doors

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
unsafe def stageGraph (cfg : Cfg) : IO St := do
  let mut opts : Options := {}
  opts := opts.set `maxHeartbeats (0 : Nat)
  enableInitializersExecution
  let env ← importModules (cfg.imports.map fun m => { module := m }) opts (loadExts := true)
    (level := .private)
  let mut rep : Array String := #[]
  let mut fail := false
  let seedRows ← readRows cfg.seeds
  let siteRows ← readRows cfg.sites
  -- the dispatch tables (hand rows `dispatch <table> <src>` of the seed file)
  let mut dispatch : NameSet := {}
  for r in seedRows do
    if let "dispatch" :: t :: _ := r.toList then dispatch := dispatch.insert t.toName
  -- conditional edges (hand rows `cond <from> <to> <src> <condition> <kinds where it always holds>`)
  let mut conds : Array (Name × Name × String × Array Name) := #[]
  for r in siteRows do
    match r.toList with
    | "cond" :: f :: t :: _src :: c :: always :: _ =>
      conds := conds.push (f.toName, t.toName, c, ((always.splitOn ",").filter (· != "-")).toArray.map String.toName)
    | _ => pure ()
  let parserKinds := (Parser.parserExtension.getState env).kinds
  -- 1. IR declarations, preferring a body (fdecl) over an opaque extern stub.
  let mut ir : Std.HashMap Name Decl := {}
  for i in [0:env.header.moduleNames.size] do
    let m : ModuleIdx := i
    for d in IR.declMapExt.getModuleEntries env m ++ IR.declMapExt.getModuleIREntries env m do
      match ir.get? d.name, d with
      | some (.fdecl ..), _ => pure ()
      | _, _ => ir := ir.insert d.name d
  let names := ir.toArray.map (·.1) |>.qsort Name.quickLt
  -- families by root
  -- families by base (closed terms excluded)
  let mut family : Std.HashMap Name (Array Name) := {}
  for n in names do
    unless isClosedTerm n do
      let r := baseOf n
      family := family.insert r ((family.getD r #[]).push n)
  -- 2. closed values (names, strings), to a fixpoint
  let mut closed : Std.HashMap Name Name := {}
  let mut closedStr : Std.HashMap Name String := {}
  let closedDecls := names.filter fun n => match ir.get? n with
    | some (.fdecl _ xs _ _ _) => xs.isEmpty
    | _ => false
  -- to a fixed point (round five: `while`, no round bound)
  let mut closedChanged := true
  while closedChanged do
    let mut changed := false
    for n in closedDecls do
      if closed.contains n || closedStr.contains n then continue
      if let some (.fdecl _ _ _ b _) := ir.get? n then
        let (_, _, v) := irWalk closed closedStr {} b #[] #[]
        match v with
        | .name x => closed := closed.insert n x; changed := true
        | .str s => closedStr := closedStr.insert n s; changed := true
        | .nat _ | .other => pure ()
    closedChanged := changed
  if let some dbg ← IO.getEnv "DOORS_DEBUG" then
    for n in names do
      if (toString n).startsWith dbg then
        let v := match closed.get? n, closedStr.get? n with
          | some x, _ => s!"name {x}"
          | _, some x => s!"str {x}"
          | _, _ => "none"
        let body := match ir.get? n with
          | some (.fdecl _ xs _ b _) => s!"params={xs.size} {b}"
          | some d => s!"extern {d.name}"
          | none => "no ir"
        IO.eprintln s!"DEBUG {n} = {v} :: {body}"
  -- 3. per-declaration references and built names
  let mut fwd : Std.HashMap Name (Array Name) := {}
  let mut builtNames : Std.HashMap Name (Array Name) := {}
  let mut nIrRefs := 0
  for n in names do
    if let some (.fdecl _ _ _ b _) := ir.get? n then
      let (refs, ns, _) := irWalk closed closedStr {} b #[] #[]
      let refs := refs.foldl (fun (a : Array Name) r => if a.contains r then a else a.push r) #[]
      nIrRefs := nIrRefs + refs.size
      fwd := fwd.insert n refs
      unless ns.isEmpty do builtNames := builtNames.insert n ns
  -- the IR-reference graph alone (for the attribute rows)
  let irOnly := fwd
  -- exports and externs
  let mut exportOf : Std.HashMap String Name := {}
  let mut implBy : Array (Name × Name) := #[]
  let mut initFnOf : Array (Name × Name) := #[]   -- (decl, its initializer)
  let mut ioUnitInits : Array Name := #[]
  let mut keyedTables : Array Name := #[]
  let mut refConsts : NameSet := {}
  let mut constExterns : Array (Name × String) := #[]
  for (c, info) in env.constants.toList do
    if let some (.str _ s) := getExportNameFor? env c then exportOf := exportOf.insert s c
    if let some t := Compiler.getImplementedBy? env c then implBy := implBy.push (c, t)
    if let some d := getExternAttrData? env c then
      for s in externSyms d do constExterns := constExterns.push (c, s)
    for attr in [builtinInitAttr, regularInitAttr] do
      match attr.getParam? env c with
      | some .anonymous => ioUnitInits := ioUnitInits.push c
      | some f => initFnOf := initFnOf.push (c, f)
      | none => pure ()
    if isKeyedTableType info.type then keyedTables := keyedTables.push c
    if isRefType info.type then refConsts := refConsts.insert c
  let addEdge := fun (m : Std.HashMap Name (Array Name)) (a b : Name) =>
    let arr := m.getD a #[]
    if arr.contains b then m else m.insert a (arr.push b)
  let mut nExtern := 0
  let mut externSymOfNode : Std.HashMap Name String := {}
  for n in names do
    if let some (.extern _ _ _ ext) := ir.get? n then
      for s in externSyms ext do
        externSymOfNode := externSymOfNode.insert n s
        if let some g := exportOf.get? s then
          fwd := addEdge fwd n g; nExtern := nExtern + 1
  for (c, s) in constExterns do
    unless externSymOfNode.contains c do externSymOfNode := externSymOfNode.insert c s
    if let some g := exportOf.get? s then
      fwd := addEdge fwd c g; nExtern := nExtern + 1
  for (c, t) in implBy do fwd := addEdge fwd c t
  -- keyed tables: key -> entries (all tables)
  let keyedSet : NameSet := keyedTables.foldl (fun s n => s.insert n) {}
  let mut kindEntries : Std.HashMap Name (Array Name) := {}
  let mut kindTables : Std.HashMap Name (Array Name) := {}
  let mut nTableEdges := 0
  let mut printerEntries : NameSet := {}
  for t in dispatch.toList do
    unless keyedSet.contains t do
      rep := rep.push s!"ERROR\tdispatch table {t} is not a keyed table of the environment"; fail := true
  for t in keyedTables.qsort nameLt do
    match env.evalConst (KeyedDeclsAttribute Unit) opts t (checkMeta := false) with
    | .ok attr =>
      let st := attr.ext.getState env
      for (k, es) in st.table.toList do
        for e in es do
          if dispatch.contains t then
            -- a dispatch table: the cut; its entries are reached by kind (literals, the tree)
            kindEntries := kindEntries.insert k ((kindEntries.getD k #[]).push e.declName)
          else
            -- any other keyed table: its readers reach every entry (table -> entry)
            fwd := addEdge fwd t e.declName; nTableEdges := nTableEdges + 1
            if (`Lean.PrettyPrinter).isPrefixOf t then printerEntries := printerEntries.insert e.declName
        if dispatch.contains t then
          kindTables := kindTables.insert k ((kindTables.getD k #[]).push t)
    | .error e => rep := rep.push s!"ERROR\tkeyed table {t} not evaluated: {e}"; fail := true
  -- builtin entries registered in the IR (`addBuiltin`), for the dispatch tables: the entries of
  -- modules whose initializers did not run in this process
  let mut nHarvest := 0
  let mut nHarvestNew := 0
  for n in names do
    if let some (.fdecl _ _ _ b _) := ir.get? n then
      for (t, k, d) in scanAddBuiltin closed closedStr {} {} b #[] do
        if dispatch.contains t then
          nHarvest := nHarvest + 1
          let es := kindEntries.getD k #[]
          unless es.contains d do
            kindEntries := kindEntries.insert k (es.push d)
            nHarvestNew := nHarvestNew + 1
            rep := rep.push s!"HARVESTED\t{t}\t{k}\t{d}\tfrom {n}"
  -- 2b. INTERPROCEDURAL NAME VALUES (G1): parameter value sets to a fixed point
  let mut tableEntries : NameSet := {}
  for (_, es) in kindEntries.toList do
    for e in es do tableEntries := tableEntries.insert e
  for (a, bs) in fwd.toList do
    if keyedSet.contains a then
      for b in bs do tableEntries := tableEntries.insert b
  let mut nIrCallers : Std.HashMap Name Nat := {}
  for (_, rs) in irOnly.toList do
    for r in rs do nIrCallers := nIrCallers.insert r (nIrCallers.getD r 0 + 1)
  let exportTargets : NameSet := exportOf.fold (fun s _ c => s.insert c) {}
  let implTargets : NameSet := implBy.foldl (fun s (_, t) => s.insert t) {}
  let initFns : NameSet := initFnOf.foldl (fun s (_, f) => s.insert f) (ioUnitInits.foldl (·.insert ·) {})
  let isOpOwn := fun (n : Name) => nameOps.contains (baseOf n)
  -- open functions: every parameter `top`
  let mut paramSets : Std.HashMap Name (Array VSet) := {}
  let mut nOpen := 0
  for n in names do
    if let some (.fdecl _ xs _ _ _) := ir.get? n then
      if xs.isEmpty then continue
      let b := baseOf n
      let isOpen := nIrCallers.getD n 0 == 0 || exportTargets.contains n || implTargets.contains n
        || tableEntries.contains n || tableEntries.contains b || initFns.contains n || initFns.contains b
      if isOpen then nOpen := nOpen + 1
      paramSets := paramSets.insert n (Array.replicate xs.size (if isOpen then VSet.topv else {}))
  -- the worklist
  let walkFn := fun (n : Name) (ps : Array VSet) (b : FnBody) =>
    let init : NWalk := { vars := (match ir.get? n with
      | some (.fdecl _ xs _ _ _) => (List.range xs.size).foldl (fun m i => m.insert xs[i]!.x.idx (ps[i]?.getD VSet.topv)) {}
      | _ => {}) }
    (nwalk n closed closedStr b |>.run init).2
  let mut queue : Array Name := names.filter fun n => match ir.get? n with
    | some (.fdecl ..) => !isOpOwn n
    | _ => false
  let mut inQueue : NameSet := queue.foldl (·.insert ·) {}
  let mut qi := 0
  let mut nWalks := 0
  while h : qi < queue.size do
    let n := queue[qi]
    qi := qi + 1
    inQueue := inQueue.erase n
    if let some (.fdecl _ _ _ b _) := ir.get? n then
      nWalks := nWalks + 1
      let st := walkFn n (paramSets.getD n #[]) b
      for (c, args, isPap) in st.calls do
        if isOpOwn c then continue
        if let some ps := paramSets.get? c then
          let mut ps' := ps
          for i in [0:ps.size] do
            let add : VSet := if i < args.size then args[i]! else if isPap then VSet.topv else {}
            ps' := ps'.set! i (ps'[i]!.union add)
          let changed := (List.range ps.size).any fun i => ps'[i]!.size != ps[i]!.size
          if changed then
            paramSets := paramSets.insert c ps'
            unless inQueue.contains c do
              queue := queue.push c; inQueue := inQueue.insert c
    -- compact the queue now and then
    if qi > 200000 then
      queue := queue.extract qi queue.size; qi := 0
  -- the final pass: built names (with the parameters' values) and unresolved constructions
  let mut nameUnres : Array (Name × String × Nat) := #[]
  let mut prefUnres : Array (Name × Nat × Name) := #[]
  for n in names do
    if isOpOwn n then continue
    if let some (.fdecl _ _ _ b _) := ir.get? n then
      let st := walkFn n (paramSets.getD n #[]) b
      for (x, o) in st.built do
        let old := builtNames.getD o #[]
        unless old.contains x do builtNames := builtNames.insert o (old.push x)
      for (op, x) in st.unres do nameUnres := nameUnres.push (n, op, x)
      for (x, ps) in st.unresPre do
        for p in ps do prefUnres := prefUnres.push (n, x, p)
  let nTopParams := paramSets.fold (fun acc _ ps => acc + (ps.filter (·.top)).size) 0
  rep := rep.push s!"NAMEVALUES\topen_fns={nOpen}\twalks={nWalks}\ttop_params={nTopParams}\tunresolved_constructions={nameUnres.size}"
  -- kind-name literal edges (not from the IO-unit initializers: there a kind name is the key of a
  -- registration, e.g. `addBuiltin parenthesizerAttribute `K ...`, not a node that is elaborated)
  let initFam : NameSet := ioUnitInits.foldl (fun s w => (family.getD (baseOf w) #[w]).foldl (·.insert ·) (s.insert w)) {}
  let mut nKindEdges := 0
  let mut irKindRows : Array String := #[]
  let atomicKinds : NameSet := [`ident, `num, `str, `char, `scientific, `name, `choice, `null,
    `hygieneInfo, `fieldIdx, `interpolatedStrLitKind, `interpolatedStrKind].foldl (·.insert ·) {}
  for (d, ns) in builtNames.toList do
    if initFam.contains d || initFam.contains (baseOf d) then continue
    -- a name-valued closed term is data: its users get the name through `closed`
    if closed.contains d then continue
    -- the pretty printer's entries build syntax to print it, never to elaborate it
    if printerEntries.contains (baseOf d) then continue
    for k in ns do
      if !parserKinds.contains k then continue
      -- the atomic and pseudo kinds (identifiers, literals, `choice`, `null`): toolchain code names
      -- them to TEST a node's kind (Syntax.getKind / isOfKind); a node of such a kind is in the tree
      -- that is elaborated, so each is judged by its own row (premise KL, report)
      if atomicKinds.contains k then continue
      if let some es := kindEntries.get? k then
        irKindRows := irKindRows.push s!"{d}\t{k}\tir"
        for e in es do
          fwd := addEdge fwd d e; nKindEdges := nKindEdges + 1
  -- ROUND FIVE, PART TWO (ii): KIND NAMES THAT REACH A NODE FROM PARTS, for the DOOR KINDS only.
  -- DK: hand rows `doorkind <K>` of the site file, checked at the end to be exactly the kinds with
  -- a row (ERROR DK-INCOMPLETE / DK-STALE). For each D in DK, a declaration that holds the last
  -- component of D as a string (a literal, or a closed string term it calls), or builds a closed
  -- name that is a proper suffix of D, gets the edges a literal D gives (an over-approximation),
  -- unless a hand row `strlit <decl> <string or name> notkind <src> <reason>` excuses it after
  -- reading the source. Targets of D: its dispatch entries, its parser declaration (when compiled),
  -- and, for a carrier kind, the heads of its conditional edges (an unread hit on a carrier is
  -- taken WITH its condition). The same filters as for literals: a name-valued or string-valued
  -- closed term is data (its users are the hits); the pretty printer's entries (premise PP); an
  -- initializer's registration key (`_regBuiltin`) of a builtin table. Every hit is reported
  -- (`KIND-PART <D> <decl> <what> <verdict>`).
  let mut dk : Array Name := #[]
  let mut strExcuse : Std.HashMap String String := {}   -- "<decl>|<what>" -> src
  let mut strExUsed : Std.HashSet String := {}
  let mut strKeep : Std.HashMap String String := {}     -- "<decl>|<what>" -> src (read, kept as an edge)
  let mut prefDecision : Std.HashMap String String := {}  -- decl (printed) -> data|notkind|any|tree
  for r in siteRows do
    match r.toList with
    | "doorkind" :: k :: _ => dk := dk.push k.toName
    | "strlit" :: d :: w :: "notkind" :: src :: _ => strExcuse := strExcuse.insert s!"{d}|{w}" src
    -- round six, part three (C6-8): `strlit <decl> <what> kind <src> <reason>` = read, a real kind
    -- use: the edge is kept; an `edge` hit without such a row fails the run (KIND-PART-UNREAD)
    | "strlit" :: d :: w :: "kind" :: src :: _ => strKeep := strKeep.insert s!"{d}|{w}" src
    | "strlit" :: _ => rep := rep.push s!"ERROR\tbad strlit row {r}"; fail := true
    | "strprefix" :: d :: c :: _ =>
      if c == "data" || c == "notkind" || c == "any" || c == "tree" then prefDecision := prefDecision.insert d c
      else rep := rep.push s!"ERROR\tbad strprefix row {r}"; fail := true
    | _ => pure ()
  let dkSet : NameSet := dk.foldl (·.insert ·) {}
  let carrierOf := fun (lab : String) => ((lab.splitOn "@").getD 1 "").toName
  -- round six, part two: `condtime <test> parse <src> <reason>` rows of the site file declare a
  -- condition that holds only for a node of PARSED text (the edge runs while the command is parsed),
  -- so a node that toolchain code BUILDS never satisfies it: its conditional edges are not targets
  -- of a built node's kind (kind-literal / kind-part edges)
  let mut parseTests : Std.HashSet String := {}
  for r in siteRows do
    if let "condtime" :: t :: w :: _ := r.toList then
      if w == "parse" then parseTests := parseTests.insert t
      else rep := rep.push s!"ERROR\tbad condtime row {r}"; fail := true
  let testOf := fun (lab : String) => (lab.splitOn "@").getD 0 ""
  for t in parseTests.toList do
    unless conds.any (fun (_, _, lab, _) => testOf lab == t) do
      rep := rep.push s!"STALE\tcondtime row {t} names no cond label"; fail := true
    rep := rep.push s!"CONDTIME\t{t}\tparse"
  let targetsOf := fun (k : Name) (withCond : Bool) => Id.run do
    -- not the parser declaration: building a node of kind k runs k's elaborators, not its parser
    let mut ts := kindEntries.getD k #[]
    for (f, t, lab, _) in conds do
      let _ := f
      if carrierOf lab == k && (withCond || lab.startsWith "node@") && !parseTests.contains (testOf lab) && !ts.contains t then ts := ts.push t
    return ts
  let isRegKey := fun (d : Name) => d.components.any fun c => match c with
    | .str _ x => (x.splitOn "_regBuiltin").length > 1
    | _ => false
  let mut kpCount : Std.HashMap String Nat := {}
  let mut kpRows : Array String := #[]
  -- (a) literals of DK kinds: the edges the literal loop above does not give (the parser
  -- declaration, the `node@` carrier heads, a non-registration initializer)
  for (d, ns) in builtNames.toList do
    if closed.contains d then continue
    if printerEntries.contains (baseOf d) then continue
    for k in ns do
      unless dkSet.contains k do continue
      let inInit := initFam.contains d || initFam.contains (baseOf d)
      if inInit && isRegKey d then
        kpRows := kpRows.push s!"KIND-LIT-INIT\t{k}\t{d}\tregistration-key"; continue
      let old := fwd.getD d #[]
      let mut added : Array Name := #[]
      -- a literal is taken without the carrier heads: the literal uses of a carrier kind other than
      -- its parser are kind TESTS (versoCommentBody: Elab/BuiltinCommand.lean:38,
      -- Linter/MissingDocs.lean:138, DocString/Add.lean:313, DocString/Extension.lean:273,
      -- Server/FileWorker/SemanticHighlighting.lean:835), and the decide builders were read (K1)
      for t in (targetsOf k false).filter (fun t => (kindEntries.getD k #[]).contains t) do
        unless old.contains t || added.contains t do added := added.push t
      for t in added do fwd := addEdge fwd d t; nKindEdges := nKindEdges + 1
      unless added.isEmpty do
        irKindRows := irKindRows.push s!"{d}\t{k}\tir-dk"
        kpRows := kpRows.push s!"{if inInit then "KIND-LIT-INIT" else "KIND-LIT-DK"}\t{k}\t{d}\tedge {added.toList}"
  -- (b) string parts and name suffixes
  let mut lastOf : Std.HashMap String (Array Name) := {}
  for k in dk do
    if let .str _ x := k then lastOf := lastOf.insert x ((lastOf.getD x #[]).push k)
  let mut hits : Array (Name × Name × String × String) := #[]   -- (D, decl, what, how)
  let mut atomSkips : Array (Name × Name × String) := #[]   -- (D, decl, string)
  for n in names do
    if closed.contains n || closedStr.contains n then continue
    if let some (.fdecl _ _ _ b _) := ir.get? n then
      let kept := (strPartsOf closedStr b).toList.eraseDups
      for x in kept do
        for k in lastOf.getD x #[] do hits := hits.push (k, n, x, "string")
      -- round six, item 4: the hits the atom filter drops (the string is only the text of an atom)
      for x in (strPartsAll closedStr b).toList.eraseDups do
        unless kept.contains x do
          for k in lastOf.getD x #[] do atomSkips := atomSkips.push (k, n, x)
  for (d, ns) in builtNames.toList do
    if closed.contains d then continue
    for x in ns do
      for k in dk do
        if isProperSuffix x k then hits := hits.push (k, d, toString x, "suffix")
  for (k, d, w, how) in hits.qsort (fun a b => nameLt a.2.1 b.2.1 || (a.2.1 == b.2.1 && (nameLt a.1 b.1 || (a.1 == b.1 && a.2.2.1 < b.2.2.1)))) do
    let key := s!"{d}|{w}"
    let mut verdict := "edge"
    if strExcuse.contains key then
      strExUsed := strExUsed.insert key; verdict := s!"excused {strExcuse.getD key "?"}"
    else if printerEntries.contains (baseOf d) then verdict := "skipped:printer"
    else if (initFam.contains d || initFam.contains (baseOf d)) && isRegKey d then verdict := "skipped:registration-key"
    else
      let ts := targetsOf k true
      let old := fwd.getD d #[]
      for t in ts do
        unless old.contains t do fwd := addEdge fwd d t; nKindEdges := nKindEdges + 1
      irKindRows := irKindRows.push s!"{d}\t{k}\tpart-{how}"
      if let some ksrc := strKeep.get? key then
        strExUsed := strExUsed.insert key; verdict := s!"edge kept {ksrc}"
      else
        rep := rep.push s!"ERROR\tKIND-PART-UNREAD\t{k}\t{d}\t{how}:{w}\tno strlit row decides this hit (notkind = excused, kind = kept); the edge is taken"; fail := true
    let vkey := (verdict.splitOn " ").getD 0 verdict
    kpCount := kpCount.insert vkey (kpCount.getD vkey 0 + 1)
    kpRows := kpRows.push s!"KIND-PART\t{k}\t{d}\t{how}:{w}\t{verdict}"
  for (key, src) in strExcuse.toList ++ strKeep.toList do
    unless strExUsed.contains key do
      rep := rep.push s!"ERROR\tSTALE strlit row {key} ({src}) matches no hit"; fail := true
  for (k, d, w) in atomSkips do
    kpRows := kpRows.push s!"KIND-PART\t{k}\t{d}\tstring:{w}\tskipped:atom"
  rep := rep ++ kpRows
  rep := rep.push s!"KIND-PART-ATOM\tskipped={atomSkips.size}\tkept_hits={hits.size}"
  rep := rep.push s!"KIND-PART-COUNTS\tdk={dk.size}\thits={hits.size}\t{(kpCount.toArray.qsort (fun a b => a.1 < b.1)).toList}"
  return { env := env, rep := rep, fail := fail, seedRows := seedRows, siteRows := siteRows, dispatch := dispatch, conds := conds, parserKinds := parserKinds, ir := ir, names := names, family := family, closed := closed, fwd := fwd, builtNames := builtNames, nIrRefs := nIrRefs, irOnly := irOnly, exportOf := exportOf, implBy := implBy, initFnOf := initFnOf, ioUnitInits := ioUnitInits, keyedTables := keyedTables, refConsts := refConsts, addEdge := addEdge, nExtern := nExtern, externSymOfNode := externSymOfNode, keyedSet := keyedSet, kindEntries := kindEntries, nTableEdges := nTableEdges, printerEntries := printerEntries, nHarvest := nHarvest, nHarvestNew := nHarvestNew, nameUnres := nameUnres, prefUnres := prefUnres, initFam := initFam, nKindEdges := nKindEdges, irKindRows := irKindRows, atomicKinds := atomicKinds, dk := dk, prefDecision := prefDecision, dkSet := dkSet }

end GD.Doors
