/-
GD.DoorsValueLevel: stage 3 of the door table (the value level (off by default) and the kind-from-data check).
Split of round six from the former single `runUnsafe` of GD/Doors.lean; the code is unchanged.
-/
import GD.DoorsRegs
open Lean Lean.IR

namespace GD.Doors

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
unsafe def stageValue (cfg : Cfg) (s : St) : IO St := do
  let env := s.env
  let mut rep := s.rep
  let mut fail := s.fail
  let siteRows := s.siteRows
  let conds := s.conds
  let parserKinds := s.parserKinds
  let ir := s.ir
  let names := s.names
  let family := s.family
  let mut fwd := s.fwd
  let irOnly := s.irOnly
  let addEdge := s.addEdge
  let kindEntries := s.kindEntries
  let printerEntries := s.printerEntries
  let initFam := s.initFam
  let atomicKinds := s.atomicKinds
  let mut condEdges := s.condEdges
  -- 3b. VALUE LEVEL (round four, G1/H5): kind names read from the declarations before compilation,
  -- and the code that inlining moved into a caller. See GD/DoorsValue.lean.
  -- The graph without value edges stays the one the registration writers are found in (that part
  -- is the second builder's).
  let fwdNoValue := fwd
  let t0 ← IO.monoMsNow
  let tick := fun (what : String) => do IO.eprintln s!"TIME {what} {(← IO.monoMsNow) - t0} ms"
  -- closed nullary `Name` definitions (`nullKind`, `choiceKind`, ...), to a fixed point
  let mut unfMap : Std.HashMap Name Name := {}
  let mut nameIdx : Std.HashMap Name (Array Nat) := {}
  let mut nameConsts : Array (Name × Lean.Expr) := #[]
  -- round 4b: `--value-edges off` (the default) skips the value level entirely: it is unfinished
  -- (shared-specialization hub, 665 MAP-FAILs, 439 undecided KIND-FROM-DATA entries; see
  -- workflow result 4a) and the table is the IR-level one of round three plus the 4b changes.
  let valueOff := cfg.valueEdges == "off"
  let allConsts := if valueOff then #[] else (env.constants.toList.toArray.map (·.1)).qsort Name.quickLt
  for c in allConsts do
    if let some info := env.find? c then
      let ix := DoorsValue.nameIdxOf info.type
      unless ix.isEmpty do nameIdx := nameIdx.insert c ix
      if let .defnInfo d := info then
        if DoorsValue.isNameTy d.type then nameConsts := nameConsts.push (c, d.value)
  for _ in [0:16] do
    let mut ch := false
    for (c, v) in nameConsts do
      unless unfMap.contains c do
        let u := unfMap
        if let some n := DoorsValue.evalName? (u.get? ·) v then unfMap := unfMap.insert c n; ch := true
    unless ch do break
  tick "names"
  let wenv : DoorsValue.WEnv := { env := env, unf := (unfMap.get? ·), nameIdx := nameIdx }
  -- walk the code of every constant (the `_unsafe_rec` twins are walked as their constant)
  let isUnsafeRec := fun (c : Name) => match c with
    | .str _ "_unsafe_rec" => true
    | _ => false
  let normC := fun (c : Name) => match c with
    | .str p "_unsafe_rec" => p
    | _ => c
  let mut valNames : Std.HashMap Name (Array Name) := {}
  let mut valMents : Std.HashMap Name (Array Name) := {}
  let mut valApps : Array (Name × Name × Nat × DoorsValue.AForm) := #[]
  let mut valEsc : Array (Name × Name × Nat) := #[]
  let mut nCode := 0
  let mut maxSteps : Nat × Name := (0, .anonymous)
  for c in allConsts do
    if isUnsafeRec c then continue
    if let some v := DoorsValue.codeOf? env c then
      nCode := nCode + 1
      let st := DoorsValue.walkCode wenv v
      if st.steps > maxSteps.1 then maxSteps := (st.steps, c)
      let ns := st.names.toList.eraseDups.toArray
      unless ns.isEmpty do valNames := valNames.insert c ns
      let ms := (st.ments.toArray.map normC).filter (· != c) |>.qsort Name.quickLt
      unless ms.isEmpty do valMents := valMents.insert c ms
      for (f, i, fm) in st.apps do valApps := valApps.push (c, normC f, i, fm)
      for (f, k) in st.escapes do valEsc := valEsc.push (c, normC f, k)
  tick "walk"
  rep := rep.push s!"VALUE\tcode_constants={nCode}\tclosed_name_defs={unfMap.size}\tnon_closed_name_args={valApps.size}\tname_fn_uses_short={valEsc.size}\tmax_steps={maxSteps.1} in {maxSteps.2}"
  -- MAP: every IR declaration (with a body, not a closed term) to the constant(s) whose code it is:
  -- the longest prefix in the environment of its first `_at_` segment (its base: `f` of
  -- `f._at_.g.spec_N`, `f` of `f._lam_3._redArg`, `f` of `f._unsafe_rec`) and of its last segment
  -- (the context `g`, whose closures a specialization carries), stripping only auxiliary components
  -- (`isAuxComponent`); macro scopes are kept. A declaration with no such prefix fails the run.
  let envPrefix := fun (base : Bool) (n0 : Name) => Id.run do
    let (core, scopes?) := if n0.hasMacroScopes then
        let v := extractMacroScopes n0; (v.name, some v)
      else (n0, none)
    let rebuild := fun (m : Name) => match scopes? with
      | some v => { v with name := m }.review
      | none => m
    let comps := core.componentsRev.reverse
    let atC := Name.str .anonymous "_at_"
    let seg : List Name := if base then comps.takeWhile (· != atC)
      else (comps.foldl (fun (acc : List Name) c => if c == atC then [] else acc ++ [c]) [])
    let mk := fun (l : List Name) => l.foldl (fun acc c => match c with
      | .str _ s => acc.str s
      | .num _ k => acc.num k
      | .anonymous => acc) Name.anonymous
    let mut l := seg
    for _ in [0:16] do
      if l.isEmpty then return none
      let cand := rebuild (mk l)
      if env.contains cand then return some (normC cand)
      match l.getLast? with
      | some (.str _ s) => if isAuxComponent s then l := l.dropLast else return none
      | _ => return none
    return none
  let mut irConsts : Std.HashMap Name (Array Name) := {}
  let mut nMapFail := 0
  let mut constPieces : Std.HashMap Name (Array Name) := {}
  for n in (if valueOff then #[] else names) do
    if let some (.fdecl ..) := ir.get? n then
      if isClosedTerm n then continue
      let cs := ([envPrefix true n, envPrefix false n].filterMap id).eraseDups.toArray
      if cs.isEmpty then
        rep := rep.push s!"ERROR\tMAP-FAIL\t{n}\tno constant of the environment is a prefix of it"; fail := true
        nMapFail := nMapFail + 1
      else
        irConsts := irConsts.insert n cs
        for c in cs do constPieces := constPieces.insert c ((constPieces.getD c #[]).push n)
  tick "map"
  rep := rep.push s!"MAP\tir_fdecls_mapped={irConsts.size}\tmap_fail={nMapFail}\tconstants_with_pieces={constPieces.size}"
  -- the IR bases each constant's compiled pieces reference (what inlining did NOT remove)
  let irBasesOf := fun (c : Name) => Id.run do
    let mut s : NameSet := {}
    for m in constPieces.getD c #[] do
      for r in irOnly.getD m #[] do
        s := s.insert r; s := s.insert (baseOf r)
        if let some cs := irConsts.get? r then
          for x in cs do s := s.insert x
    return s
  -- INLINE CLOSURE of c: the definitions c's code mentions that no compiled piece of c references
  -- (so inlined, or erased). A member that is compiled itself (it has IR pieces) is a graph node
  -- with its own IR and value edges: c gets an edge to it and the walk stops there. A member that is
  -- NOT compiled (its code exists only where it was inlined: matchers, `@[macro_inline]`, ...) is
  -- followed into its own mentions with the same test, and its kind literals become c's.
  -- Mode `mention`: every mention, one level; mode `literal`: none.
  let hasCode := fun (c : Name) => (DoorsValue.codeOf? env c).isSome
  let compiled := fun (m : Name) => constPieces.contains m || ir.contains m
  let closureOf := fun (c : Name) => Id.run do
    if cfg.valueEdges == "literal" then return #[]
    if cfg.valueEdges == "mention" then return (valMents.getD c #[]).filter hasCode
    let ib := irBasesOf c
    let mut seen : NameSet := ({} : NameSet).insert c
    let mut out : Array Name := #[]
    let mut st : Array Name := #[c]
    let mut i := 0
    while h : i < st.size do
      let m0 := st[i]
      i := i + 1
      for m in valMents.getD m0 #[] do
        if !ib.contains m && !seen.contains m && hasCode m then
          seen := seen.insert m; out := out.push m
          unless compiled m do st := st.push m
    return out
  -- the value-level kind keys of a constant's own code (same skips as the IR level)
  let valueKeys := fun (c : Name) =>
    (valNames.getD c #[]).filter fun k => parserKinds.contains k && !atomicKinds.contains k && kindEntries.contains k
  let mut nValKindEdges := 0
  let mut nInlineEdges := 0
  let mut nPieceEdges := 0
  let mut maxClosure : Nat × Name := (0, .anonymous)
  let mut valueRows : Array String := #[]
  let mut valueLabel : Std.HashMap (Name × Name) String := {}
  let mut closureMemo : Std.HashMap Name (Array Name) := {}
  let mut nClos := 0
  let mut valueFwd : Std.HashMap Name (Array Name) := {}
  let addV := fun (m : Std.HashMap Name (Array Name)) (a b : Name) =>
    if (fwd.getD a #[]).contains b then m else addEdge m a b
  for (c, ps) in constPieces.toArray.qsort (fun a b => Name.quickLt a.1 b.1) do
    let cl := closureOf c
    nClos := nClos + 1
    if nClos % 10000 == 0 then tick s!"closure {nClos} {c} {cl.size}"
    closureMemo := closureMemo.insert c cl
    if cl.size > maxClosure.1 then maxClosure := (cl.size, c)
    -- the constant node and its pieces: piece -> constant (the piece is code of it), and constant ->
    -- piece when the constant is not itself an IR declaration (its code is its pieces)
    -- the VALUE NODE `c._value` carries what the value adds to the IR: its kind literals and the
    -- compiled constants it inlined. Every piece of c (and c itself) points to it; NOT to c, since a
    -- specialization `f._at_.g.spec_N` is shared by every caller that passes the same code (LCNF's
    -- specialization cache) and an edge to g would give each of them g's whole reach.
    let vn := Name.str c "_value"
    for n in ps.push c do
      if ir.contains n then
        valueFwd := addV valueFwd n vn; nPieceEdges := nPieceEdges + 1
        valueLabel := valueLabel.insert (n, vn) s!"piece-of {c} (value node)"
    unless ir.contains c do
      for n in ps do
        valueFwd := addV valueFwd c n
        valueLabel := valueLabel.insert (c, n) s!"code-piece {n}"
    let skipKinds := initFam.contains c || printerEntries.contains c
    let srcs := #[c] ++ cl.filter (fun m => !compiled m)
    for src in srcs do
      for k in valueKeys src do
        valueRows := valueRows.push s!"{c}\t{k}\t{if src == c then "value" else s!"inline:{src}"}"
        unless skipKinds do
          for e in kindEntries.getD k #[] do
            unless (valueFwd.getD vn #[]).contains e do
              valueFwd := addEdge valueFwd vn e; nValKindEdges := nValKindEdges + 1
              valueLabel := valueLabel.insert (vn, e) s!"kind-literal value {k} in {src}"
    for m in cl do
      if compiled m && m != c then
        unless (valueFwd.getD vn #[]).contains m do
          valueFwd := addEdge valueFwd vn m; nInlineEdges := nInlineEdges + 1
          valueLabel := valueLabel.insert (vn, m) s!"inline {m} (mentioned by the value of {c}, no IR reference)"
  tick "value edges"
  rep := rep.push s!"VALUE-EDGES\tmode={cfg.valueEdges}\tkind_edges={nValKindEdges}\tinline_edges={nInlineEdges}\tpiece_edges={nPieceEdges}\tmax_closure={maxClosure.1} of {maxClosure.2}"
  -- the conditional rows strip value edges as they strip IR edges
  for (f, t, c, always) in conds do
    let fromFam := ((family.getD f #[]).push f).push (Name.str f "_value")
    let toFam := (family.getD t #[]).push t
    let mut n := 0
    for m in fromFam do
      let outs := valueFwd.getD m #[]
      let keep := outs.filter (fun x => !toFam.contains x)
      if keep.size != outs.size then
        for x in outs do
          if toFam.contains x then condEdges := condEdges.push (m, x, c, always); n := n + 1
        valueFwd := valueFwd.insert m keep
    rep := rep.push s!"COND-VALUE\t{f} -> {t}\t{c}\tedges={n}"
  for (a, bs) in valueFwd.toList do
    for b in bs do fwd := addEdge fwd a b
  -- KIND-FROM-DATA. The node builders, to a fixed point: the kind position of the constructor
  -- `Lean.Syntax.node` (argument 1); a constant whose code passes its own parameter j to a builder's
  -- kind position is a builder at j. Every other non-closed argument at a builder's kind position,
  -- and every use of a builder without its kind argument, is an entry that needs a decision.
  let mut builders : Std.HashMap Name (Array Nat) := ({} : Std.HashMap Name (Array Nat)).insert ``Lean.Syntax.node #[1]
  let mut appsByCallee : Std.HashMap Name (Array (Name × Nat × DoorsValue.AForm)) := {}
  for (c, f, i, fm) in valApps do
    appsByCallee := appsByCallee.insert f ((appsByCallee.getD f #[]).push (c, i, fm))
  let mut bq : Array (Name × Nat) := #[(``Lean.Syntax.node, 1)]
  let mut bqi := 0
  while h : bqi < bq.size do
    let (f, j0) := bq[bqi]
    bqi := bqi + 1
    for (c, i, fm) in appsByCallee.getD f #[] do
      if i == j0 then
        if let .param j := fm then
          unless (builders.getD c #[]).contains j do
            builders := builders.insert c ((builders.getD c #[]).push j); bq := bq.push (c, j)
  tick "builders"
  -- reach: the code the dispatch entries and the hooks reach in the final graph (with value edges)
  let kfdReach : NameSet := Id.run do
    let mut seen : NameSet := {}
    let mut st : Array Name := #[]
    let mut starts : Array Name := #[]
    for (_, es) in kindEntries.toList do
      for e in es do starts := starts ++ ((family.getD e #[]).push e)
    for r in siteRows do
      if let "hook" :: root :: _ := r.toList then starts := starts ++ ((family.getD root.toName #[]).push root.toName)
    for m in starts do
      unless seen.contains m do seen := seen.insert m; st := st.push m
    let mut i := 0
    while h : i < st.size do
      let n := st[i]
      i := i + 1
      for c in fwd.getD n #[] do
        unless seen.contains c do seen := seen.insert c; st := st.push c
    return seen
  -- constants in reach: those of reached IR declarations and their inline closures
  let kfdConsts : NameSet := Id.run do
    let mut s : NameSet := {}
    for n in kfdReach.toList do
      for c in irConsts.getD n #[] do
        s := s.insert c
        for m in closureMemo.getD c #[] do s := s.insert m
      if env.contains n then s := s.insert n
    return s
  -- hand decisions `namebuild <constant> tree|notkind|any <src> <reason>` (site file)
  let mut kfdDecision : Std.HashMap Name String := {}
  for r in siteRows do
    if let "namebuild" :: f :: d :: _ := r.toList then kfdDecision := kfdDecision.insert f.toName d
  let dispatchLast : Std.HashSet String := kindEntries.fold (fun s k _ => match k with
    | .str _ x => s.insert x
    | _ => s) {}
  let mut kfdUsed : NameSet := {}
  let mut kfdCount : Std.HashMap String Nat := {}
  let mut kfdLines : Array String := #[]
  let mut anyKindConsts : Array Name := #[]
  let mut builderCalls : Std.HashMap (Name × Nat) (Nat × Nat) := {}
  let kfdEntries := (valApps.filter (fun (_, f, i, _) => (builders.getD f #[]).contains i)).map
      (fun (c, f, i, fm) => (c, s!"{f}#{i}", fm.toString, fm))
    ++ (valEsc.filter (fun (_, f, k) => (builders.getD f #[]).any (· ≥ k))).map
      (fun (c, f, k) => (c, s!"{f}#unapplied/{k}", "escaped-builder", DoorsValue.AForm.other `escaped))
  for (c, wh, fs, fm) in kfdEntries.qsort (fun a b => nameLt a.1 b.1 || (a.1 == b.1 && (a.2.1 < b.2.1 || (a.2.1 == b.2.1 && a.2.2.1 < b.2.2.1)))) do
    let inR := kfdConsts.contains c
    let auto : Option String := match fm with
      | .param _ => some "a:builder"
      | .getKind => some "b:getKind"
      | .computed op suf =>
        if (op == ``Name.str || op == ``Name.mkStr) && !suf.isEmpty && !dispatchLast.contains suf then
          some s!"c:auto-notkind (no dispatch key ends in {suf})"
        else none
      | _ => none
    let hand := kfdDecision.get? c
    if hand.isSome then kfdUsed := kfdUsed.insert c
    let dec := match auto, hand with
      | some a, _ => a
      | none, some h => s!"hand:{h}"
      | none, none => if inR then "UNDECIDED" else "out-of-reach"
    let key := (dec.splitOn " ")[0]!
    kfdCount := kfdCount.insert key (kfdCount.getD key 0 + 1)
    kfdLines := kfdLines.push s!"KIND-FROM-DATA\t{c}\t{wh}\t{fs}\t{dec}\t{if inR then "reach" else "-"}\tat {declLoc env c}"
    if dec == "UNDECIDED" then
      rep := rep.push s!"ERROR\tKIND-FROM-DATA-UNDECIDED\t{c}\t{wh}\t{fs}"; fail := true
    if dec == "hand:any" then anyKindConsts := anyKindConsts.push c
  rep := rep ++ kfdLines.toList.eraseDups.toArray
  for (f, d) in kfdDecision.toList do
    unless kfdUsed.contains f do
      rep := rep.push s!"STALE\tnamebuild row {f} {d} matches no KIND-FROM-DATA entry"; fail := true
  -- (a) shown: every builder, with the forms of the arguments its callers give at its kind position
  for (b, js) in builders.toArray.qsort (fun a b => nameLt a.1 b.1) do
    for j in js do
      let mut nClosed := 0
      let mut forms : Std.HashMap String Nat := {}
      for (_, i, fm) in appsByCallee.getD b #[] do
        if i == j then
          let k := match fm with
            | .param _ => "param-of-builder"
            | _ => fm.toString
          forms := forms.insert k (forms.getD k 0 + 1)
      let _ := nClosed
      rep := rep.push s!"BUILDER\t{b}\t#{j}\tnon-closed callers: {(forms.toArray.qsort (fun a b => a.1 < b.1)).toList}\tat {declLoc env b}"
  let _ := builderCalls
  tick "kfd"
  rep := rep.push s!"KIND-FROM-DATA-COUNTS\tbuilders={builders.fold (fun a _ js => a + js.size) 0}\treach_consts={kfdConsts.size}\t{(kfdCount.toArray.qsort (fun a b => a.1 < b.1)).toList}"
  return { s with rep := rep, fail := fail, fwd := fwd, condEdges := condEdges, fwdNoValue := fwdNoValue, nMapFail := nMapFail, constPieces := constPieces, nValKindEdges := nValKindEdges, nInlineEdges := nInlineEdges, valueRows := valueRows, valueLabel := valueLabel, anyKindConsts := anyKindConsts }

end GD.Doors
