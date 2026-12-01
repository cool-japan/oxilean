/-
Fixture generator for `crates/oxilean-syntax/tests/filemap_lean.rs`.

Run with Lean v4.37.0-rc1 (`lean filemap_fixture.lean > filemap_fixture.out`). The output is the
behaviour of real Lean's `Lean.FileMap` (`Lean/Data/Position.lean`); the Rust test replays every line.

Line formats (fields separated by a tab; `<hex>` is the UTF-8 bytes of the source in hexadecimal,
`<i>` the index of the source in this file's list):
  F <i> <hex source> <positions, comma separated>
  P <i> <byte position> <line> <column>          -- FileMap.toPosition
  O <i> <line> <column> <byte position>          -- FileMap.ofPosition
  L <i> <line> <byte position>                   -- FileMap.lineStart
-/
import Lean
open Lean

def hexDigit (n : Nat) : Char := if n < 10 then Char.ofNat (48 + n) else Char.ofNat (87 + n)

def hex (s : String) : String :=
  s.toUTF8.foldl (fun acc b => (acc.push (hexDigit (b.toNat / 16))).push (hexDigit (b.toNat % 16))) ""

def sources : List String := [
  "", "a", "a\n", "a\nb", "\n", "\n\n", "αβ\nγ", "a\r\nb", "ab\ncd\n", "x\n\ny",
  "def f := 1\n-- 日本語\ntheorem 𝒜 : True := trivial\n", "𝒜", "é\n"]

def main : IO Unit := do
  let mut i := 0
  for src in sources do
    let fm := FileMap.ofString src
    let ps := ",".intercalate (fm.positions.toList.map fun p => toString p.byteIdx)
    IO.println s!"F\t{i}\t{hex src}\t{ps}"
    for k in [0:src.utf8ByteSize + 4] do
      let p := fm.toPosition ⟨k⟩
      IO.println s!"P\t{i}\t{k}\t{p.line}\t{p.column}"
    let lines := fm.positions.size
    for line in [0:lines + 2] do
      IO.println s!"L\t{i}\t{line}\t{(fm.lineStart line).byteIdx}"
      for col in [0:6] do
        IO.println s!"O\t{i}\t{line}\t{col}\t{(fm.ofPosition ⟨line, col⟩).byteIdx}"
    i := i + 1

#eval main
