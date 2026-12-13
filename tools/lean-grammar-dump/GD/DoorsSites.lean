/-
GD.DoorsSites: stage 4 of the door table (the reverse graph, the seed check, the sites and their classes, the kind rows and the hooks).
Split of round six from the former single `runUnsafe` of GD/Doors.lean; the code is unchanged.
-/
import GD.DoorsValueLevel
open Lean Lean.IR

namespace GD.Doors

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
unsafe def stageSites (_cfg : Cfg) (s : St) : IO St := do
  let env := s.env
  let mut rep := s.rep
  let mut fail := s.fail
  let seedRows := s.seedRows
  let siteRows := s.siteRows
  let parserKinds := s.parserKinds
  let ir := s.ir
  let names := s.names
  let family := s.family
  let fwd := s.fwd
  let irOnly := s.irOnly
  let exportOf := s.exportOf
  let initFnOf := s.initFnOf
  let externSymOfNode := s.externSymOfNode
  let kindEntries := s.kindEntries
  let prefAny := s.prefAny
  let regDecision := s.regDecision
  let condEdges := s.condEdges
  let constPieces := s.constPieces
  let anyKindConsts := s.anyKindConsts
  -- reverse graph
  let mut rev : Std.HashMap Name (Array Name) := {}
  let mut nEdges := 0
  for (a, bs) in fwd.toList do
    for b in bs do
      rev := rev.insert b ((rev.getD b #[]).push a); nEdges := nEdges + 1
  for (b, as) in rev.toList do rev := rev.insert b (as.qsort Name.quickLt)
  -- 4. seeds
  let mut seedConsts : NameSet := {}
  let mut seedSyms : Std.HashSet String := {}
  let mut excluded : Std.HashSet String := {}
  for r in seedRows do
    match r.toList with
    | "seed" :: sym :: _ => seedSyms := seedSyms.insert sym
    | "exclude" :: sym :: _ => excluded := excluded.insert sym
    | "dispatch" :: _ => pure ()
    | "registry" :: _ => pure ()
    | _ => rep := rep.push s!"WARN\tbad seed row {r}"
  -- completeness: every door-like extern / export symbol is a seed or excluded
  let mut doorSyms : Std.HashMap String (Array Name) := {}
  for (n, s) in externSymOfNode.toList do
    if isDoorLike s then doorSyms := doorSyms.insert s ((doorSyms.getD s #[]).push n)
  for (s, c) in exportOf.toList do
    if isDoorLike s then doorSyms := doorSyms.insert s ((doorSyms.getD s #[]).push c)
  for (s, ns) in doorSyms.toList.toArray.qsort (fun a b => a.1 < b.1) do
    let cls := if seedSyms.contains s then "seed" else if excluded.contains s then "excluded" else "UNLISTED"
    rep := rep.push s!"EXTERN\t{s}\t{cls}\t{" ".intercalate ((ns.qsort nameLt).map toString).toList}"
    if cls == "UNLISTED" then fail := true
  for s in seedSyms.toList do
    unless doorSyms.contains s do
      rep := rep.push s!"ERROR\tseed symbol {s} is not an extern/export of the environment"; fail := true
  for (n, s) in externSymOfNode.toList do
    if seedSyms.contains s then seedConsts := seedConsts.insert (baseOf n)
  -- seed nodes: IR decls whose root is a seed constant, or whose extern symbol is a seed symbol
  let mut seedNodes : NameSet := {}
  for n in names do
    if seedConsts.contains (baseOf n) && !isClosedTerm n then seedNodes := seedNodes.insert n
    if let some s := externSymOfNode.get? n then
      if seedSyms.contains s then seedNodes := seedNodes.insert n
  for c in seedConsts.toList do
    seedNodes := seedNodes.insert c
    unless ir.contains c || env.contains c do
      rep := rep.push s!"ERROR\tseed constant {c} not in the environment"; fail := true
  -- 5. sites, with transparent wrappers
  let mut cls : Std.HashMap String (String × String) := {}
  for r in siteRows do
    match r.toList with
    | "site" :: root :: c :: src :: _ => cls := cls.insert root (c, src)
    | "cond" :: _ => pure ()
    | "parse" :: _ => pure ()
    | "attr" :: _ => pure ()
    | "rsite" :: _ => pure ()
    | "hook" :: _ => pure ()
    | "attrnot" :: _ => pure ()
    | "excuse" :: _ => pure ()
    | "namebuild" :: _ => pure ()
    | "attredge" :: _ => pure ()
    | "doorkind" :: _ => pure ()
    | "strlit" :: _ => pure ()
    | "strprefix" :: _ => pure ()
    | "feed" :: _ => pure ()
    | "condtime" :: _ => pure ()
    | _ => rep := rep.push s!"WARN\tbad site row {r}"
  let mut sites : Std.HashMap Name (Array (Name × Name)) := {}  -- root -> (caller, seed node)
  let mut everSite : Std.HashSet String := {}
  let mut changed := true
  let mut rounds := 0
  while changed && rounds < 20 do
    changed := false
    rounds := rounds + 1
    sites := {}
    for s in seedNodes.toList do
      for u in rev.getD s #[] do
        unless seedNodes.contains u do
          let r := rootOf u
          sites := sites.insert r ((sites.getD r #[]).push (u, s))
    for (r, _) in sites.toList do
      everSite := everSite.insert (toString r)
      if (cls.get? (toString r)).map (·.1) == some "T" then
        for m in family.getD r #[r] do
          unless seedNodes.contains m do seedNodes := seedNodes.insert m; changed := true
        unless seedNodes.contains r do seedNodes := seedNodes.insert r; changed := true
  let siteRoots := sites.toArray.map (·.1) |>.qsort nameLt
  let mut cStarts : Array Name := #[]
  let mut rStarts : Array Name := #[]
  let mut rClassStarts : Array Name := #[]
  let mut nUnclassified := 0
  let mut classCount : Std.HashMap String Nat := {}
  for r in siteRoots do
    let calls := (sites.getD r #[]).qsort (fun a b => nameLt a.1 b.1 || (a.1 == b.1 && nameLt a.2 b.2))
    let (c, src) := (cls.get? (toString r)).getD ("UNCLASSIFIED", "-")
    classCount := classCount.insert c ((classCount.getD c 0) + 1)
    let callees := calls.map (fun (u, s) => s!"{u}->{s}")
    rep := rep.push s!"SITE\t{r}\t{c}\t{src}\tat {declLoc env r}\t{" ".intercalate callees.toList}"
    if c == "UNCLASSIFIED" then nUnclassified := nUnclassified + 1
    for (u, _) in calls do
      if c == "C" || c == "UNCLASSIFIED" then cStarts := cStarts.push u
      else if c == "RA" then rStarts := rStarts.push u
      else if c == "R" then rClassStarts := rClassStarts.push u
  for (r, (c, _)) in cls.toList do
    unless everSite.contains r do
      rep := rep.push s!"STALE\tsite row {r} {c} matches no call site"; fail := true
  -- R SITES AS ROWS (finding F3 of the first review): every R site (not RA: those make `attr`
  -- rows) needs a hand row `rsite <root> <named-by> <when> <src> <what>`: what names the constant
  -- it evaluates (`decl:<how>` = a declaration of the user, e.g. an explicit `autoParam T c`;
  -- `attr:<a>`, `init`, `toolchain` otherwise) and when it runs. Written as
  -- `site <root> R <named-by> <when>`.
  let mut siteOut : Array String := #[]
  let mut rsites : Std.HashMap String (String × String) := {}
  for r in siteRows do
    if let "rsite" :: root :: by_ :: when :: _ := r.toList then rsites := rsites.insert root (by_, when)
  for r in siteRoots do
    let rs := toString r
    let c := (cls.get? rs).map (·.1)
    if c == some "R" then
      match rsites.get? rs with
      | some (by_, when) => siteOut := siteOut.push s!"site\t{rs}\tR\t{by_}\t{when}"
      | none => rep := rep.push s!"ERROR\tR site {rs} has no rsite row"; fail := true
    else if c == some "RA" then
      -- an RA site that ALSO evaluates a constant named by data (G5: a ParserDescr's `parser n`):
      -- it keeps its attribute rows and gets a site row
      if let some (by_, when) := rsites.get? rs then siteOut := siteOut.push s!"site\t{rs}\tR\t{by_}\t{when}"
  for (rs, _) in rsites.toList do
    let c := (cls.get? rs).map (·.1)
    unless (c == some "R" || c == some "RA") && siteRoots.contains rs.toName do
      rep := rep.push s!"STALE\trsite row {rs} is not an R site"; fail := true
  -- 6. reach
  let cParent := reverseReach rev cStarts
  let mut rev2 := rev
  for (a, b, _, _) in condEdges do
    rev2 := rev2.insert b ((rev2.getD b #[]).push a)
  let cParent2 := reverseReach rev2 cStarts
  -- attribute rows: an RA site within `attrDepth` IR-reference edges of the attribute's
  -- declaration (its initializer, the closures it registers), with no kind-literal, table or ref
  -- edge: the attribute's own code evaluates the tagged constant, not code it reaches through
  -- general elaboration
  let mut revIR : Std.HashMap Name (Array Name) := {}
  for (a, bs) in irOnly.toList do
    for b in bs do revIR := revIR.insert b ((revIR.getD b #[]).push a)
  for (a, t) in initFnOf do revIR := revIR.insert t ((revIR.getD t #[]).push a)
  for (b, as) in revIR.toList do revIR := revIR.insert b (as.qsort Name.quickLt)
  let attrDepth := 8
  let stateDepth := 2
  let stateUseMax := 40
  let rParent := Id.run do
    let mut parent : Std.HashMap Name Name := {}
    let mut frontier : Array Name := #[]
    for x in rStarts do
      unless parent.contains x do parent := parent.insert x x; frontier := frontier.push x
    for _ in [0:attrDepth] do
      let mut next : Array Name := #[]
      for n in frontier do
        for c in revIR.getD n #[] do
          unless parent.contains c do parent := parent.insert c n; next := next.push c
      frontier := next
    return parent
  let anyTargets := names.filter fun n =>
    let r := baseOf n
    -- the run-time parser: parsing a category or a command from a string, and the general
    -- `ParserFn.run`; each caller is classified (`parse` rows: any / data / frontend)
    r == `Lean.Parser.runParserCategory || r == `Lean.Parser.parseCommand || r == `Lean.Parser.ParserFn.run
  -- the callers of the run-time parser, by root, classified by hand rows `parse <root> any|data`:
  -- `any` = the parsed tree is elaborated (it can be of any kind), `data` = the tree is read as
  -- data and never elaborated; an unclassified caller counts as `any`
  let mut parseCls : Std.HashMap String String := {}
  for r in siteRows do
    if let "parse" :: root :: c :: _ := r.toList then parseCls := parseCls.insert root c
  let anySet : NameSet := anyTargets.foldl (·.insert ·) {}
  let mut anyStarts : Array Name := #[]
  let mut parseRoots : Std.HashMap String String := {}
  for t in anyTargets do
    for u in rev.getD t #[] do
      unless anySet.contains u do
        let r := toString (rootOf u)
        let c := (parseCls.get? r).getD "UNCLASSIFIED"
        parseRoots := parseRoots.insert r s!"{c}\tat {declLoc env (rootOf u)}"
        -- `inforce`: the parse runs only on text that a user registration produced (that
        -- registration is in force, InForce of rule E), e.g. expandUserTactic
        if c != "data" && c != "frontend" && c != "inforce" then anyStarts := anyStarts.push u
  -- KIND-PREFIX constructions decided `any` or undecided (round five, part two): the mark any-kind
  for n in prefAny do anyStarts := anyStarts.push n
  -- KIND-FROM-DATA decided `any` (hand rows): the constant's pieces get the mark any-kind
  for c in anyKindConsts do
    for u in constPieces.getD c #[] do anyStarts := anyStarts.push u
  for (r, c) in parseRoots.toList do rep := rep.push s!"PARSE\t{r}\t{c}"
  for (r, c) in parseCls.toList do
    unless parseRoots.contains r do
      rep := rep.push s!"STALE\tparse row {r} {c} matches no caller"; fail := true
  let anyParent := reverseReach rev anyStarts
  -- conditional reaches, one per condition label (and one with every conditional edge, for a path
  -- that needs two conditions)
  let condLabels := (condEdges.map (·.2.2.1)).toList.eraseDups.toArray.qsort (· < ·)
  let mut condReach : Array (String × Std.HashMap Name Name × Std.HashMap Name Name) := #[]
  for lab in condLabels do
    let mut revL := rev
    for (a, b, c, _) in condEdges do
      if c == lab then revL := revL.insert b ((revL.getD b #[]).push a)
    condReach := condReach.push (lab, reverseReach revL cStarts, reverseReach revL anyStarts)
  if condLabels.size > 1 then
    condReach := condReach.push (",".intercalate condLabels.toList, cParent2, reverseReach rev2 anyStarts)
  -- 7. kind rows
  let mut rows : Array String := siteOut
  let mut nKindsC := 0
  let mut nAny := 0
  let kinds := kindEntries.toArray.map (·.1) |>.qsort nameLt
  for k in kinds do
    -- the kind's entries, and its parser when the kind is a parser declaration (parse-time code)
    let es := (kindEntries.getD k #[]).qsort nameLt
    let es := if ir.contains k && !es.contains k then es.push k else es
    let mut hit : Option (Name × Array Name) := none
    for e in es do
      if hit.isNone then
        for m in (family.getD e #[]).push e do
          if hit.isNone && cParent.contains m then hit := some (e, pathOf cParent m)
    -- the any-kind reach is computed for EVERY kind (finding F4 of the first review); an
    -- unconditional reason (C site, then any-kind) wins over a conditional one
    let mut anyHit : Option (Name × Array Name) := none
    for e in es do
      if anyHit.isNone then
        for m in (family.getD e #[]).push e do
          if anyHit.isNone && anyParent.contains m then anyHit := some (e, pathOf anyParent m)
    if let some (e, path) := anyHit then
      rep := rep.push s!"ANYREACH\t{k}\tvia {e}: {" <- ".intercalate (path.map toString).reverse.toList}"
    -- which conditions a path uses
    let condOf := fun (path : Array Name) => Id.run do
      let mut out : Array (String × Array Name) := #[]
      for i in [0:path.size - 1] do
        for (a, b, c, al) in condEdges do
          if path[i]! == a && path[i+1]! == b then out := out.push (c, al)
      return out
    match hit, anyHit with
    | some (e, path), _ =>
      let site := rootOf path.back!
      rows := rows.push s!"kind\t{k}\tC\t{site}"
      nKindsC := nKindsC + 1
      rep := rep.push s!"KIND\t{k}\tC\t{site}\tvia {e}: {" <- ".intercalate (path.map toString).reverse.toList}"
    | none, some (e, path) =>
      rows := rows.push s!"kind\t{k}\tC\tany-kind:{rootOf path.back!}"
      nKindsC := nKindsC + 1; nAny := nAny + 1
      rep := rep.push s!"KIND\t{k}\tC\tany-kind\tvia {e}: {" <- ".intercalate (path.map toString).reverse.toList}"
    | none, none =>
      -- round 4b, item 4: THE CONDITIONS SIT ON THE NODES THAT CARRY THEM. A kind that reaches a C
      -- site (or the run-time parser) only through a conditional edge gets NO row: the condition is
      -- a property of a carrier node (`decide` with its optConfig, `versoCommentBody`), and the
      -- carrier kind gets the row (below). The driver tests every node of the tree (the command and
      -- the expansions it follows) against the carrier rows. Exception: a kind listed in the cond
      -- row's always-column (`native_decide`: the condition always holds) keeps an unconditional row.
      -- The containers are listed in the report (`KIND-CONTAINER`).
      let mut uncond : Option String := none
      for (lab, cP, aP) in condReach do
        let mut h : Option (Name × Array Name × Bool) := none
        for e in es do
          if h.isNone then
            for m in (family.getD e #[]).push e do
              if h.isNone && cP.contains m then h := some (e, pathOf cP m, false)
          if h.isNone then
            for m in (family.getD e #[]).push e do
              if h.isNone && aP.contains m then h := some (e, pathOf aP m, true)
        if let some (e, path, isAny) := h then
          let cs := (condOf path)
          let site := if isAny then s!"any-kind:{rootOf path.back!}" else toString (rootOf path.back!)
          if cs.isEmpty then pure ()  -- reached without the label's edges: covered by another label
          else if cs.all (fun (_, al) => al.contains k) then
            if uncond.isNone then uncond := some site
            rep := rep.push s!"KIND\t{k}\tC-always\t{lab}\t{site}\tvia {e}: {" <- ".intercalate (path.map toString).reverse.toList}"
          else
            let cond := ",".intercalate (cs.map (·.1)).toList.eraseDups
            rep := rep.push s!"KIND-CONTAINER\t{k}\t{cond}\t{site}\tvia {e}: {" <- ".intercalate (path.map toString).reverse.toList}"
      if let some site := uncond then
        rows := rows.push s!"kind\t{k}\tC\t{site}"
        nKindsC := nKindsC + 1
  -- CARRIER ROWS (round 4b, item 4): for each condition label `<test>@<carrier kind>`, the heads of
  -- its conditional edges, with every conditional edge in the graph, reach a C site or the run-time
  -- parser; the carrier kind gets the row `kind <carrier> C <site>` when the test is `node` (the
  -- node's presence is the condition) and `kind <carrier> C <site> <test>` otherwise.
  let anyParent2 := reverseReach rev2 anyStarts
  let mut nCarrier := 0
  for lab in condLabels do
    let parts := lab.splitOn "@"
    let test := parts[0]!
    let carrier := (parts.getD 1 "").toName
    if carrier.isAnonymous then
      rep := rep.push s!"ERROR\tcond label {lab} names no carrier kind (<test>@<kind>)"; fail := true
      continue
    unless parserKinds.contains carrier || kindEntries.contains carrier || env.contains carrier do
      rep := rep.push s!"ERROR\tcond label {lab}: carrier {carrier} is not a syntax kind of the toolchain"; fail := true
    let heads := ((condEdges.filter (fun (_, _, c, _) => c == lab)).map (·.2.1)).qsort nameLt
    let mut h : Option (String × Array Name) := none
    -- first with this label's edges only (the carrier's own reason), then with every conditional edge
    for (l2, cP, aP) in condReach do
      if l2 == lab then
        for b in heads do
          if h.isNone && cP.contains b then h := some (toString (rootOf (pathOf cP b).back!), pathOf cP b)
        for b in heads do
          if h.isNone && aP.contains b then h := some (s!"any-kind:{rootOf (pathOf aP b).back!}", pathOf aP b)
    for b in heads do
      if h.isNone && cParent2.contains b then h := some (toString (rootOf (pathOf cParent2 b).back!), pathOf cParent2 b)
    for b in heads do
      if h.isNone && anyParent2.contains b then h := some (s!"any-kind:{rootOf (pathOf anyParent2 b).back!}", pathOf anyParent2 b)
    match h with
    | some (site, path) =>
      nCarrier := nCarrier + 1
      rows := rows.push (if test == "node" then s!"kind\t{carrier}\tC\t{site}" else s!"kind\t{carrier}\tC\t{site}\t{test}")
      rep := rep.push s!"CARRIER\t{carrier}\t{test}\t{site}\tvia {" <- ".intercalate (path.map toString).reverse.toList}"
    | none =>
      rep := rep.push s!"ERROR\tcond label {lab}: its conditional edges reach no C site (the cond row is stale)"; fail := true
  -- ALWAYS-RUN HOOKS (hand rows `hook <root> <src> <note>` of the site file: code Lean runs for
  -- every command or every file without a choice by kind: the command loop, runLinters, import)
  -- and the FOLLOWED registries: whether each reaches a C site or the run-time parser. A hook that
  -- does makes every command a door: it is written as a row `hook <root> C <site> [cond]`.
  let reachOf := fun (starts : Array Name) => Id.run do
    let mut out : Array String := #[]
    let mut found := false
    for m in starts do
      if !found && cParent.contains m then
        found := true; out := out.push s!"C\t{rootOf (pathOf cParent m).back!}\t{" <- ".intercalate ((pathOf cParent m).map toString).reverse.toList}"
    for m in starts do
      if !found && anyParent.contains m then
        found := true; out := out.push s!"C\tany-kind:{rootOf (pathOf anyParent m).back!}\t{" <- ".intercalate ((pathOf anyParent m).map toString).reverse.toList}"
    if !found then
      for (lab, cP, aP) in condReach do
        let mut f2 := false
        for m in starts do
          if !f2 && cP.contains m then
            f2 := true; out := out.push s!"C-cond {lab}\t{rootOf (pathOf cP m).back!}\t{" <- ".intercalate ((pathOf cP m).map toString).reverse.toList}"
          if !f2 && aP.contains m then
            f2 := true; out := out.push s!"C-cond {lab}\tany-kind:{rootOf (pathOf aP m).back!}\t{" <- ".intercalate ((pathOf aP m).map toString).reverse.toList}"
    return out
  let mut nHooks := 0
  let mut nHooksC := 0
  for r in siteRows do
    if let "hook" :: root :: _ := r.toList then
      nHooks := nHooks + 1
      let rn := root.toName
      unless ir.contains rn || family.contains rn do
        rep := rep.push s!"ERROR\thook {root} is not an IR declaration"; fail := true
      let res := reachOf ((family.getD rn #[]).push rn)
      if res.isEmpty then rep := rep.push s!"HOOK\t{root}\tnot C"
      for x in res do
        rep := rep.push s!"HOOK\t{root}\t{x}"
        let parts := x.splitOn "\t"
        if parts[0]! == "C" then
          rows := rows.push s!"hook\t{root}\tC\t{parts[1]!}"; nHooksC := nHooksC + 1
  for (r, (d, _, _)) in regDecision.toList.toArray.qsort (fun a b => nameLt a.1 b.1) do
    if d == "follow" then
      let res := reachOf #[r]
      if res.isEmpty then rep := rep.push s!"REGREACH\t{r}\tnot C"
      for x in res do rep := rep.push s!"REGREACH\t{r}\t{x}"
  return { s with rep := rep, fail := fail, rev := rev, nEdges := nEdges, seedNodes := seedNodes, cls := cls, siteRoots := siteRoots, rStarts := rStarts, rClassStarts := rClassStarts, nUnclassified := nUnclassified, classCount := classCount, cParent := cParent, revIR := revIR, stateDepth := stateDepth, stateUseMax := stateUseMax, rParent := rParent, anyParent := anyParent, condReach := condReach, rows := rows, nKindsC := nKindsC, nAny := nAny, kinds := kinds, nCarrier := nCarrier, nHooks := nHooks, nHooksC := nHooksC }

end GD.Doors
