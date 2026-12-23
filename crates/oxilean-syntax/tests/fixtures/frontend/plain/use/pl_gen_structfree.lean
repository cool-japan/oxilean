-- W11 S4v (entry 4, finding B-F10; the reading SUSPECTED until real Lean answers): below a
-- structure without parents the lowercase names Lean generates are a closed list
-- (`mkAuxConstructions`, `Lean/Elab/MutualInductive.lean:1546-1581`, the kernel's `rec`, the
-- structure's projections; reserved names: `congr_simp` below any constant,
-- `Lean/Meta/CongrTheorems.lean:408`). A free lowercase name registers; each generated one
-- is refused ('has already been declared').
structure L where
  x : Nat
  f : Nat → Nat
syntax (name := L.env_linter) "zzenvl" : term
#check (zzenvl)
syntax (name := L.casesOn) "zzcases" : term
#check (zzcases)
syntax (name := L.rec) "zzrec" : term
#check (zzrec)
syntax (name := L.noConfusion) "zznoconf" : term
#check (zznoconf)
syntax (name := L.ctorIdx) "zzctoridx" : term
#check (zzctoridx)
syntax (name := L.congr_simp) "zzcongr" : term
#check (zzcongr)
syntax (name := L.x) "zzfieldx" : term
#check (zzfieldx)
