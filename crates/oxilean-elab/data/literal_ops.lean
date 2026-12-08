-- The literal oracle of the prelude (tests/prelude_types.rs, `literal_operations_compute_lean_s_values`):
-- OxiLean's kernel computes the operations of `Nat` and `String` that the prelude declares
-- opaque (`Nat.add`, …, `String.append`) on literals. This file prints, for a grid of
-- literals, what real Lean v4.37.0-rc1 computes, one line `op<TAB>arg…<TAB>result` per
-- application (a string as Lean's `String.quote`). Run through
-- ~/work/oxilean-corpus/bin/lean-guarded.sh (toolchain only); its output, below the two comment
-- lines, is data/literal_ops.txt.

def grid : List Nat :=
  [0, 1, 2, 3, 5, 7, 8, 12, 18, 63, 64, 255, 1024, 4294967295, 4294967296,
   18446744073709551615, 18446744073709551616, 340282366920938463463374607431768211457]

def small : List Nat := [0, 1, 2, 3, 7, 64, 65]

def binops : List (String × (Nat → Nat → Nat)) :=
  [("Nat.add", Nat.add), ("Nat.sub", Nat.sub), ("Nat.mul", Nat.mul), ("Nat.div", Nat.div),
   ("Nat.mod", Nat.mod), ("Nat.gcd", Nat.gcd), ("Nat.land", Nat.land), ("Nat.lor", Nat.lor),
   ("Nat.xor", Nat.xor)]

def boolops : List (String × (Nat → Nat → Bool)) :=
  [("Nat.beq", Nat.beq), ("Nat.ble", Nat.ble), ("Nat.blt", Nat.blt)]

def strings : List String := ["", "a", "ab", "é", "日本", "😀x", "a\"b\\c"]

#eval show IO Unit from do
  for (n, f) in binops do
    for a in grid do
      for b in grid do
        IO.println s!"{n}\t{a}\t{b}\t{f a b}"
  for (n, f) in boolops do
    for a in grid do
      for b in grid do
        IO.println s!"{n}\t{a}\t{b}\t{f a b}"
  for a in grid do
    for b in small do
      IO.println s!"Nat.pow\t{a}\t{b}\t{Nat.pow a b}"
      IO.println s!"Nat.shiftLeft\t{a}\t{b}\t{Nat.shiftLeft a b}"
      IO.println s!"Nat.shiftRight\t{a}\t{b}\t{Nat.shiftRight a b}"
  for a in grid do
    IO.println s!"Nat.log2\t{a}\t{Nat.log2 a}"
    IO.println s!"Nat.succ\t{a}\t{Nat.succ a}"
  for s in strings do
    IO.println s!"String.length\t{s.quote}\t{s.length}"
    for t in strings do
      IO.println s!"String.append\t{s.quote}\t{t.quote}\t{(s ++ t).quote}"
