import Lean

-- An `initialize` outside the closed set of `frontend::initializers` (its value is a `do` block
-- with a `let … ←` of its own) that adds nothing the importer's parser reads: real Lean's probe
-- (`tests/fixtures/frontend/init_probe/ImpR.InitQuiet.tsv`) records no change of any table. With
-- that measured answer the importer `u_init_quiet` is known; without it, the gap of step S4f.
initialize impRQuietRef : IO.Ref Nat ←
  let r ← IO.mkRef 1
  r.modify (· + 1)
  pure r
syntax "zzquiet" : term
