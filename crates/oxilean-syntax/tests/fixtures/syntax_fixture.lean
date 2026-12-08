/-
Fixture generator for `crates/oxilean-syntax/tests/syntax_lean.rs`.

Run with Lean v4.37.0-rc1 and keep the data lines:
  lean syntax_fixture.lean | grep -E '^X\t' > syntax_fixture.out
(`reprint` of a `choice` node without children panics in Lean; the message and its backtrace are
not part of the fixture.) The output is the behaviour of real Lean for the position and whitespace functions of `Syntax` on
hand-built trees; the Rust test rebuilds every tree from its encoding and replays every line.

One line per tree, fields separated by a tab (`<hex>` = UTF-8 bytes in lower-case hexadecimal,
optional values are `none` or the value):
  X <i> <hex source> <tree> <getPos?> <getPos? canonicalOnly> <getTailPos?> <getTailPos? canonicalOnly>
    <getTrailingSize> <getTrailingTailPos?> <hasMissing> <name getKind> <hex reprint> <tree updateLeading>
    <tree getHead?> <tree unsetTrailing> <getSubstring? false false> <getSubstring? true true>

Encoding of a tree, in pre-order, items separated by one blank:
  M                                missing
  N<info>:<name>:<n>               node with n children (they follow)
  A<info>:<hex value>              atom
  I<info>:<hex raw text>:<name>    identifier
<info> is `n` (none), `s<pos>,<endPos>,<0|1 canonical>` (synthetic) or
`o<leading start>,<leading stop>,<pos>,<trailing start>,<trailing stop>,<endPos>` (original).
<name> is `-` for the anonymous name, otherwise components separated by `/`: `s<hex>` or `n<decimal>`.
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

def encInfo : SourceInfo → String
  | .original l p t e =>
    s!"o{l.startPos.byteIdx},{l.stopPos.byteIdx},{p.byteIdx},{t.startPos.byteIdx},{t.stopPos.byteIdx},{e.byteIdx}"
  | .synthetic p e c => s!"s{p.byteIdx},{e.byteIdx},{if c then 1 else 0}"
  | .none => "n"

partial def encStx : Syntax → String
  | .missing => "M"
  | .node i k args =>
    s!"N{encInfo i}:{enc k}:{args.size}" ++ String.join (args.toList.map fun a => " " ++ encStx a)
  | .atom i v => s!"A{encInfo i}:{hex v}"
  | .ident i raw v _ => s!"I{encInfo i}:{hex raw.toString}:{enc v}"

def sub (src : String) (a b : Nat) : Substring.Raw := ⟨src, ⟨a⟩, ⟨b⟩⟩

/-- A token `p .. e` of `src` with trailing whitespace up to `t` and empty leading. -/
def tok (src : String) (p e t : Nat) : SourceInfo := .original (sub src p p) ⟨p⟩ (sub src e t) ⟨e⟩

def at' (src : String) (p e t : Nat) (v : String) : Syntax := .atom (tok src p e t) v
def id' (src : String) (p e t : Nat) (v : String) : Syntax := .ident (tok src p e t) (sub src p e) (.mkSimple v) []
def nd (k : Name) (args : Array Syntax) : Syntax := .node .none k args

def srcA := "f x  + 1\n"
def treeA : Syntax :=
  nd `add #[nd `app #[id' srcA 0 1 2 "f", nd nullKind #[id' srcA 2 3 5 "x"]], at' srcA 5 6 7 "+",
    nd numLitKind #[at' srcA 7 8 9 "1"]]
def srcB := "0123456789ab"
def srcC := "a -- c\n  b"
def srcD := "x\n\ny  \n z"
def srcE := "αβ γ\n"

def cases : List (String × Syntax) := [
  (srcA, treeA),
  (srcA, nd `k #[.atom .none "a", at' srcA 2 3 5 "x"]),
  (srcB, .node (.synthetic ⟨3⟩ ⟨5⟩ false) `k #[at' srcB 10 11 11 "a"]),
  (srcB, .node (.synthetic ⟨3⟩ ⟨5⟩ true) `k #[at' srcB 10 11 11 "a"]),
  (srcB, nd `k #[.atom (.synthetic ⟨1⟩ ⟨2⟩ false) "1", .atom (.synthetic ⟨4⟩ ⟨6⟩ true) "45"]),
  (srcB, nd `k #[.atom (.synthetic ⟨1⟩ ⟨2⟩ true) "1", .atom (.synthetic ⟨4⟩ ⟨6⟩ false) "45"]),
  ("", nd nullKind #[]),
  ("", .missing),
  (srcA, nd `k #[.missing, at' srcA 2 3 5 "x", nd nullKind #[]]),
  (srcA, nd `k #[at' srcA 2 3 5 "x", .missing]),
  (srcC, nd nullKind #[at' srcC 0 1 9 "a", at' srcC 9 10 10 "b"]),
  (srcD, nd `k #[at' srcD 0 1 3 "x", nd `m #[at' srcD 3 4 8 "y"], at' srcD 8 9 9 "z"]),
  (srcA, nd choiceKind #[treeA, treeA]),
  (srcA, nd choiceKind #[treeA, .atom .none "x"]),
  (srcA, nd choiceKind #[]),
  (srcE, nd `k #[id' srcE 0 4 5 "αβ", at' srcE 5 7 8 "γ"]),
  (srcA, .ident (tok srcA 0 1 2) (sub srcA 0 1) `g.h []),
  (srcA, at' srcA 5 6 7 "+"),
  (srcA, nd `k #[.atom (.original (sub srcA 0 2) ⟨2⟩ (sub srcA 3 5) ⟨3⟩) "x", at' srcA 5 6 7 "+"]),
  ("ab", nd `k #[.atom .none "a", .ident .none (sub "ab" 1 2) `b []])
]

def optPos : Option String.Pos.Raw → String
  | some p => toString p.byteIdx
  | none => "none"

def optSub : Option Substring.Raw → String
  | some s => s!"{s.startPos.byteIdx},{s.stopPos.byteIdx}"
  | none => "none"

def main : IO Unit := do
  let mut i := 0
  for (src, t) in cases do
    let fields := [
      "X", toString i, hex src, encStx t,
      optPos t.getPos?, optPos (t.getPos? (canonicalOnly := true)),
      optPos t.getTailPos?, optPos (t.getTailPos? (canonicalOnly := true)),
      toString t.getTrailingSize, optPos t.getTrailingTailPos?,
      toString t.hasMissing, enc t.getKind,
      (match t.reprint with | some s => hex s | none => "none"),
      encStx t.updateLeading,
      (match t.getHead? with | some h => encStx h | none => "none"),
      encStx t.unsetTrailing,
      optSub (t.getSubstring? (withLeading := false) (withTrailing := false)),
      optSub (t.getSubstring? (withLeading := true) (withTrailing := true))]
    IO.println ("\t".intercalate fields)
    i := i + 1

#eval main
