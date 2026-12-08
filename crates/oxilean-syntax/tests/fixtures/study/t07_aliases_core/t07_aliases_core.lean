import Lean
open Lean Parser
-- dump the parser alias table as registered by initializers (core only: `import Lean`)
#eval show IO Unit from do
  let als ← parserAliasesRef.get
  let infos ← parserAliases2infoRef.get
  let kinds ← parserAlias2kindRef.get
  let mut rows : Array String := #[]
  for (n, v) in als.toList do
    let arity := match v with | .const _ => "const" | .unary _ => "unary" | .binary _ => "binary"
    let info := infos.getD n {}
    let st := match info.stackSz? with | some k => toString k | none => "sum"
    let kind := (kinds.find? n).map toString |>.getD ""
    let ft := match v with | .const p => toString p.info.firstTokens | _ => ""
    rows := rows.push s!"ALIAS\t{n}\t{arity}\t{info.declName}\t{st}\t{info.autoGroupArgs}\t{kind}\t{ft}"
  for r in rows.qsort (· < ·) do IO.println r
