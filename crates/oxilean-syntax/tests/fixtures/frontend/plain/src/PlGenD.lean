-- W11 S4v, seventh run: the name `XC` that PlGenC's text also declares (Lean refused it there),
-- accepted here as a coinductive predicate, whose summary records no kind.
coinductive XC (r : Nat → Nat → Prop) : Nat → Prop where
  | step (a b : Nat) (h : r a b) (t : XC r b) : XC r a
