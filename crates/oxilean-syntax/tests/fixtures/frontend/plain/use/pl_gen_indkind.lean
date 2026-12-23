-- W11 S4v, third run, item 1 (rule (a) per kind of constant): below an `inductive` type Lean
-- generates the names of `mkAuxConstructions` and the kernel's recursor
-- (`env::generated::inductive_component_generated`): a free lowercase name registers,
-- `I.casesOn` is refused.
inductive I where
  | c1
  | c2
syntax (name := I.free_name) "zzifree" : term
#check (zzifree)
syntax (name := I.casesOn) "zzicases" : term
#check (zzicases)
