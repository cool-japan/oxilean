/-
order_real.lean: the category tables of `import Lean, Lake` as the real `lean` executable builds
them, written with the fingerprint of `grammardump order` (GD/Check.lean), one line per table list:

  <category> \t <table> \t <token> \t <fingerprint>␟<fingerprint>…   (sorted)

`grammardump order … --out F.tsv` writes the same listing from its own process to `F.tsv.real`;
the two files must be identical. That shows that the builtin registration order the dump tool
sees (it links the same Lean library) is the order of the `lean` executable.

Run (one Lean process, under the memory guard), with the output file in ORDER_REAL_OUT:
  ORDER_REAL_OUT=<file> $OXILEAN_LEAN_GUARD 4000 $OXILEAN_LEAN_SYSROOT/bin/lean order_real.lean
-/
import Lean
import Lake
-- no `open`: opening `Lean` would activate its scoped syntax (e.g. `with_annotate_term`)

def fingerprintR (info : Lean.Parser.ParserInfo) (prio : Nat) : String :=
  let kinds := (info.collectKinds {}).toList.map (fun (k, _) => toString k) |>.toArray.qsort (· < ·)
  let ft : String := match info.firstTokens with
    | .epsilon => (Lean.Json.mkObj [("k", "epsilon")]).compress
    | .unknown => (Lean.Json.mkObj [("k", "unknown")]).compress
    | .tokens l => (Lean.Json.mkObj [("k", "tokens"), ("toks", Lean.toJson l)]).compress
    | .optTokens l => (Lean.Json.mkObj [("k", "optTokens"), ("toks", Lean.toJson l)]).compress
  s!"{prio}|{ft}|{info.collectTokens []}|{kinds}"

#eval show Lean.Elab.Command.CommandElabM Unit from do
  let pst := Lean.Parser.parserExtension.getState (← Lean.getEnv)
  let mut rows : Array String := #[]
  for (cn, cat) in pst.categories do
    let mut lists : Array (String × String × List (Lean.Parser.Parser × Nat)) := #[]
    for (tk, l) in cat.tables.leadingTable do lists := lists.push ("leading", tk.toString (escape := false), l)
    lists := lists.push ("leadingAny", "", cat.tables.leadingParsers)
    for (tk, l) in cat.tables.trailingTable do lists := lists.push ("trailing", tk.toString (escape := false), l)
    lists := lists.push ("trailingAny", "", cat.tables.trailingParsers)
    for (tbl, tk, l) in lists do
      if l.isEmpty then continue
      let fps := l.map fun (p, prio) => fingerprintR p.info prio
      rows := rows.push s!"{cn}\t{tbl}\t{tk}\t{"\x1f".intercalate fps}"
  let some out ← IO.getEnv "ORDER_REAL_OUT" | Lean.throwError "set ORDER_REAL_OUT"
  IO.FS.writeFile out ("\n".intercalate (rows.qsort (· < ·)).toList ++ "\n")
  Lean.logInfo m!"{rows.size} table lists written to {out}"
