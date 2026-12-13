/-
GD.DoorsRegs: stage 2 of the door table (name flow of unresolved constructions, kind prefixes, refs and the registry search, conditional edges).
Split of round six from the former single `runUnsafe` of GD/Doors.lean; the code is unchanged.
-/
import GD.DoorsGraph
open Lean Lean.IR

namespace GD.Doors

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
unsafe def stageRegs (cfg : Cfg) (s : St) : IO St := do
  let env := s.env
  let mut rep := s.rep
  let mut fail := s.fail
  let seedRows := s.seedRows
  let dispatch := s.dispatch
  let conds := s.conds
  let ir := s.ir
  let names := s.names
  let family := s.family
  let mut fwd := s.fwd
  let irOnly := s.irOnly
  let initFnOf := s.initFnOf
  let ioUnitInits := s.ioUnitInits
  let refConsts := s.refConsts
  let addEdge := s.addEdge
  let keyedSet := s.keyedSet
  let kindEntries := s.kindEntries
  let nameUnres := s.nameUnres
  let exportOf := s.exportOf
  let implBy := s.implBy
  let externSymOfNode := s.externSymOfNode
  let prefUnres := s.prefUnres
  let dk := s.dk
  let prefDecision := s.prefDecision
  -- the forward reach of the dispatch tables' entries (elaborators, macros, tactics)
  let entryReach : NameSet := Id.run do
    let mut seen : NameSet := {}
    let mut st : Array Name := #[]
    for (_, es) in kindEntries.toList do
      for e in es do
        for m in (family.getD e #[]).push e do
          unless seen.contains m do seen := seen.insert m; st := st.push m
    let mut i := 0
    while h : i < st.size do
      let n := st[i]
      i := i + 1
      for c in fwd.getD n #[] do
        unless seen.contains c do seen := seen.insert c; st := st.push c
    return seen
  let unresInReach := nameUnres.filter fun (n, _, _) => entryReach.contains n
  let unresFns := (unresInReach.map (·.1)).toList.eraseDups
  rep := rep.push s!"NAMEVALUES-REACH\tentry_reach={entryReach.size}\tunresolved_in_reach={unresInReach.size}\tfunctions={unresFns.length}"
  -- KIND FLOW of each unresolved construction in reach: does its value reach the kind position of
  -- a node (sink), escape through a closure or a reference, or stay data?
  let mut callersOf : Std.HashMap Name (Array Name) := {}
  for (a, bs) in irOnly.toList do
    for b in bs do callersOf := callersOf.insert b ((callersOf.getD b #[]).push a)
  let mut papTargets : NameSet := {}
  for n in names do
    if let some (.fdecl _ _ _ b _) := ir.get? n then
      for c in papTargetsOf b #[] do papTargets := papTargets.insert c
  -- positions: (function, mode, index, callee/level): mode 0 = a variable (the construction's
  -- result, level 2), 1 = a parameter at a level, 2 = the function's return (expands to its
  -- callers), 3 = a caller's results of calls to `callee`. Rounds to a fixed point of the return
  -- summaries `retSum` (parameter positions: the level of the result).
  let posKey := fun (fn : Name) (mode i : Nat) (c : Name) => s!"{fn}|{mode}|{i}|{c}"
  let mut posFlag : Std.HashMap String String := {}     -- key -> "sink:..." / "escape:..."
  let mut posSucc : Std.HashMap String (Array String) := {}
  let mut retSum : Std.HashMap String Nat := {}
  let mut nRounds := 0
  let mut posSeen : Std.HashSet String := {}
  -- to a fixed point (round five: `while`, no round bound)
  let mut posChanged := true
  while posChanged do
    nRounds := nRounds + 1
    posFlag := {}
    posSucc := {}
    let mut changedSum := false
    let mut posQueue : Array (Name × Nat × Nat × Name) := #[]
    posSeen := {}
    for (n, _, x) in unresInReach do
      let k := posKey n 0 x .anonymous
      unless posSeen.contains k do posSeen := posSeen.insert k; posQueue := posQueue.push (n, 0, x, .anonymous)
    let retSum0 := retSum
    let retOf := fun (c : Name) (j l : Nat) =>
      if nameOps.contains (baseOf c) then some 2
      else match ir.get? c with
        | some (.fdecl ..) => some (retSum0.getD (posKey c 1 j (Name.mkNum .anonymous l)) 0)
        | _ => none
    let mut pqi := 0
    while h : pqi < posQueue.size do
      let (fn, mode, i, c) := posQueue[pqi]
      pqi := pqi + 1
      let key := posKey fn mode i c
      let mut succ : Array (Name × Nat × Nat × Name) := #[]
      if mode == 2 then
        if papTargets.contains fn then posFlag := posFlag.insert key s!"escape:return of a closure {fn}"
        for g in (callersOf.getD fn #[]).qsort Name.quickLt do succ := succ.push (g, 3, 0, fn)
      else
        match ir.get? fn with
        | some (.fdecl _ xs _ b _) =>
          let lvl : Nat := if mode == 1 then (match c with | .num _ k => k | _ => 2) else 2
          let seeds : Std.HashMap Nat Nat := if mode == 0 then ({} : Std.HashMap Nat Nat).insert i 2
            else if mode == 1 then (if h2 : i < xs.size then ({} : Std.HashMap Nat Nat).insert xs[i].x.idx lvl else {})
            else {}
          let st := (twalk (if mode == 3 then some c else none) retOf b |>.run { lv := seeds }).2
          if let some r := st.sink then posFlag := posFlag.insert key s!"sink:{r}"
          else if let some r := st.escape then posFlag := posFlag.insert key s!"escape:{r}"
          for (callee, j, l) in st.deps do
            unless nameOps.contains (baseOf callee) do
              if (ir.get? callee) matches some (.fdecl ..) then
                succ := succ.push (callee, 1, j, Name.mkNum .anonymous l)
          if mode == 1 then
            if st.retLv > retSum.getD key 0 then retSum := retSum.insert key st.retLv; changedSum := true
            if st.retLv > 0 && papTargets.contains fn && posFlag.get? key == none then
              posFlag := posFlag.insert key s!"escape:return of a closure {fn}"
          else if st.retLv > 0 then succ := succ.push (fn, 2, 0, .anonymous)
        | _ => pure ()
      let mut ks : Array String := #[]
      for (f2, m2, i2, c2) in succ do
        let k2 := posKey f2 m2 i2 c2
        ks := ks.push k2
        unless posSeen.contains k2 do posSeen := posSeen.insert k2; posQueue := posQueue.push (f2, m2, i2, c2)
      posSucc := posSucc.insert key ks
    posChanged := changedSum
  -- which positions reach a flagged one (reverse reach), sinks first
  let mut posRev : Std.HashMap String (Array String) := {}
  for (a, bs) in posSucc.toList do
    for b in bs do posRev := posRev.insert b ((posRev.getD b #[]).push a)
  let flowReach := fun (pfx : String) => Id.run do
    let mut par : Std.HashMap String String := {}
    let mut st : Array String := #[]
    for (k, f) in posFlag.toList do
      if f.startsWith pfx then par := par.insert k k; st := st.push k
    let mut i := 0
    while h : i < st.size do
      let k := st[i]
      i := i + 1
      for a in posRev.getD k #[] do
        unless par.contains a do par := par.insert a k; st := st.push a
    return par
  let sinkPar := flowReach "sink:"
  let escPar := flowReach "escape:"
  let flowEnd := fun (par : Std.HashMap String String) (k0 : String) => Id.run do
    let mut k := k0
    for _ in [0:10000] do
      match par.get? k with
      | some p => if p == k then break else k := p
      | none => break
    return s!"{k} {(posFlag.get? k).getD "?"}"
  -- round four: the IR-level constructions are REPORT ONLY. Every IR declaration maps to the
  -- constant whose code it is (MAP lines below), and every kind position of that code is decided at
  -- the value level (KIND-FROM-DATA), where no lifting has happened; `namebuild` rows now name
  -- constants of the value level.
  let nameDecision : Std.HashMap Name String := {}
  let mut nameAnyStarts : Array Name := #[]
  let mut nUnresSink := 0
  let mut nUnresEsc := 0
  let mut nUnresData := 0
  let mut nUnresHand := 0
  let mut nUnresAny := 0
  let mut nameDecUsed : NameSet := {}
  for (n, op, x) in unresInReach.qsort (fun a b => nameLt a.1 b.1 || (a.1 == b.1 && a.2.2 < b.2.2)) do
    let k := posKey n 0 x .anonymous
    let cls := if sinkPar.contains k then "sink" else if escPar.contains k then "escape" else "data"
    let witness := if cls == "sink" then flowEnd sinkPar k else if cls == "escape" then flowEnd escPar k else "-"
    if cls == "sink" then nUnresSink := nUnresSink + 1
    else if cls == "escape" then nUnresEsc := nUnresEsc + 1
    else nUnresData := nUnresData + 1
    let dec := nameDecision.get? n
    if dec.isSome then nameDecUsed := nameDecUsed.insert n
    let verdict := match cls, dec with
      | "data", _ => "not-a-kind"
      | _, some "notkind" => "hand-notkind"
      | _, some "any" => "any-kind"
      | _, _ => "value-level"
    if verdict == "any-kind" then
      nameAnyStarts := nameAnyStarts.push n; nUnresAny := nUnresAny + 1
    if verdict == "hand-notkind" then nUnresHand := nUnresHand + 1
    rep := rep.push s!"NAME-UNRESOLVED\t{n}\t{op}\tx_{x}\t{cls}\t{verdict}\t{witness}"
  -- ROUND FIVE, PART TWO (ii): KIND-PREFIX. A construction that combines a closed PREFIX of a door
  -- kind (`Lean.Parser.Command`, `Lean.Parser.Tactic`, `Lake.DSL`, `Lean`, ...) with a part whose
  -- value is not known. In reach of a dispatch entry, its flow class decides: `data` (the value
  -- never reaches a node's kind position and never escapes) is not a kind; `sink` / `escape` need a
  -- hand row `strprefix <decl> data|notkind|tree|any <src> <reason>`, and an undecided one gets the
  -- mark any-kind (its callers are C as soon as a C kind exists).
  let mut dkPre : Std.HashMap Name (Array Name) := {}
  for k in dk do
    let mut q := k.getPrefix
    while !q.isAnonymous do
      dkPre := dkPre.insert q ((dkPre.getD q #[]).push k)
      q := q.getPrefix
  let mut prefAny : Array Name := #[]
  let mut prefSeen : Std.HashSet String := {}
  let mut prefUsed : Std.HashSet String := {}
  let mut prefCount : Std.HashMap String Nat := {}
  for (n, x, q) in prefUnres.qsort (fun a b => nameLt a.1 b.1 || (a.1 == b.1 && (a.2.1 < b.2.1 || (a.2.1 == b.2.1 && nameLt a.2.2 b.2.2)))) do
    let some ks := dkPre.get? q | continue
    let sk := s!"{n}|{x}|{q}"
    if prefSeen.contains sk then continue
    prefSeen := prefSeen.insert sk
    let pk := posKey n 0 x .anonymous
    let cls := if !entryReach.contains n then "out-of-reach"
      else if sinkPar.contains pk then "sink" else if escPar.contains pk then "escape" else "data"
    let dec := prefDecision.get? (toString n)
    if dec.isSome then prefUsed := prefUsed.insert (toString n)
    let verdict := match cls, dec with
      | "out-of-reach", _ => "not-in-reach"
      | "data", _ => "data"
      | _, some d => s!"hand-{d}"
      | _, none => "any-kind-undecided"
    if verdict == "any-kind-undecided" || verdict == "hand-any" then prefAny := prefAny.push n
    prefCount := prefCount.insert verdict (prefCount.getD verdict 0 + 1)
    let w := if cls == "sink" then flowEnd sinkPar pk else if cls == "escape" then flowEnd escPar pk else "-"
    rep := rep.push s!"KIND-PREFIX\t{n}\tx_{x}\t{q}\t{(ks.map toString).toList}\t{cls}\t{verdict}\t{w}"
  for (d, c) in prefDecision.toList do
    unless prefUsed.contains d do
      rep := rep.push s!"ERROR\tSTALE strprefix row {d} {c} matches no KIND-PREFIX construction in reach"; fail := true
  rep := rep.push s!"KIND-PREFIX-COUNTS\tconstructions={prefSeen.size}\t{(prefCount.toArray.qsort (fun a b => a.1 < b.1)).toList}"
  let _ := nameDecUsed
  rep := rep.push s!"NAMEFLOW\trounds={nRounds}\tsink={nUnresSink}\tescape={nUnresEsc}\tdata={nUnresData}\tany_kind={nUnresAny}\thand_notkind={nUnresHand}\tpositions={posSeen.size}"
  -- ref edges
  let mut nRefEdges := 0
  let mut nCut := 0
  for (c, f) in initFnOf do
    fwd := addEdge fwd c f; nRefEdges := nRefEdges + 1
  -- REGISTRIES (finding F2 of the first review): a builtin `IO.Ref` constant that an initializer
  -- touches, directly or through helper functions (`addLinter`, `registerDerivingHandler`,
  -- `addBuiltinCodeBlockExpander`, ...; `regHelperDepth` call levels below the initializer's own
  -- code). Every registry needs a hand decision `registry <ref> follow|cut <src> <reason>` in the
  -- seed file; one without a decision fails the run. `follow`: ref -> every initializer that
  -- touches it (its readers reach every entry); `cut`: no edge (the reason says why rule E stays
  -- sound). The initializers are the IO-unit ones (`[builtin_init]`/`[init]` without a target)
  -- and the initializer functions of initialized constants other than the ref itself.
  let hasAt := fun (n : Name) => n.components.contains (.str .anonymous "_at_")
  let initFnSet : NameSet := initFnOf.foldl (fun s (_, f) => s.insert f) {}
  let initConstSet : NameSet := initFnOf.foldl (fun s (c, _) => s.insert c) {}
  -- round five, item 2: the bounded search of round four (`regHelperDepth` levels) is kept ONLY to
  -- measure against: the fixpoint search below must contain every pair it finds (checked, ERROR
  -- REG-FIXPOINT-MISSES), and `--reg-search fixpoint` (the default) feeds the table from the fixpoint.
  let regHelperDepth := 2
  -- (ref, initializer, helper or `-`)
  let mut regTouchB : Array (Name × Name × Name) := #[]
  let initializers : Array (Name × Name) :=
    ioUnitInits.map (fun w => (w, .anonymous)) ++ initFnOf.map (fun (c, f) => (f, c))
  for (w, own) in initializers do
    -- the initializer's own code: its family, without other contexts' specializations
    let fam0 := ((family.getD (baseOf w) #[]).filter (fun m => !hasAt m || rootOf m == rootOf w)).push w
    let mut touchedVia : Std.HashMap Name Name := {}
    let mut seenFn : NameSet := fam0.foldl (·.insert ·) {}
    let mut frontier : Array (Name × Name) := fam0.map (·, Name.anonymous)
    for lvl in [0:regHelperDepth + 1] do
      let mut next : Array (Name × Name) := #[]
      for (m, via) in frontier do
        for r in fwd.getD m #[] do
          if r == own || r == w then continue
          if refConsts.contains r || keyedSet.contains r then
            unless touchedVia.contains r do touchedVia := touchedVia.insert r via
          else if lvl < regHelperDepth && !initFnSet.contains r && !initConstSet.contains r
              && !isClosedTerm r && !seenFn.contains r then
            seenFn := seenFn.insert r
            let via' := if via.isAnonymous then r else via
            let famR := ((family.getD (baseOf r) #[]).filter (fun x => !hasAt x || rootOf x == rootOf r)).push r
            for x in famR do next := next.push (x, via')
        pure ()
      frontier := next
    for (r, via) in touchedVia.toList do regTouchB := regTouchB.push (r, w, via)
  -- FIXPOINT SEARCH (round five, item 2): no depth bound. The same descent rule as above (a callee
  -- is descended into unless it is a ref or keyed table, an initializer function, an initialized
  -- constant or a closed term; a descended callee brings its own family), but to a fixed point:
  -- touched(x) = refs x references directly ∪ touched(y) for every descended successor y. Computed
  -- once over the nodes reachable from the initializers (one forward reach), as bit sets iterated
  -- in DFS post-order until nothing changes. Every pair of the bounded search is contained (the
  -- bounded search is the same descent cut at a depth), and the run checks it.
  -- ROUND SIX (F1): the fixpoint search descends along the RUN GRAPH only (GD/DoorsRun.lean): a
  -- call (`fap`), or a function value (`pap`) that is applied in the body or handed to a parameter
  -- the callee applies (to a fixed point over the IR), plus the extern -> export and
  -- implemented_by edges. A value only stored (a constructor field, a store-only extern, a
  -- parameter the callee does not apply) is not descended into. The bounded search above keeps
  -- the full graph of round four, so `bounded_pairs_missing` measures what the run rule removes.
  let mut rfns : Array (Name × RFn) := #[]
  for n in names do
    if let some (.fdecl _ xs _ b _) := ir.get? n then rfns := rfns.push (n, rfnOf xs b)
  let (runG, runRounds) := runGraph rfns
  let mut runFwd := runG
  for (n, sym) in externSymOfNode.toList do
    if let some g := exportOf.get? sym then runFwd := addEdge runFwd n g
  for (c, t) in implBy do runFwd := addEdge runFwd c t
  let nRunEdges := runFwd.fold (fun a _ es => a + es.size) 0
  IO.eprintln s!"TIME rungraph rounds={runRounds} edges={nRunEdges}"
  let plant := (← IO.getEnv "DOORS_PLANT").getD ""
  for e in runGraphSelfTest (if plant == "selftest-store" then storeOnly.erase ``ST.Prim.Ref.swap else storeOnly) do
    rep := rep.push s!"ERROR\tRUNGRAPH-SELFTEST\t{e}"; fail := true
  rep := rep.push s!"RUNGRAPH\tbodies={rfns.size}\trounds={runRounds}\trun_edges={nRunEdges}\tselftest_cases=5"
  let descOk := fun (r : Name) => !(refConsts.contains r || keyedSet.contains r) && !initFnSet.contains r
      && !initConstSet.contains r && !isClosedTerm r
  let famOf := fun (r : Name) => ((family.getD (baseOf r) #[]).filter (fun x => !hasAt x || rootOf x == rootOf r)).push r
  let mut fIdx : Std.HashMap Name Nat := {}
  let mut fNodes : Array Name := #[]
  let mut fSucc : Array (Array Nat) := #[]
  let mut fDirect : Array (Array Nat) := #[]
  let mut refIdx : Std.HashMap Name Nat := {}
  let mut refNames : Array Name := #[]
  for (w, _) in initializers do
    let fam0 := ((family.getD (baseOf w) #[]).filter (fun m => !hasAt m || rootOf m == rootOf w)).push w
    for m in fam0 do
      unless fIdx.contains m do fIdx := fIdx.insert m fNodes.size; fNodes := fNodes.push m
  let mut famCache : Std.HashMap Name (Array Name) := {}
  let mut fi := 0
  while fi < fNodes.size do
    let x := fNodes[fi]!
    fi := fi + 1
    let mut ss : Array Nat := #[]
    let mut ds : Array Nat := #[]
    for r in runFwd.getD x #[] do
      if refConsts.contains r || keyedSet.contains r then
        match refIdx.get? r with
        | some j => ds := ds.push j
        | none => refIdx := refIdx.insert r refNames.size; ds := ds.push refNames.size; refNames := refNames.push r
      else if descOk r then
        -- famOf scans the family of r's base (thousands of `_at_` specializations for a generic
        -- function): computed once per callee
        let fam ← match famCache.get? r with
          | some f => pure f
          | none => do
            let f := famOf r
            famCache := famCache.insert r f
            pure f
        for y in fam do
          match fIdx.get? y with
          | some j => ss := ss.push j
          | none => fIdx := fIdx.insert y fNodes.size; ss := ss.push fNodes.size; fNodes := fNodes.push y
    fSucc := fSucc.push ss
    fDirect := fDirect.push ds
  let fN := fNodes.size
  IO.eprintln s!"TIME regsearch reach nodes={fN} refs={refNames.size}"
  let nb := (refNames.size + 7) / 8
  let emptyBits : ByteArray := ByteArray.mk (Array.replicate nb 0)
  let mut touched : Array ByteArray := Array.replicate fN emptyBits
  for v in [0:fN] do
    let mut b := emptyBits
    for j in fDirect[v]! do
      b := b.set! (j / 8) (b.get! (j / 8) ||| ((1 : UInt8) <<< (j % 8).toUInt8))
    touched := touched.set! v b
  -- DFS post-order (iterative)
  let mut stateB : ByteArray := ByteArray.mk (Array.replicate fN 0)
  let mut order : Array Nat := #[]
  for s0 in [0:fN] do
    if stateB.get! s0 == 0 then
      stateB := stateB.set! s0 1
      let mut stack : Array (Nat × Nat) := #[(s0, 0)]
      while !stack.isEmpty do
        let (v, k) := stack.back!
        let sv := fSucc[v]!
        if k < sv.size then
          stack := stack.set! (stack.size - 1) (v, k + 1)
          let u := sv[k]!
          if stateB.get! u == 0 then
            stateB := stateB.set! u 1; stack := stack.push (u, 0)
        else
          stateB := stateB.set! v 2; order := order.push v; stack := stack.pop
  let mut fRounds := 0
  let mut fChanged := true
  while fChanged do
    fChanged := false
    fRounds := fRounds + 1
    for v in order do
      let mut cur := touched[v]!
      let mut ch := false
      for u in fSucc[v]! do
        if u != v then
          let tu := touched[u]!
          for bi in [0:nb] do
            let o := cur.get! bi ||| tu.get! bi
            if o != cur.get! bi then cur := cur.set! bi o; ch := true
      if ch then touched := touched.set! v cur; fChanged := true
  IO.eprintln s!"TIME regsearch fixpoint rounds={fRounds}"
  let hasBit := fun (b : ByteArray) (j : Nat) => (b.get! (j / 8) >>> (j % 8).toUInt8) &&& 1 == 1
  let mut regTouchF : Array (Name × Name × Name) := #[]
  for (w, own) in initializers do
    let fam0 := ((family.getD (baseOf w) #[]).filter (fun m => !hasAt m || rootOf m == rootOf w)).push w
    let mut acc := emptyBits
    for m in fam0 do
      if let some v := fIdx.get? m then
        let tv := touched[v]!
        for bi in [0:nb] do acc := acc.set! bi (acc.get! bi ||| tv.get! bi)
    for j in [0:refNames.size] do
      if hasBit acc j then
        let r := refNames[j]!
        if r == own || r == w then continue
        -- the witness helper is computed later, for the reported writers only (viaOfF)
        regTouchF := regTouchF.push (r, w, .anonymous)
  IO.eprintln s!"TIME regsearch pairs={regTouchF.size}"
  let fPairs : Std.HashSet (Name × Name) := regTouchF.foldl (fun s (r, w, _) => s.insert (r, w)) {}
  let mut nMiss := 0
  for (r, w, _) in regTouchB do
    unless fPairs.contains (r, w) do
      nMiss := nMiss + 1
      -- a bounded pair the run-graph fixpoint does not contain reached its registry only through a
      -- stored function value or a kind-literal / table edge (the bounded search uses the full
      -- graph): an ERROR when the fixpoint is shipped, a measured line when the bounded search is
      if cfg.regSearch == "fixpoint" then
        rep := rep.push s!"ERROR\tREG-FIXPOINT-MISSES\t{r}\t{w}"; fail := true
      else
        rep := rep.push s!"REG-FIXPOINT-MISS\t{r}\t{w}"
  let regsOf := fun (xs : Array (Name × Name × Name)) => xs.foldl (fun (s : NameSet) (r, _, _) => if keyedSet.contains r then s else s.insert r) {}
  let regsB := regsOf regTouchB
  let regsF := regsOf regTouchF
  for r in (regsF.toList.toArray.qsort nameLt) do
    unless regsB.contains r do
      rep := rep.push s!"REG-NEW-BY-FIXPOINT\t{r}\tat {declLoc env r}"
  rep := rep.push s!"REGSEARCH\tmode={cfg.regSearch}\treach_nodes={fN}\trefs={refNames.size}\trounds={fRounds}\tbounded_pairs={regTouchB.size}\tfixpoint_pairs={regTouchF.size}\tbounded_registries={regsB.size}\tfixpoint_registries={regsF.size}\tbounded_pairs_missing={nMiss}"
  if cfg.regSearch != "fixpoint" && cfg.regSearch != "bounded" then
    rep := rep.push s!"ERROR\t--reg-search {cfg.regSearch} is neither fixpoint nor bounded"; fail := true
  let nNewF := (regsF.toList.filter (fun r => !regsB.contains r)).length
  let regNote := s!"run-graph fixpoint: {regsF.size} registries ({nNewF} not in the bounded set), {regTouchF.size} pairs, {nMiss} of the {regTouchB.size} bounded pairs not contained"
  let regTouch := if cfg.regSearch == "bounded" then regTouchB else regTouchF
  -- the decisions
  let mut regDecision : Std.HashMap Name (String × String × String) := {}
  for r in seedRows do
    if let "registry" :: ref :: d :: src :: rest := r.toList then
      regDecision := regDecision.insert ref.toName (d, src, " ".intercalate rest)
  let mut registries : Std.HashMap Name (Array (Name × Name)) := {}
  for (r, w, via) in regTouch do
    unless keyedSet.contains r do
      registries := registries.insert r ((registries.getD r #[]).push (w, via))
  let mut nRegFollow := 0
  let mut nRegCut := 0
  for (r, ws) in registries.toArray.qsort (fun a b => nameLt a.1 b.1) do
    let ws := ws.qsort (fun a b => nameLt a.1 b.1)
    let tyFn := match env.find? r with
      | some info => if holdsFn env 4 info.type.getAppArgs.back! then "fn" else "data"
      | none => "?"
    -- the witness helpers (first call level below the initializer), for the first writers only
    let viaOfF := fun (w : Name) => Id.run do
      let fam0 := ((family.getD (baseOf w) #[]).filter (fun m => !hasAt m || rootOf m == rootOf w)).push w
      if fam0.any (fun m => (runFwd.getD m #[]).contains r) then return Name.anonymous
      let some j := refIdx.get? r | return Name.anonymous
      for m in fam0 do
        for x in runFwd.getD m #[] do
          if x != w && descOk x then
            if (famOf x).any (fun y => match fIdx.get? y with | some v => hasBit touched[v]! j | none => false) then
              return x
      return Name.anonymous
    let ws := if cfg.regSearch == "bounded" then ws else (ws.take 12).map (fun (w, _) => (w, viaOfF w)) ++ ws.drop 12
    let helpers := (ws.map (fun (_, v) => toString v)).toList.eraseDups.filter (· != "[anonymous]")
    match regDecision.get? r with
    | some (d, src, why) =>
      if d == "follow" then
        nRegFollow := nRegFollow + 1
        for (w, _) in ws do fwd := addEdge fwd r w; nRefEdges := nRefEdges + 1
      else if d == "cut" then
        nRegCut := nRegCut + 1
        nCut := nCut + ws.size
        if why.startsWith "data" && tyFn != "data" then
          rep := rep.push s!"ERROR\tregistry {r} is cut as data but its value type holds a function"; fail := true
      else
        rep := rep.push s!"ERROR\tregistry {r}: decision {d} is neither follow nor cut"; fail := true
      rep := rep.push s!"REGISTRY\t{r}\t{d}\t{tyFn}\t{src}\twriters={ws.size}\tvia {",".intercalate (helpers.take 6)}\tat {declLoc env r}"
    | none =>
      rep := rep.push s!"ERROR\tREGISTRY-UNDECIDED\t{r}\t{tyFn}\twriters={ws.size}\tvia {",".intercalate (helpers.take 6)}\tat {declLoc env r}"
      fail := true
  for (r, (d, _, _)) in regDecision.toList do
    unless registries.contains r do
      rep := rep.push s!"STALE\tregistry row {r} {d} matches no registry"; fail := true
  -- keyed tables touched by initializers: the dispatch tables are cut (their writers counted), the
  -- others are followed from the table to its entries (table -> entry edges above)
  for (r, _, _) in regTouch do
    if dispatch.contains r then nCut := nCut + 1
  -- conditional edges: removed from the graph, kept for the second reach
  let mut condEdges : Array (Name × Name × String × Array Name) := #[]
  for (f, t, c, always) in conds do
    let fromFam := (family.getD f #[]).push f
    let toFam := (family.getD t #[]).push t
    let mut n := 0
    for m in fromFam do
      let outs := fwd.getD m #[]
      let keep := outs.filter (fun x => !toFam.contains x)
      if keep.size != outs.size then
        for x in outs do
          if toFam.contains x then condEdges := condEdges.push (m, x, c, always); n := n + 1
        fwd := fwd.insert m keep
    rep := rep.push s!"COND\t{f} -> {t}\t{c}\tedges={n}"
    if n == 0 then
      rep := rep.push s!"ERROR\tcond row {f} -> {t} matches no edge"; fail := true
  return { s with rep := rep, fail := fail, fwd := fwd, prefAny := prefAny, nRefEdges := nRefEdges, nCut := nCut, hasAt := hasAt, runFwd := runFwd, regNote := regNote, regDecision := regDecision, registries := registries, nRegFollow := nRegFollow, nRegCut := nRegCut, condEdges := condEdges }

end GD.Doors
