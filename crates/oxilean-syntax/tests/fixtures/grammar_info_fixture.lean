/-
Fixture generator for `crates/oxilean-syntax/tests/grammar_info.rs`.

Run with Lean v4.37.0-rc1 and keep the data lines:
  lean grammar_info_fixture.lean | grep -E '^I\t' > grammar_info_fixture.out
The output is the static information (`Parser.info`) real Lean computes for a few native parsers
and for the Lean combinators whose information `oxilean_syntax::grammar` writes by hand
(`combinators.rs`, `natives.rs`); the Rust test computes the same values and compares.

Line format (fields separated by a tab; `<hex>` is the UTF-8 bytes of a string in lower-case
hexadecimal, lists are comma-separated):
  I <label> <first tokens> <collectTokens [] as hex list, Lean's order> <collectKinds {} as hex list of Name.toString, sorted>
with <first tokens> one of `epsilon`, `unknown`, `tokens:<hex list>`, `optTokens:<hex list>`.
-/
import Lean
open Lean Lean.Parser

def hexDigit (n : Nat) : Char := if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

def hex (s : String) : String :=
  s.toUTF8.foldl (fun acc b => (acc.push (hexDigit (b.toNat / 16))).push (hexDigit (b.toNat % 16))) ""

def hexList (l : List String) : String := ",".intercalate (l.map hex)

def firstTokensText : FirstTokens → String
  | .epsilon => "epsilon"
  | .unknown => "unknown"
  | .tokens ts => "tokens:" ++ hexList ts
  | .optTokens ts => "optTokens:" ++ hexList ts

def kindsText (p : Parser) : String :=
  let kinds := (p.info.collectKinds {}).toList.map (fun (k, _) => k.toString)
  hexList (kinds.toArray.qsort (· < ·)).toList

def line (label : String) (p : Parser) : IO Unit :=
  IO.println s!"I\t{label}\t{firstTokensText p.info.firstTokens}\t{hexList (p.info.collectTokens [])}\t{kindsText p}"

#eval show IO Unit from do
  line "mkAntiquot foo K false false" (mkAntiquot "foo" `K.k false false)
  line "mkAntiquot foo K true false" (mkAntiquot "foo" `K.k true false)
  line "mkAntiquot foo K false true" (mkAntiquot "foo" `K.k false true)
  line "mkAntiquot foo K true true" (mkAntiquot "foo" `K.k true true)
  line "mkAntiquotSplice K a b" (mkAntiquotSplice `K.k (symbol "a") (symbol "b"))
  line "many a" (many (symbol "a"))
  line "optional a" (optional (symbol "a"))
  line "symbol spaced" (symbol " foo ")
  line "nonReservedSymbol spaced" (nonReservedSymbol " foo " false)
  line "unicodeSymbol" (unicodeSymbol " → " " -> ")
  line "strLit" strLit
  line "fieldIdx" fieldIdx
  line "hygieneInfoNoAntiquot" hygieneInfoNoAntiquot
  line "identNoAntiquot" identNoAntiquot
  line "numLitNoAntiquot" numLitNoAntiquot
  line "interpolatedStrNoAntiquot" (interpolatedStrNoAntiquot (symbol "x"))
  line "commentBody" Command.commentBody
  line "versoCommentBody" Command.versoCommentBody
  line "docCommentOpen" (Command.docCommentOpen "/-- ")
  line "Html content" Lean.Html.Syntax.content
