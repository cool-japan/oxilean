/-
Fixture generator for `crates/oxilean-syntax/tests/name_lean.rs`.

Run with Lean v4.37.0-rc1 and keep the data lines:
  lean name_fixture.lean | grep -E '^[TRAMOGS]\t' > name_fixture.out
(Lean also prints the messages and backtraces of the panics that some cases provoke on purpose;
they contain machine addresses and are not part of the fixture.) The output is the
behaviour of real Lean for `Name.toString`, `String.toName`, `Name.append`, the macro-scope
functions and the small `Name` helpers; the Rust test replays every line.

Line formats (fields separated by a tab; `<name>` is the structural encoding below, `<hex>` is the
UTF-8 bytes of a string in lower-case hexadecimal):
  T <name> <hex toString> <hex toString (escape := false)>
  R <hex input> <name of input.toName>
  A <name a> <name b> <name (a ++ b)>
  M <name n> <hasMacroScopes> <name eraseMacroScopes> <name view.name> <name view.imported> <name view.ctx> <scopes> <name view.review>
  O <name a> <name b> <a.isPrefixOf b> <a.isSuffixOf b> <cmp a b> <name b.replacePrefix a `X.Y> <name or "none" of b.eraseSuffix? a>
  G <name n> <name getRoot> <name getPrefix> <getNumParts> <isAtomic> <hasNum> <isInaccessibleUserName> <isInternal> <name appendAfter "_x"> <name appendIndexAfter 7> <name appendBefore "p_">
  S <name ctx> <name n> <scope> <name addMacroScope ctx n scope>

Structural encoding of a name: `-` for the anonymous name, otherwise the components from the root,
separated by `/`: `s<hex>` for a string component, `n<decimal>` for a numeric one.
-/
import Lean
open Lean

def hexDigit (n : Nat) : Char := if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

def hex (s : String) : String :=
  s.toUTF8.foldl (fun acc b => (acc.push (hexDigit (b.toNat / 16))).push (hexDigit (b.toNat % 16))) ""

def enc (n : Name) : String :=
  match n with
  | .anonymous => "-"
  | n => "/".intercalate (n.components.map fun c =>
      match c with
      | .str _ s => "s" ++ hex s
      | .num _ k => "n" ++ toString k
      | .anonymous => "?")

def s1 (s : String) : Name := .str .anonymous s
def ch (cp : Nat) : String := String.singleton (Char.ofNat cp)

def boundaryCodePoints : List Nat := [
  0x3b0, 0x3b1, 0x3bb, 0x3c9, 0x3ca, 0x3fb, 0x3fc, 0x390, 0x391, 0x3a0, 0x3a3, 0x3a9, 0x3aa,
  0x1eff, 0x1f00, 0x1ffe, 0x1fff, 0x20ff, 0x2100, 0x2115, 0x214f, 0x2150,
  0x1d49b, 0x1d49c, 0x1d59f, 0x1d5a0, 0xbf, 0xc0, 0xd7, 0xe9, 0xf7, 0xff, 0x100, 0x17f, 0x180,
  0x207f, 0x2080, 0x2089, 0x208a, 0x208f, 0x2090, 0x209c, 0x209d,
  0x1d61, 0x1d62, 0x1d6a, 0x1d6b, 0x2c7b, 0x2c7c, 0x2c7d,
  0x5f, 0x27, 0x21, 0x3f, 0x30, 0x39, 0x41, 0x5a, 0x61, 0x7a, 0x40, 0x5b, 0x60, 0x7b,
  0x2d, 0x20, 0x2e, 0x23, 0x271d, 0xab, 0xbb, 0x0a, 0x09, 0x4e2d]

def privName : Name :=
  .str (.str (.str (.num (.str (.str (.str (s1 "_private") "Lean") "Parser") "Basic") 0) "Lean") "Parser") "addQuotDepth"

def scoped1 : Name := addMacroScope `Mod.A `foo 1
def scoped2 : Name := addMacroScope `Mod.A scoped1 2
def scoped3 : Name := addMacroScope `Other.B scoped2 5
def scoped4 : Name := addMacroScope `Mod.A (.str (s1 "a b") "c.d") 9

def baseNames : List Name := [
  .anonymous, `a, `a.b, `Lean.Parser.Term.app, s1 "a.b", s1 "", .str `a "", .str (s1 "") "a",
  s1 "term_+_", s1 "a»b", s1 "«a»", s1 "«a", s1 "12", s1 "1a", s1 "a1", s1 "[anonymous]",
  .num .anonymous 5, .num `a 3, .str (.num .anonymous 1) "b", .num (.num `a 1) 2, .num .anonymous 0,
  .str (.num `a 3) "b c", privName,
  s1 "_", .str (s1 "_") "a b", s1 "#eval", .str (s1 "#x") "a b", s1 "?u", .str (s1 "?u") "+",
  .str `a "#b", .str `a "?b", .num (s1 "#x") 3, .str (.num .anonymous 3) "#b", .str (.num .anonymous 3) "a b",
  s1 "x✝", .str (s1 "a b") "x✝", .str (s1 "x✝") "a b", s1 "_inaccessible", .str (s1 "a b") "_inaccessible",
  .num (.str (s1 "a b") "x✝") 4, .str (.str (s1 "a b") "_inaccessible") "c d",
  .str (s1 "a b") "_hyg", .num (.str (s1 "a b") "_hyg") 3, .str (.str (s1 "a b") "_hyg") "c",
  scoped1, scoped2, scoped3, scoped4,
  s1 "a b", s1 "a-b", s1 "a\nb", s1 "x'", s1 "x!", s1 "x?", s1 "!a", s1 "'a", s1 "?", s1 "#",
  `α.β₁, s1 "a₁", s1 "ₐ", s1 "λ", s1 "Π", s1 "Σ", s1 "ℕ", s1 "fun", s1 "«»", s1 "a.«b»",
  .str (.str `Mathlib "Tactic") "«term_∘_»", .str `Lean "binderTerm∈_", `Lean.«term_+_»,
  .str (s1 "a»") "b c", .str (s1 "b c") "a»", s1 "a.b»", s1 "»", s1 "«"]

def unicodeNames : List Name :=
  (boundaryCodePoints.map fun cp => s1 (ch cp)) ++
  (boundaryCodePoints.map fun cp => s1 ("a" ++ ch cp)) ++
  (boundaryCodePoints.map fun cp => .str `p (ch cp ++ "a"))

def readerInputs : List String := [
  "a", "a.b", "Lean.Parser.Term.app", "«a.b».c", "a.1", "a.01", "a.007.b", "1", "0", "12.34", "",
  ".", "a.", ".a", "a..b", "a b", "«a", "«»", "a.«»", "«a»b", "«a».«b»", "α.β₁", "a.«b c».d", "x✝",
  "a-b", "a.b'", "12ab", "a.1.b", "«a»».b", "_", "a.b.", "a.«b", "«a»", "a.«»»", "x?.y!", "ℕ.a",
  "λ", "a.λ", "«λ»", "_private.Lean.Parser.Basic.0.Lean.Parser.addQuotDepth", "[anonymous]",
  "a.«b.c».«».d", "«a»\n", " a", "a .b", "a.b c", "#a", "a.#b", "'a", "a'", "a.1a", "1.a", "a.«1»",
  "0x10", "a.0x10", "1_000", "a.1_000", "«a».1", "a.«"]

def appendPairs : List (Name × Name) := [
  (`a, `b), (`a.b, `c.d), (.anonymous, `a), (`a, .anonymous), (.anonymous, .anonymous),
  (`a, .num .anonymous 3), (.num .anonymous 3, `a), (`Lean.Parser.Term, `antiquot),
  (`k ++ `pseudo, `antiquot), (`k ++ Name.anonymous, `antiquot),
  (scoped1, `b), (`b, scoped1), (scoped3, `x.y), (`x.y, scoped3), (scoped1, scoped2)]

def opPairs : List (Name × Name) := [
  (`a, `a.b), (`a.b, `a), (`a.b, `a.b), (.anonymous, `a), (`a, .anonymous), (.anonymous, .anonymous),
  (`b, `a.b), (`a, `ab), (`a.b, `a.b.c.d), (`c.d, `a.b.c.d), (.num `a 1, .num `a 2), (.num `a 2, .num `a 1),
  (.num `a 1, .str `a "1"), (`a.b, `a.c), (`a.c, `a.b), (`b, `a.z), (`a.z, `b), (`A, `a), (`a, `B),
  (.num .anonymous 1, `a), (`a, .num .anonymous 1), (.num .anonymous 10, .num .anonymous 9),
  (s1 "é", s1 "z"), (s1 "ab", s1 "a"), (`_root_, `_root_.a.b), (`a.b, .num (.str `a "b") 3),
  (.num .anonymous 3, .num (.str `a "b") 3), (`a.b.c, `a.b)]

def macroNames : List Name := [
  `a, scoped1, scoped2, scoped3, scoped4, .str (s1 "a") "_hyg", .num (.str `a "_hyg") 1,
  .num (.str (.str `a "_@") "_hyg") 1, .num (.num (.str (.str (.str `a "_@") "M") "_hyg") 1) 2,
  .num (.num (.str (.num (.str (.str (.str `a.b "_@") "M") "N") 4) "_hyg") 1) 2,
  .num (.str (.str (.num (.num (.str (.str `x "_@") "I") 7) 8) "C") "_hyg") 1]

def b2s (b : Bool) : String := if b then "true" else "false"
def ord2s : Ordering → String
  | .lt => "lt"
  | .eq => "eq"
  | .gt => "gt"

def main : IO Unit := do
  for n in baseNames ++ unicodeNames do
    IO.println s!"T\t{enc n}\t{hex n.toString}\t{hex (n.toString (escape := false))}"
  for s in readerInputs do
    IO.println s!"R\t{hex s}\t{enc s.toName}"
  for (a, b) in appendPairs do
    IO.println s!"A\t{enc a}\t{enc b}\t{enc (a ++ b)}"
  for n in macroNames do
    let v := extractMacroScopes n
    let scopes := ",".intercalate (v.scopes.map toString)
    IO.println s!"M\t{enc n}\t{b2s n.hasMacroScopes}\t{enc n.eraseMacroScopes}\t{enc v.name}\t{enc v.imported}\t{enc v.ctx}\t{scopes}\t{enc v.review}"
  for (a, b) in opPairs do
    let es := match b.eraseSuffix? a with
      | some r => enc r
      | none => "none"
    IO.println s!"O\t{enc a}\t{enc b}\t{b2s (a.isPrefixOf b)}\t{b2s (a.isSuffixOf b)}\t{ord2s (a.cmp b)}\t{enc (b.replacePrefix a `X.Y)}\t{es}"
  for n in baseNames do
    IO.println s!"G\t{enc n}\t{enc n.getRoot}\t{enc n.getPrefix}\t{n.getNumParts}\t{b2s n.isAtomic}\t{b2s n.hasNum}\t{b2s n.isInaccessibleUserName}\t{b2s n.isInternal}\t{enc (n.appendAfter "_x")}\t{enc (n.appendIndexAfter 7)}\t{enc (n.appendBefore "p_")}"
  for (ctx, n, scp) in [(`Mod.A, `foo, 1), (`Mod.A, scoped1, 2), (`Other.B, scoped2, 5), (`Other.B, scoped3, 6), (`Mod.A, scoped3, 6), (`M, Name.anonymous, 0)] do
    IO.println s!"S\t{enc ctx}\t{enc n}\t{scp}\t{enc (addMacroScope ctx n scp)}"

#eval main
