/-
The table of Lean's character predicates over every Unicode scalar value (W10 step S0e), for
`tests/native/harness/fixtures/char_predicates/`: one `P` line per predicate with its name, the
number of scalar values examined and the code points (decimal) for which it is true. Run with the
pinned Lean (`leanlock.sh 4000 lean table.lean`); the output is `table.out`.
-/
def scan (name : String) (p : Char → Bool) : IO Unit := do
  let mut hits : Array Nat := #[]
  let mut seen := 0
  for n in [0:0x110000] do
    if n < 0xd800 || 0xdfff < n then
      seen := seen + 1
      if p (Char.ofNat n) then hits := hits.push n
  IO.println s!"P\t{name}\t{seen}\t{" ".intercalate (hits.toList.map toString)}"

#eval scan "Char.isWhitespace" Char.isWhitespace
#eval scan "Char.isAlpha" Char.isAlpha
#eval scan "Char.isDigit" Char.isDigit
