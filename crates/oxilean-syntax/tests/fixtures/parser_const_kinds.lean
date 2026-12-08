-- The node kinds (`ParserInfo.collectKinds`) of the toolchain's parser-typed constants that
-- a `dynamicQuot` of the gold dump names and that the grammar dump held no definition of
-- before W9. Since W9 the dump defines them and `tests/parser_info_lean.rs` checks the compiled
-- kinds against this output. Output: name TAB kinds (sorted).
import Lean
open Lean Parser

def kindsOf (p : Parser) : Array String :=
  ((p.info.collectKinds {}).foldl (fun acc k _ => acc.push (toString k)) #[]).qsort (· < ·)

#eval show IO Unit from do
  for (n, p) in [(`Lean.Parser.Term.matchAltExpr, Term.matchAltExpr),
                 (`Lean.Parser.Term.bracketedBinderF, Term.bracketedBinderF)] do
    IO.println s!"{n}\t{String.intercalate " " (kindsOf p).toList}"
