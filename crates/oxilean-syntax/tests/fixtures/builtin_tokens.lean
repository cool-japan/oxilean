import Lean
/-!
W9 instrument 2, K4: the token table `Lean.Parser.parseHeader` starts from
(`getTokenTable (← mkEmptyEnvironment)`, `Lean/Parser/Module.lean`): the parser extension's initial
state (`ParserExtension.mkInitial`, `Lean/Parser/Extension.lean`) is `builtinTokenTable`, the
tokens of every builtin parser of the running `lean`. Printed sorted, one per line; the crate
ships the same table, dumped by `tools/lean-grammar-dump` (`grammardump builtintokens`), as
`data/core.builtin-tokens.txt`.
-/
#eval show IO Unit from do
  let env ← Lean.mkEmptyEnvironment
  for t in (Lean.Parser.getTokenTable env).values.qsort (· < ·) do
    IO.println t
