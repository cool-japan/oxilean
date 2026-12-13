/-
GD.DoorsAttrs: stage 5 of the door table (the attribute rows, the named sites and excuses, the registration functions and writers, the output and the premises).
Split of round six from the former single `runUnsafe` of GD/Doors.lean. Round six, part two: data-fed R sites (`feed` rows), `attr <A> N` rows, one row per attribute.
-/
import GD.DoorsSites
open Lean Lean.IR

namespace GD.Doors

set_option maxHeartbeats 0 in
set_option maxRecDepth 100000 in
unsafe def stageAttrs (cfg : Cfg) (s : St) : IO UInt32 := do
  let env := s.env
  let mut rep := s.rep
  let mut fail := s.fail
  let siteRows := s.siteRows
  let parserKinds := s.parserKinds
  let ir := s.ir
  let names := s.names
  let family := s.family
  let closed := s.closed
  let builtNames := s.builtNames
  let nIrRefs := s.nIrRefs
  let irOnly := s.irOnly
  let implBy := s.implBy
  let initFnOf := s.initFnOf
  let keyedTables := s.keyedTables
  let refConsts := s.refConsts
  let nExtern := s.nExtern
  let keyedSet := s.keyedSet
  let kindEntries := s.kindEntries
  let nTableEdges := s.nTableEdges
  let printerEntries := s.printerEntries
  let nHarvest := s.nHarvest
  let nHarvestNew := s.nHarvestNew
  let nKindEdges := s.nKindEdges
  let irKindRows := s.irKindRows
  let dk := s.dk
  let dkSet := s.dkSet
  let nRefEdges := s.nRefEdges
  let nCut := s.nCut
  let hasAt := s.hasAt
  let regDecision := s.regDecision
  let registries := s.registries
  let nRegFollow := s.nRegFollow
  let nRegCut := s.nRegCut
  let condEdges := s.condEdges
  let fwdNoValue := s.fwdNoValue
  let runFwd := s.runFwd
  let regNote := s.regNote
  let nMapFail := s.nMapFail
  let nValKindEdges := s.nValKindEdges
  let nInlineEdges := s.nInlineEdges
  let valueRows := s.valueRows
  let valueLabel := s.valueLabel
  let rev := s.rev
  let nEdges := s.nEdges
  let seedNodes := s.seedNodes
  let cls := s.cls
  let siteRoots := s.siteRoots
  let rStarts := s.rStarts
  let rClassStarts := s.rClassStarts
  let nUnclassified := s.nUnclassified
  let classCount := s.classCount
  let cParent := s.cParent
  let revIR := s.revIR
  let stateDepth := s.stateDepth
  let stateUseMax := s.stateUseMax
  let rParent := s.rParent
  let anyParent := s.anyParent
  let condReach := s.condReach
  let mut rows := s.rows
  let nKindsC := s.nKindsC
  let nAny := s.nAny
  let kinds := s.kinds
  let nCarrier := s.nCarrier
  let nHooks := s.nHooks
  let nHooksC := s.nHooksC
  -- the pretty printer's kind literals (premise PP: syntax the printer builds is never elaborated):
  -- which of the kinds the printer's code builds are door kinds
  for (d, ns) in builtNames.toList do
    if printerEntries.contains (baseOf d) then
      for k in ns do
        if parserKinds.contains k && rows.any (fun row => row.startsWith s!"kind\t{k}\t" && (row.splitOn "\t").length == 4) then
          rep := rep.push s!"PRINTER-BUILDS-DOOR-KIND\t{k}\tin {d}"
  -- declarations by site root (their context)
  let mut ctxFamily : Std.HashMap Name (Array Name) := {}
  for n in names do
    unless isClosedTerm n do
      let r := rootOf n
      ctxFamily := ctxFamily.insert r ((ctxFamily.getD r #[]).push n)
  -- the states RA sites read: initialized constants their families reference
  let stateConsts : NameSet := initFnOf.foldl (fun s (c, _) => s.insert c) refConsts
  -- how many declarations reference each state (a widely read state links nothing)
  let mut stateUse : Std.HashMap Name Nat := {}
  for (_, bs) in irOnly.toList do
    for x in bs do
      if stateConsts.contains x then stateUse := stateUse.insert x ((stateUse.getD x 0) + 1)
  let narrow := fun (x : Name) => stateConsts.contains x && !keyedSet.contains x && stateUse.getD x 0 ≤ stateUseMax
  -- the states read by an RA site, its family and its callers up to `stateDepth` IR levels
  let mut raStates : Array (Name × Name) := #[]
  for u in rStarts do
    let mut seen : NameSet := {}
    -- the site's own code: the declarations whose site root is the site's (not the base family:
    -- a specialization's base is a generic function such as a loop)
    let mut frontier : Array Name := (ctxFamily.getD (rootOf u) #[]).push u
    for _ in [0:stateDepth] do
      let mut next : Array Name := #[]
      for m in frontier do
        unless seen.contains m do
          seen := seen.insert m
          for x in irOnly.getD m #[] do
            if narrow x then raStates := raStates.push (x, u)
          for c in revIR.getD m #[] do next := next.push c
      frontier := next
  raStates := raStates.qsort (fun a b => nameLt a.1 b.1 || (a.1 == b.1 && nameLt a.2 b.2))
  -- 8. attribute rows
  let attrMap ← attributeMapRef.get
  -- round 4b, item 1: the unbounded reach in the cut graph, to every evaluation site (RA and R)
  -- round five, item 3: `attredge <F> <registry> cut|keep <src> <reason>` rows decide the edges by
  -- which an attribute's unbounded path enters a followed registry (F is the base of the calling
  -- function). A path into a followed registry is a path into EVERY entry of it, so it is one of the
  -- attribute's own stored functions only if F runs entries; a registration function that only
  -- inserts and checks names does not (the hub of round four: registerBuiltinAttribute ->
  -- attributeMapRef, Attributes.lean:69-74). `cut` removes F's edges to the registry in THIS reach
  -- only (the attribute reach; the kind graph is untouched); `keep` accepts the path. An attribute
  -- `R undecided` whose path enters a followed registry by an undecided edge fails the run.
  -- keyed by the printed names as the rows write them (private and hygienic names do not parse back)
  let mut attrEdge : Std.HashMap (String × String) (String × String) := {}
  for r in siteRows do
    if let "attredge" :: f :: reg :: d :: src :: _ := r.toList then
      if d != "cut" && d != "keep" then
        rep := rep.push s!"ERROR\tattredge row {f} {reg}: decision {d} is neither cut nor keep"; fail := true
      attrEdge := attrEdge.insert (f, reg) (d, src)
  let followedStr : Std.HashMap String Name :=
    regDecision.fold (fun acc r (d, _, _) => if d == "follow" then acc.insert (toString r) r else acc) {}
  let mut revAttr := rev
  -- round six, part three (item 3): the edges each cut removes, to report which attributes depend on it
  let mut cutRemoved : Array (String × String × Name × Array Name) := #[]
  for ((f, regS), (d, src)) in attrEdge.toList.toArray.qsort (fun a b => a.1.1 < b.1.1 || (a.1.1 == b.1.1 && a.1.2 < b.1.2)) do
    match followedStr.get? regS with
    | none =>
      rep := rep.push s!"STALE\tattredge row {f} {regS}: {regS} is not a followed registry"; fail := true
    | some reg =>
      let preds := revAttr.getD reg #[]
      let keep := preds.filter (fun x => toString (baseOf x) != f && toString x != f)
      if keep.size == preds.size then
        rep := rep.push s!"STALE\tattredge row {f} {regS} matches no edge"; fail := true
      if d == "cut" then
        revAttr := revAttr.insert reg keep
        cutRemoved := cutRemoved.push (f, regS, reg, preds.filter (fun x => !keep.contains x))
        rep := rep.push s!"ATTR-EDGE-CUT\t{f} -> {regS}\t{src}\tedges={preds.size - keep.size}"
      else
        rep := rep.push s!"ATTR-EDGE-KEEP\t{f} -> {regS}\t{src}"
  -- round six, part two: DATA-FED R SITES. A hand row `feed <site root> <feeders> <src> <reason>`
  -- says that the constant the R site evaluates is looked up, by a key taken from data, in a table
  -- whose only writers are the listed feeders (`attr:<a>` = an attribute with an R row, `reg:<F>` =
  -- a registration function with a reg row), so code reaching the site runs only what a feeder has
  -- already put in force (rule E). An attribute that MERELY REACHES such a site is not made R by it:
  -- the site is left out of the attribute's unbounded reach. Every attribute this frees is reported
  -- (ATTR-FREED-BY-FEED, with the site and the feeders); the feeders are checked below (an `attr:`
  -- feeder without an R row, a `reg:` feeder without a reg row, or a feed row on a site that is not
  -- an R site fails the run).
  let mut feeds : Std.HashMap String (String × String) := {}
  for r in siteRows do
    if let "feed" :: root :: feeders :: src :: _ := r.toList then
      feeds := feeds.insert root (feeders, src)
      unless (cls.get? root).map (·.1) == some "R" && siteRoots.contains root.toName do
        rep := rep.push s!"ERROR\tFEED-SITE-NOT-R\t{root}\tthe feed row names no R site (an RA site evaluates the constant its attribute tags)"; fail := true
  let rClassStartsUnfed := rClassStarts.filter (fun u => !feeds.contains (toString (rootOf u)))
  let rParentFull := reverseReach revAttr (rStarts ++ rClassStartsUnfed)
  let rParentWithFed := if feeds.isEmpty then rParentFull else reverseReach revAttr (rStarts ++ rClassStarts)
  let mut nAttrFreed := 0
  let mut nAttrR := 0
  let mut nAttrRDefault := 0
  let mut nAttrNotReach := 0
  let mut nAttrNotHand := 0
  let mut nAttrC := 0
  -- round six, part three (C6-2, item 1): attributes whose computed reach found no R site and that
  -- no attrnot row decides: `R undecided` (an N row only by a row somebody read)
  let mut nAttrUndecidedNoReach := 0
  let mut computedSites : Std.HashSet String := {}
  -- hand rows: `attrnot <A> <src> <what>` (not R, written after reading the registration) and
  -- `attr <A> R|R-if-simproc <site> <src> <what>` (R by the source)
  let mut attrNot : Std.HashMap String String := {}
  let mut attrHand : Std.HashSet String := {}
  for r in siteRows do
    match r.toList with
    | "attrnot" :: a :: src :: _ => attrNot := attrNot.insert a src
    | "attr" :: a :: _ => attrHand := attrHand.insert a
    | _ => pure ()
  -- the evaluation sites some row names (item 3)
  let mut namedSites : Std.HashMap String String := {}
  let attrs := attrMap.toArray.qsort (fun a b => nameLt a.1 b.1)
  let mut nAttrRefNotNode := 0
  for (a, impl) in attrs do
    let ref := impl.ref
    -- round five, item 1 (K4): a ref that is no node of the graph (neither an IR declaration nor an
    -- environment constant: a bare name literal such as `cbvEvalAttr`, Cbv/CbvEvalExt.lean:121)
    -- starts a reach without edges, so "no site reachable" proves nothing. Such an attribute is
    -- `R undecided` unless an `attrnot` row decides it from its registration.
    if !(ir.contains ref || env.contains ref) then
      let as := toString a
      nAttrRefNotNode := nAttrRefNotNode + 1
      if let some src := attrNot.get? as then
        nAttrNotHand := nAttrNotHand + 1
        rep := rep.push s!"ATTR-REF-NOT-A-NODE\t{a}\tref {ref}\tdecided by attrnot {src}"
        unless attrHand.contains as do rows := rows.push s!"attr\t{a}\tN\tattrnot:{src}"
      else if attrHand.contains as then
        rep := rep.push s!"ATTR-REF-NOT-A-NODE\t{a}\tref {ref}\tdecided by a hand attr row"
      else
        rows := rows.push s!"attr\t{a}\tR\tundecided"
        nAttrRDefault := nAttrRDefault + 1
        rep := rep.push s!"ATTR-REF-NOT-A-NODE\t{a}\tref {ref}\tR undecided (no attrnot row)"
      rep := rep.push s!"ATTR-NOT-C\t{a}\tref {ref} (not a node)"
      continue
    let mut hit : Option (Array Name) := none
    let mut byState := false
    for m in (family.getD ref #[]).push ref do
      if hit.isNone && rParent.contains m then hit := some (pathOf rParent m)
    -- or: the attribute writes a state (an initialized constant: extension, ref) that an RA site
    -- reads later (request time, import, another command)
    if hit.isNone then
      -- the states the attribute's code writes or reads, `stateDepth` IR levels down
      let mut attrStates : NameSet := {}
      let mut seen : NameSet := {}
      let mut frontier : Array Name := (family.getD (baseOf ref) #[]).push ref
      for _ in [0:stateDepth] do
        let mut next : Array Name := #[]
        for m in frontier do
          unless seen.contains m do
            seen := seen.insert m
            if narrow m then attrStates := attrStates.insert m
            for x in irOnly.getD m #[] do
              if narrow x then attrStates := attrStates.insert x
              next := next.push x
            unless m.components.contains (.str .anonymous "_at_") do
              for x in (family.getD (baseOf m) #[]) do next := next.push x
        frontier := next
      for (st, site) in raStates do
        if hit.isNone && attrStates.contains st then hit := some #[site, st]; byState := true
    -- round 4b, item 1 (H1, H6): THE DEFAULT IS TURNED AROUND. R by computation: a short path (the
    -- bounded IR reach or the state link, as before). Otherwise, if ANY evaluation site is reachable
    -- in the cut graph without a bound, the attribute is R by default (`attr <A> R undecided`)
    -- unless a hand row `attrnot` decides it from its registration's source. Not R by reach: no
    -- evaluation site is reachable at all.
    let as := toString a
    -- round six, part two, item 3: a STATE LINK (path = [RA site, state]) cannot tell a read from a
    -- write on the IR; an `attrnot` row written after reading the handler whole (every use of the
    -- state a read) overrides it. A bounded IR path to an RA site cannot be overridden.
    if let some path := hit then
      if let some src := attrNot.get? as then
        if byState then
          rep := rep.push s!"ATTR-STATE-LINK-OVERRIDDEN\t{a}\t{src}\tref {ref}\tstate {path[1]!} read by site {path[0]!}"
          hit := none
    match hit with
    | some path =>
      let site := rootOf path.back!
      rows := rows.push s!"attr\t{a}\tR\t{site}"
      computedSites := computedSites.insert (toString site)
      namedSites := namedSites.insert (toString site) s!"attr {a}"
      nAttrR := nAttrR + 1
      rep := rep.push s!"ATTR\t{a}\tR\t{site}\tref {ref}: {" <- ".intercalate (path.map toString).reverse.toList}"
      if let some src := attrNot.get? as then
        rep := rep.push s!"ERROR\tattrnot row {a} ({src}) contradicts a computed path to {site}"; fail := true
    | none =>
      let mut deep : Option (Array Name) := none
      for m in (family.getD ref #[]).push ref do
        if deep.isNone && rParentFull.contains m then deep := some (pathOf rParentFull m)
      match deep with
      | none =>
        nAttrNotReach := nAttrNotReach + 1
        -- freed by a data-fed site: reachable only through feed sites
        let mut freed : Option (Array Name) := none
        for m in (family.getD ref #[]).push ref do
          if freed.isNone && rParentWithFed.contains m then freed := some (pathOf rParentWithFed m)
        match freed with
        | some fp =>
          let fsite := toString (rootOf fp.back!)
          let (feeders, fsrc) := feeds.getD fsite ("?", "?")
          nAttrFreed := nAttrFreed + 1
          rep := rep.push s!"ATTR-FREED-BY-FEED\t{a}\tsite {fsite}\tfed by {feeders} ({fsrc})\tref {ref}: {" <- ".intercalate (fp.map toString).reverse.toList}"
        | none => pure ()
        rep := rep.push s!"ATTR-NOT-R\t{a}\tref {ref}\tno evaluation site reachable (unbounded){if freed.isSome then " except data-fed sites" else ""}{if attrNot.contains as then " (attrnot row also present)" else ""}"
        -- the not-R attributes are rows of the table too (an `attr` hand row makes it R instead)
        -- round six, part three (C6-2, item 1): AN ATTRIBUTE IS N ONLY BY A ROW SOMEBODY READ. The
        -- unbounded reach finding no site does not decide it: the state route (the attribute writes a
        -- state an RA site reads) is searched only `stateDepth` IR levels deep among states read by
        -- at most `stateUseMax` declarations, and a data-fed site's exclusion rests on the same route.
        -- Without an attrnot row the attribute is `R undecided`, with a line that says the reach
        -- found nothing (where the next reader starts).
        unless attrHand.contains as do
          match attrNot.get? as, freed with
          | some src, _ => rows := rows.push s!"attr\t{a}\tN\tattrnot:{src}"
          | none, fr =>
            rows := rows.push s!"attr\t{a}\tR\tundecided"
            nAttrRDefault := nAttrRDefault + 1
            nAttrUndecidedNoReach := nAttrUndecidedNoReach + 1
            let fsTxt := match fr with
              | some fp => s!"; reachable only through the data-fed site {rootOf fp.back!} (a feed row alone does not decide it)"
              | none => ""
            rep := rep.push s!"ATTR-UNDECIDED-NO-REACH\t{a}\tref {ref}\tthe unbounded reach (cut graph) finds no evaluation site and the state link ({stateDepth} IR levels, states read by at most {stateUseMax} declarations) finds none{fsTxt}; not N without an attrnot row: read the registration (add, erase, afterSet, afterImport, addImportedFn, addEntry, getParam, validation) starting at the declaration of {ref}"
      | some p =>
        let site := rootOf p.back!
        let pathS := " <- ".intercalate (p.map toString).reverse.toList
        if let some src := attrNot.get? as then
          nAttrNotHand := nAttrNotHand + 1
          rep := rep.push s!"ATTR-NOT-R-HAND\t{a}\t{src}\tref {ref}\tthe unbounded path the hand row overrides: {site}: {pathS}"
          unless attrHand.contains as do rows := rows.push s!"attr\t{a}\tN\tattrnot:{src}"
        else if attrHand.contains as then
          rep := rep.push s!"ATTR-R-HAND-DEEP\t{a}\tref {ref}\t{site}: {pathS}"
        else
          rows := rows.push s!"attr\t{a}\tR\tundecided"
          namedSites := namedSites.insert (toString site) s!"attr {a} (default)"
          nAttrRDefault := nAttrRDefault + 1
          rep := rep.push s!"ATTR-R-DEFAULT\t{a}\tref {ref}\t{site}: {pathS}"
          -- the path's entries into followed registries need an `attredge` decision
          for i in [0:p.size - 1] do
            let x := p[i]!
            let y := p[i + 1]!
            if regDecision.get? y |>.any (·.1 == "follow") then
              let f := baseOf x
              unless attrEdge.contains (toString f, toString y) || attrEdge.contains (toString x, toString y) do
                rep := rep.push s!"ERROR\tATTR-PATH-REGISTRY-UNDECIDED\t{a}\t{f} -> {y}\t(edge {x} -> {y})"; fail := true
    -- H7: an attribute whose own code reaches a C site or the any-kind mark: applying it is a door
    -- keyed by its name
    let mut cHit : Option String := none
    for m in (family.getD ref #[]).push ref do
      if cHit.isNone && cParent.contains m then
        let p := pathOf cParent m
        cHit := some s!"{rootOf p.back!}\t{" <- ".intercalate (p.map toString).reverse.toList}"
    for m in (family.getD ref #[]).push ref do
      if cHit.isNone && anyParent.contains m then
        let p := pathOf anyParent m
        cHit := some s!"any-kind:{rootOf p.back!}\t{" <- ".intercalate (p.map toString).reverse.toList}"
    if let some x := cHit then
      let site := (x.splitOn "\t")[0]!
      rows := rows.push s!"attr\t{a}\tC\t{site}"
      nAttrC := nAttrC + 1
      rep := rep.push s!"ATTR-C\t{a}\tref {ref}\t{x}"
    else
      rep := rep.push s!"ATTR-NOT-C\t{a}\tref {ref}"
  -- hand rows `attr <A> R <site> <src>`: attributes the computation does not link (only adds rows)
  for r in siteRows do
    if let "attr" :: a :: c :: site :: _ := r.toList then
      if c != "R" && c != "R-if-simproc" then
        rep := rep.push s!"ERROR\thand attr row {a}: class {c} is neither R nor R-if-simproc"; fail := true
      if attrMap.contains a.toName then
        rows := rows.push s!"attr\t{a}\t{c}\t{site}"
        namedSites := namedSites.insert site s!"attr {a} (hand)"
        rep := rep.push s!"ATTR-HAND\t{a}\t{c}\t{site}"
      else
        rep := rep.push s!"ERROR\thand attr row {a}: no such attribute"; fail := true
    if let "attrnot" :: a :: _ := r.toList then
      unless attrMap.contains a.toName do
        rep := rep.push s!"ERROR\tattrnot row {a}: no such attribute"; fail := true
  -- the feeders of the data-fed sites: `attr:<a>` needs an `attr <a> R...` row; `reg:<F>` a reg row
  let regRowsEarly ← readRows cfg.regs
  for (root, (feeders, src)) in feeds.toList.toArray.qsort (fun x y => x.1 < y.1) do
    for fd in feeders.splitOn "|" do
      if fd.startsWith "attr:" then
        let a := (fd.drop 5).toString
        unless attrMap.contains a.toName && rows.any (fun row => row.startsWith s!"attr\t{a}\tR") do
          rep := rep.push s!"ERROR\tFEED-NOT-R\t{root}\tfeeder attr {a} has no R row"; fail := true
      else if fd.startsWith "reg:" then
        let f := (fd.drop 4).toString
        unless regRowsEarly.any (fun r => r[0]? == some "reg" && r[1]? == some f) do
          rep := rep.push s!"ERROR\tFEED-NOT-R\t{root}\tfeeder reg {f} has no reg row"; fail := true
      else
        rep := rep.push s!"ERROR\tFEED-BAD\t{root}\tfeeder {fd} is neither attr:<a> nor reg:<F>"; fail := true
    rep := rep.push s!"FEED\t{root}\t{feeders}\t{src}"
  -- item 3 (H2): EVERY EVALUATION SITE IS NAMED BY A ROW OR EXCUSED. An R or RA root is named by an
  -- `attr` row (its computed site), a `site` row (from `rsite`), or a hand row
  -- `excuse <root> <src> <reason>` (a site no command or declaration of a file can feed, e.g. server
  -- request time). Any other fails the run.
  for r in siteRows do
    if let "rsite" :: root :: by_ :: _ := r.toList then namedSites := namedSites.insert root s!"site {by_}"
  let mut excuses : Std.HashMap String String := {}
  for r in siteRows do
    if let "excuse" :: root :: src :: _ := r.toList then excuses := excuses.insert root src
  let mut nNamed := 0
  let mut nExcused := 0
  for r in siteRoots do
    let rs := toString r
    let c := (cls.get? rs).map (·.1)
    if c == some "R" || c == some "RA" then
      match namedSites.get? rs, excuses.get? rs with
      | some by_, _ => nNamed := nNamed + 1; rep := rep.push s!"SITE-NAMED\t{rs}\t{by_}"
      | none, some src => nExcused := nExcused + 1; rep := rep.push s!"SITE-EXCUSED\t{rs}\t{src}"
      | none, none =>
        rep := rep.push s!"ERROR\tUNNAMED-SITE\t{rs}\t{(c.getD "?")}\tno attr, site or excuse row names it\tat {declLoc env r}"; fail := true
  -- an attribute that an rsite row names (`attr:<a>|<b>`) is evaluated later by that site: it needs an
  -- `attr <a> R...` row (computed, default or hand), else the run fails
  for r in siteRows do
    if let "rsite" :: root :: by_ :: _ := r.toList then
      if by_.startsWith "attr:" then
        for a in ((toString (by_.drop 5)).splitOn "|") do
          if attrMap.contains a.toName then
            unless rows.any (fun row => row.startsWith s!"attr\t{a}\tR") do
              rep := rep.push s!"ERROR\tATTR-NAMED-BY-SITE-NOT-R\t{a}\tnamed by rsite {root}"; fail := true
  for (rs, _) in excuses.toList do
    let c := (cls.get? rs).map (·.1)
    unless (c == some "R" || c == some "RA") && siteRoots.contains rs.toName do
      rep := rep.push s!"STALE\texcuse row {rs} is not an R/RA site"; fail := true
  -- round six, part three (item 3): WHICH ATTRIBUTES DEPEND ON EACH CUT. For each `attredge cut`, the
  -- reach is recomputed with that cut's edges restored; the attributes (not decided by a hand attr row)
  -- that gain an unbounded path are listed. Their verdict does not move with the cut: an N row needs an
  -- attrnot row either way (with the path: ATTR-NOT-R-HAND; without: N), and without one the
  -- attribute is `R undecided` either way; what the cut changes is the report line and whether the
  -- path's registry edges must be decided (ATTR-PATH-REGISTRY-UNDECIDED)
  for (f, regS, reg, removed) in cutRemoved do
    let revOne := revAttr.insert reg ((revAttr.getD reg #[]) ++ removed)
    let rp := reverseReach revOne (rStarts ++ rClassStartsUnfed)
    let mut deps : Array String := #[]
    for (a, impl) in attrs do
      let ref := impl.ref
      if attrHand.contains (toString a) then continue
      let fam := (family.getD ref #[]).push ref
      if fam.any (rp.contains ·) && !fam.any (rParentFull.contains ·) then
        deps := deps.push s!"{a}{if attrNot.contains (toString a) then "(attrnot)" else "(R undecided)"}"
    rep := rep.push s!"ATTR-EDGE-CUT-DEPENDS\t{f} -> {regS}\t{deps.size} attributes gain an unbounded path without this cut\t{if deps.isEmpty then "-" else ", ".intercalate deps.toList}\tverdicts moved by the cut: none (N only by attrnot rows)"
  -- round six, part three (C6-0, item 4a): EVERY R / RA SITE THE TABLE SHIPS HAS EXACTLY ONE rsite ROW
  -- OR A COMPUTED attr ROW. A site named only by hand attr rows (or by `R undecided` reaches) without
  -- an rsite row loses its `site` row (the attributes it runs and when) silently: an ERROR naming it
  let mut rsiteCount : Std.HashMap String Nat := {}
  for r in siteRows do
    if let "rsite" :: root :: _ := r.toList then rsiteCount := rsiteCount.insert root ((rsiteCount.getD root 0) + 1)
  for r in siteRoots do
    let rs := toString r
    let c := (cls.get? rs).map (·.1)
    if c == some "R" || c == some "RA" then
      if excuses.contains rs then continue
      let n := rsiteCount.getD rs 0
      if n > 1 then
        rep := rep.push s!"ERROR\tRSITE-COUNT\t{rs}\t{n} rsite rows (exactly one expected)"; fail := true
      else if n == 0 && !computedSites.contains rs then
        rep := rep.push s!"ERROR\tRSITE-MISSING\t{rs}\t{c.getD "?"}\tnamed by {(namedSites.get? rs).getD "nothing"} but no rsite row and no computed attr row: its site row would be lost\tat {declLoc env r}"; fail := true
  -- round six, part three (item 4c): at most one hand row (attr or attrnot) per attribute
  let mut handCount : Std.HashMap String Nat := {}
  for r in siteRows do
    match r.toList with
    | "attrnot" :: a :: _ => handCount := handCount.insert a ((handCount.getD a 0) + 1)
    | "attr" :: a :: _ => handCount := handCount.insert a ((handCount.getD a 0) + 1)
    | _ => pure ()
  for (a, n) in handCount.toList.toArray.qsort (fun x y => x.1 < y.1) do
    if n > 1 then
      rep := rep.push s!"ERROR\tATTR-ROW-COUNT\t{a}\t{n} hand rows (attr / attrnot; at most one expected)"; fail := true
  -- 9. registration rows
  let regRows ← readRows cfg.regs
  let mut regTime : Std.HashMap (Name × Name) (String × String) := {}
  for r in regRows do
    match r.toList with
    | "reg" :: f :: field :: time :: src :: _ => regTime := regTime.insert (f.toName, field.toName) (time, src)
    | "notreg" :: _ => pure ()
    | _ => rep := rep.push s!"WARN\tbad reg row {r}"
  let mut regFound : Std.HashMap (Name × Name) String := {}  -- (F, field) -> how found
  -- `notreg <F> <src> <reason>`: a found function that stores no function it is given
  let mut notReg : Std.HashMap Name String := {}
  for r in regRows do
    if let "notreg" :: f :: src :: _ := r.toList then notReg := notReg.insert f.toName src
  -- writers: functions whose own code (family without other contexts' specializations) touches a
  -- REGISTRY (above) or a keyed table, and (two more rounds) the functions whose own code calls a
  -- writer
  let ownFamOf := fun (c : Name) => ((family.getD c #[]).filter (fun m => !hasAt m || rootOf m == rootOf c)).push c
  let isRegistry := fun (x : Name) => registries.contains x || keyedSet.contains x
  let mut writers : NameSet := {}
  for (c, info) in env.constants.toList do
    if c.isInternal || !(info matches .defnInfo _ || info matches .opaqueInfo _) then continue
    if (ownFamOf c).any (fun m => (fwdNoValue.getD m #[]).any isRegistry) then
      writers := writers.insert c
  -- round five, item 2: the writers to a FIXED POINT (round four stopped after two rounds). The
  -- callees of each candidate's own family are computed once; a candidate becomes a writer when one
  -- of them is a writer; repeated until no candidate changes. The two-round set is kept to measure
  -- against (it is contained by construction; checked).
  let writers0 := writers
  IO.eprintln s!"TIME writers start"
  -- round six (F1): the bounded rounds use the full graph of round four (`fwdNoValue`), the
  -- fixpoint uses the run graph (GD/DoorsRun.lean): a writer is a function that touches a registry
  -- in code it runs, or calls (runs) a writer
  let candOf := fun (g : Std.HashMap Name (Array Name)) => Id.run do
    let mut out : Array (Name × Array Name) := #[]
    for (c, info) in env.constants.toList do
      if c.isInternal || !(info matches .defnInfo _ || info matches .opaqueInfo _) then continue
      let mut calls : Array Name := #[]
      for m in ownFamOf c do
        for x in g.getD m #[] do
          calls := calls.push x
          if !hasAt x then calls := calls.push (baseOf x)
      unless calls.isEmpty do out := out.push (c, calls)
    return out
  let wCand := (candOf fwdNoValue).filter (fun (c, _) => !writers0.contains c)
  let wCandF := candOf runFwd
  writers := {}
  for (c, calls) in wCandF do
    if calls.any isRegistry then writers := writers.insert c
  let writersF0 := writers
  let mut writersB := writers0
  for _ in [0:2] do
    let mut more := writersB
    for (c, calls) in wCand do
      if !writersB.contains c && calls.any (writersB.contains ·) then more := more.insert c
    writersB := more
  let mut wRounds := 0
  let mut wChanged := true
  while wChanged do
    wChanged := false
    wRounds := wRounds + 1
    let mut more := writers
    for (c, calls) in wCandF do
      if !writers.contains c && calls.any (writers.contains ·) then more := more.insert c; wChanged := true
    writers := more
  IO.eprintln s!"TIME writers fixpoint {writers.size} rounds={wRounds}"
  let mut wMiss := 0
  for c in writersB.toList.toArray.qsort nameLt do
    unless writers.contains c do
      wMiss := wMiss + 1
      -- a writer of the bounded rounds that the run graph does not find (reached only through a
      -- stored function value or a kind-literal / table edge): an ERROR when the fixpoint is shipped
      if cfg.regSearch == "fixpoint" then
        rep := rep.push s!"ERROR\tWRITERS-FIXPOINT-MISSES\t{c}"; fail := true
      else rep := rep.push s!"WRITER-FIXPOINT-MISS\t{c}"
  rep := rep.push s!"WRITERS\tmode={cfg.regSearch}\tdirect={writers0.size}\ttwo_rounds={writersB.size}\trun_direct={writersF0.size}\tfixpoint={writers.size}\trounds={wRounds}\tbounded_missing={wMiss}"
  let writersFixN := writers.size
  if cfg.regSearch == "bounded" then writers := writersB
  for (c, info) in env.constants.toList do
    unless writers.contains c do continue
    let mut t := info.type
    -- every binder of the type (round five: no 32-binder bound; a type is a finite term)
    for _ in [0:info.type.getForallBinderNames.length + 1] do
      match t with
      | .forallE bn dom body bi =>
        if bi.isExplicit then
          let dom := dom.consumeMData
          if isFnType env dom then
            regFound := regFound.insert (c, bn) "fn-arg"
          else if let some s := (unfoldHead env dom).getAppFn.constName? then
            for f in fnFields env s do
              regFound := regFound.insert (c, f) s!"field of {s}"
        t := body
      | _ => break
  let mut nReg := 0
  let mut nRegHand := 0
  let mut nNotReg := 0
  let mut regKeys : Array (Name × Name) := regFound.toArray.map (·.1)
  for (k, _) in regTime.toList do
    unless regFound.contains k do
      regKeys := regKeys.push k
      rep := rep.push s!"REG-HAND-ONLY\t{k.1}\t{k.2}"
  let mut notRegUsed : NameSet := {}
  for (f, field) in regKeys.qsort (fun a b => nameLt a.1 b.1 || (a.1 == b.1 && nameLt a.2 b.2)) do
    if notReg.contains f then
      notRegUsed := notRegUsed.insert f
      if regTime.contains (f, field) then
        rep := rep.push s!"ERROR\t{f} is both notreg and reg ({field})"; fail := true
      nNotReg := nNotReg + 1
      continue
    match regTime.get? (f, field) with
    | some (t, _) =>
      rows := rows.push s!"reg\t{f}\t{field}\t{t}"
      nReg := nReg + 1; nRegHand := nRegHand + 1
    | none =>
      -- a found field without a hand row: written `any`, and the run fails (every reg row has a
      -- hand time, or `any` with its reason in the hand file)
      rows := rows.push s!"reg\t{f}\t{field}\tany"
      nReg := nReg + 1
      rep := rep.push s!"ERROR\tREG-NO-HAND\t{f}\t{field}\t{(regFound.get? (f, field)).getD "?"}\tat {declLoc env f}"
      fail := true
  for (f, _) in notReg.toList do
    unless notRegUsed.contains f do
      rep := rep.push s!"STALE\tnotreg row {f} matches no found function"; fail := true
  -- EDGE DUMP (round four): the kind-literal edges, by where the literal was found
  let edgeRows := ((irKindRows ++ valueRows).qsort (· < ·)).toList.eraseDups.toArray
  writeLines (cfg.out.withFileName "doors.edges.kind.tsv") edgeRows
  -- WHY (round four): the path from a kind's elaborators to the site that decides its row, with the
  -- origin of every edge on it
  let labelOf := fun (a b : Name) =>
    match valueLabel.get? (a, b) with
    | some l => l
    | none =>
      if (irOnly.getD a #[]).contains b then "ir"
      else
        let ks := (builtNames.getD a #[]).filter fun k => (kindEntries.getD k #[]).contains b
        match ks[0]? with
        | some k => s!"kind-literal ir {k}"
        | none => "extern/implemented_by/table/initializer/registry"
  let showPath := fun (path : Array Name) => Id.run do
    let mut out : Array String := #[]
    for i in [0:path.size] do
      if i + 1 < path.size then
        out := out.push s!"  {path[i]!}  --[{labelOf path[i]! path[i+1]!}]-->"
      else out := out.push s!"  {path[i]!}  (site {rootOf path[i]!})"
    return out
  let mut whyOut : Array String := #[]
  for kq in cfg.why do
    let k := kq.toName
    whyOut := whyOut.push s!"WHY {k}"
    unless kindEntries.contains k do
      whyOut := whyOut.push "  not a key of a dispatch table"; continue
    let es := (kindEntries.getD k #[]).qsort nameLt
    let es := if ir.contains k && !es.contains k then es.push k else es
    whyOut := whyOut.push s!"  entries: {es.toList}"
    let kRows := rows.filter (fun r => r.startsWith s!"kind\t{k}\t")
    if kRows.isEmpty then whyOut := whyOut.push "  rows: none (no path to a C site or to the run-time parser)"
    for r in kRows do whyOut := whyOut.push s!"  row: {r}"
    let mut found := false
    for (lab, par) in #[("C", cParent), ("any-kind", anyParent)] ++ condReach.map (fun (l, cP, _) => (s!"C-cond {l}", cP)) ++ condReach.map (fun (l, _, aP) => (s!"any-kind-cond {l}", aP)) do
      if found then break
      for e in es do
        if found then break
        for m in (family.getD e #[]).push e do
          if !found && par.contains m then
            found := true
            whyOut := whyOut.push s!"  path ({lab}) from entry {e}:"
            whyOut := whyOut ++ showPath (pathOf par m)
  unless cfg.why.isEmpty do
    writeLines (cfg.out.withFileName "doors.why.txt") whyOut
    for l in whyOut do IO.println l
  let outRows := (rows.qsort (· < ·)).toList.eraseDups.toArray
  -- THE CLOSING GATE (round five, part two): DK (the `doorkind` rows the kind-part edges were
  -- computed for) must be exactly the kinds with a row; otherwise the edges of a new door kind's
  -- parts are missing (DK-INCOMPLETE) or a stale kind is listed (DK-STALE)
  -- round six, part two: every toolchain attribute has exactly one row (R, R-if-simproc, N or C)
  let mut attrRowCount : Std.HashMap String Nat := {}
  for r in outRows do
    if let "attr" :: a :: _ := (r.splitOn "\t") then attrRowCount := attrRowCount.insert a ((attrRowCount.getD a 0) + 1)
  for (a, _) in attrs do
    let n := attrRowCount.getD (toString a) 0
    if n != 1 then
      rep := rep.push s!"ERROR\tATTR-ROW-COUNT\t{a}\t{n} rows (exactly one expected)"; fail := true
  -- round six, part three (C6-2, item 1): NO N ROW RESTS ON A BOUND. Every `attr <A> N` row must be
  -- `attrnot:<src>` from a hand attrnot row of A; the bounds of the run (stateDepth, stateUseMax,
  -- attrDepth, the bounded registry search) can then only move an attribute between R and
  -- R undecided, never to N
  let mut nNRows := 0
  for r in outRows do
    if let "attr" :: a :: "N" :: how :: _ := (r.splitOn "\t") then
      nNRows := nNRows + 1
      unless how.startsWith "attrnot:" && attrNot.contains a do
        rep := rep.push s!"ERROR\tATTR-N-WITHOUT-HAND\t{a}\t{how}\tan N row without an attrnot row rests on the computation"; fail := true
  let mut rowKinds : NameSet := {}
  for r in outRows do
    if let "kind" :: k :: _ := (r.splitOn "\t") then rowKinds := rowKinds.insert k.toName
  for k in rowKinds.toList.toArray.qsort nameLt do
    unless dkSet.contains k do
      rep := rep.push s!"ERROR\tDK-INCOMPLETE\t{k} has a kind row but no doorkind row: its name parts were not searched"; fail := true
  for k in dk do
    unless rowKinds.contains k do
      rep := rep.push s!"ERROR\tDK-STALE\t{k} has a doorkind row but no kind row"; fail := true
  writeLines cfg.out outRows
  let counts := s!"COUNTS\tir_decls={names.size}\tclosed_names={closed.size}\tedges={nEdges}\tir_ref_edges={nIrRefs}\textern_export_edges={nExtern}\timplemented_by_edges={implBy.size}\tkind_literal_edges={nKindEdges}\ttable_entry_edges={nTableEdges}\tharvested_addBuiltin={nHarvest}\tharvested_new={nHarvestNew}\tcond_edges={condEdges.size}\tref_edges={nRefEdges}\tcut_writer_edges={nCut}\tkeyed_tables={keyedTables.size}\tkeys={kinds.size}\tseed_nodes={seedNodes.size}\tsites={siteRoots.size}\tsite_classes={classCount.toList}\tunclassified={nUnclassified}\tkinds_C={nKindsC}\tany_kind={nAny}\tattrs={attrs.size}\tattrs_R={nAttrR}\treg_rows={nReg}\treg_hand={nRegHand}\tnotreg_fields={nNotReg}\tregistries={registries.size}\tregistries_follow={nRegFollow}\tregistries_cut={nRegCut}\thooks={nHooks}\thooks_C={nHooksC}\tc_reach={cParent.size}\tr_reach={rParent.size}\tany_reach={anyParent.size}\tvalue_kind_edges={nValKindEdges}\tinline_edges={nInlineEdges}\tmap_fail={nMapFail}\tattrs_R_default={nAttrRDefault}\tattrs_not_reach={nAttrNotReach}\tattrs_not_hand={nAttrNotHand}\tattrs_C={nAttrC}\tcarrier_rows={nCarrier}\tsites_named={nNamed}\tsites_excused={nExcused}\tattrs_ref_not_node={nAttrRefNotNode}\tattrs_freed_by_feed={nAttrFreed}\tfeed_sites={feeds.size}\tattrs_undecided_no_reach={nAttrUndecidedNoReach}\tattr_N_rows={nNRows}\treg_search={cfg.regSearch}"
  -- round five, item 4: THE PREMISES the table rests on, written by the run (not kept by hand)
  let nAttrNotRows := siteRows.foldl (fun n r => if r[0]? == some "attrnot" then n + 1 else n) 0
  let premises : Array (String × String) := #[
    ("P1", "compiled code of a non-toolchain constant runs only when toolchain code calls an evaluation primitive: the seed rows (evalConst, evalConstCheck, lean_run_init_attrs, lean_run_mod_init_core, lean_run_init, lean_eval_main), completeness checked against every extern symbol starting with lean_eval, lean_run, lean_load, lean_dynlib (Lean/Environment.lean:2984,2988,2366; Lean/Compiler/InitAttr.lean:32,44; Lean/Shell.lean:26)"),
    ("CUT", s!"the graph cuts the dispatch tables (their readers do not reach their entries; each kind is judged by its own elaborators and macros) and decides every registry an initializer touches, {if cfg.regSearch == "fixpoint" then "found to a fixed point along the code the initializer runs (premise RUN)" else "found by the BOUNDED search: two helper levels below the initializer, two writer rounds (premise REG-BOUND)"} (--reg-search {cfg.regSearch}): {nRegFollow} follow (ref -> every initializer touching it), {nRegCut} cut, each with its source line and reason in doors.seeds.tsv; an undecided registry fails the run"),
    ("ATTREDGE", s!"{attrEdge.size} attredge rows: an attribute's unbounded reach does not enter a followed registry through a registration function that only inserts entries and checks names (source lines in doors.sites.tsv); an undecided entry fails the run"),
    ("K1", "the container rows (KIND-CONTAINER) are not in the table; that rests on a driver rule: a user template rule (macro, notation, macro_rules, syntax with a template) whose right side, expanded through the other template rules in force, contains a node of a kind row, a decide node whose configuration is C, or an any-kind carrier counts as code in force from that command on"),
    ("K3", "optconfig-native compares configuration item names as names (escapes removed, macro scopes erased), accepts as values only the literal identifiers true and false, and counts any item it cannot read (atom form, dotted name, config :=, nested nodes) as C"),
    ("PP", "syntax built by the pretty printer (formatter, parenthesizer, delaborator output) is never elaborated, so kind literals in printer code are not edges (PRINTER-BUILDS-DOOR-KIND lines)"),
    ("KL", "a kind literal that is an atomic or pseudo kind (nullKind, choiceKind, identKind, strLitKind, ...) is a kind test, not a node built for elaboration"),
    ("SUMMARY", "the doors a module ran (its RunAt and InForce, code:<ext> sites included) reach its importers through the module summary"),
    ("ATTRNOT", s!"{nAttrNotRows} attrnot rows rest on reading the registration (add, erase, afterSet, afterImport, the extension's addImportedFn and addEntry); the row cites the lines; a computed short path contradicting one fails the run"),
    ("FEED", s!"{feeds.size} feed rows: a data-fed R site evaluates only a constant that its listed feeders (attributes with R rows, registration functions with reg rows) stored under a key taken from data, so an attribute that merely reaches it runs no code the feeders have not put in force; {nAttrFreed} attributes reach evaluation sites only through such sites (ATTR-FREED-BY-FEED lines), and a feed row alone makes none of them N (round six, part three: premise BOUNDS; such an attribute is N only with an attrnot row); the feeders are checked, and a table written by anything else needs no feed row (doors.sites.tsv)"),
    ("QPD", "the carrier condition quot-parser-decl (dynamicQuot) is tested by the driver on nodes of PARSED text, at the parse of the command that holds the quotation, with Lean's resolution (Lean/Parser/Extension.lean:794-825, unsetExporting :843): resolveGlobalName's result as it is (the first namespace level with any match, export aliases and private names included), THEN filtered to the entries whose declared type is syntactically Parser / TrailingParser / ParserDescr / TrailingParserDescr; exactly one left = evaluated (C unless a toolchain constant); a dynamicQuot node built by an expansion is elaborated by elabQuot, which reaches no C site (condtime row)"),
    ("BOUNDS", s!"the run's bounds: stateDepth={stateDepth} and stateUseMax={stateUseMax} (the state link attribute -> RA site), attrDepth=8 (R vs R undecided), the bounded registry search when --reg-search bounded (REG-BOUND), the value level's 16-round name unfolding (off); NONE feeds an N row: every one of the {nNRows} `attr <A> N` rows is an attrnot row (checked, ERROR ATTR-N-WITHOUT-HAND), an attribute whose computed reach finds nothing is `R undecided` ({nAttrUndecidedNoReach} such, ATTR-UNDECIDED-NO-REACH lines)"),
    ("RSITE", "every R / RA site the table ships has exactly one rsite row or a computed attr row (checked, ERROR RSITE-MISSING / RSITE-COUNT); every KIND-PART hit taken as an edge is read (strlit kind row; ERROR KIND-PART-UNREAD)"),
    ("VALUE", s!"the value level stays off (--value-edges {cfg.valueEdges}); the closing property below does not use it"),
    ("CLOSE", s!"closing property for the door kinds DK ({dk.size} doorkind rows, checked equal to the kinds with a row): toolchain code makes Lean elaborate a node of a kind D in DK that the file does not show only if D reaches a node's kind position as (i) a closed name in its IR (kind-literal edges, inlined and specialised code included, KIND-LIT lines), (ii) a name made from parts (KIND-PART: every declaration holding the last component of D as a string outside an atom, or a closed proper suffix of D, gets D's edges unless a read strlit row excuses it; KIND-PREFIX: every construction of a closed prefix of D with an unknown part, decided by its flow or a strprefix row, undecided = any-kind), or (iii) data: CL-TREE, CL-USER, CL-TABLE"),
    ("CL-TREE", "(iii)(a) a kind copied from a node of the tree being elaborated (getKind then setKind / mkNode stx.getKind): the driver sees that node in the command or in an expansion it follows"),
    ("CL-USER", "(iii)(b) a kind named by a user declaration (Elab/Syntax.lean:446-466: stxNodeKind := currNamespace ++ name; the generated name starts with the category, :335-358): `syntax (name := D)` for a builtin door kind is refused (probes r5b/probes/p3a, p3b: 'parser [anonymous] was not found' / 'already declared'), accepted for a Lake kind outside Lake where no elaborator exists (p3d), but a user `@[command_parser]` ParserDescr.node with the kind `Lean.Parser.Command.eval` and its own token is accepted and the builtin #eval elaborator runs on it (p3e: HIJACK-G ran); so the driver applies the kind rows by the node's kind NAME, whatever parser built the node"),
    ("CL-TABLE", "(iii)(c) a kind read from an environment table to BUILD a node: entries written by toolchain initialisers carry their literals into the graph through the followed registries (init / ref edges; a DK literal in an initialiser other than a _regBuiltin registration key keeps its edge, KIND-LIT-INIT), entries written by user registrations are code in force (rule E); cut registries hold no kind that is used to build a node (doors.seeds.tsv reasons)"),
    ("RUN", "the fixpoint registry and writer search descends only into code that runs (GD/DoorsRun.lean; IR forms Lean/Compiler/IR/Basic.lean:181-205): fap = a call; pap = a function value, followed only when applied (ap in the body, an argument of an ap, returned directly or one constructor level down, or handed to a parameter its callee applies, to a fixed point over the IR); a callee without an IR body applies all its parameters except the store-only externs (ST.Prim.mkRef Init/System/ST.lean:190, ST.Prim.Ref.swap :194, ST.Prim.Ref.put :198, Array.push Init/Prelude.lean:3494, Array.uset Init/Data/Array/Basic.lean:192, Array.replicate :249); a value stored in a constructor, projected and applied later in the same run is not seen (RUN-STORE): a stored field runs when its reader takes it, at the time a reg row records; self-test of five hand-made cases at every run (RUNGRAPH)"),
    ("STRCAT", "not covered: a last component of D assembled from smaller strings (String.append, interpolation) outside a Name operation; such a construction reads a non-literal string and is reported NAME-UNRESOLVED / KIND-PREFIX when a Name operation uses it")]
  let premises := if cfg.regSearch == "fixpoint" then premises else premises.push
    ("REG-BOUND", s!"registries and writers of this table come from the bounded search (two helper levels below each initializer, two writer rounds, full graph of round four); measured in the same run, {regNote}; writers: {writersB.size} bounded, {writersFixN} by the run-graph fixpoint, {wMiss} bounded writers not found by it; the table is provisional until the run-graph fixpoint registries are decided")
  for (pid, txt) in premises do rep := rep.push s!"PREMISE\t{pid}\t{txt}"
  let keyed := keyedTables.qsort nameLt |>.map (s!"KEYED\t{·}")
  -- G4: the command line (it holds the output paths) goes to a side file, so the report is
  -- identical across runs
  writeLines (cfg.report.withExtension "command.txt") #[s!"COMMAND\t{cfg.command}"]
  writeLines cfg.report (#[counts] ++ keyed ++ rep.qsort (· < ·))
  IO.println counts
  if fail then
    IO.eprintln "doors: the seed check failed (see ERROR / UNLISTED lines of the report)"
    return 4
  return 0

end GD.Doors
