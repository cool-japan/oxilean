import AB.M
/-! attack-b probe: importer of AB.M. If `str` now names the identifier parser, the first #check
fails to parse at the string and the second parses. -/
syntax "abs1 " str : term
macro_rules | `(abs1 $_x) => `(0)
#check (abs1 "lit")
#check (abs1 someIdent)
#eval show Lean.CoreM Bool from do
  return (← Lean.Parser.parserAliasesRef.get).contains `str
