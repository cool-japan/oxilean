-- W11 S4v, third run, item 1 (rule (a) per kind of constant, in a `mutual` block): the
-- tracker elaborates the declarations of the block one by one, so each constant has the kind
-- of its own command; Lean generates below them the names of the same lists (probe
-- `handover/w11-s4v-work/i9/probe/mutual.lean`: `_f`, `match_1`, `mutual_induct`, `below_1`,
-- `rec_1`, …): free lowercase names register below a function and a type of a block,
-- `A.below_1` (the nested occurrence `List B`, `Lean/Meta/Constructions/BRecOn.lean:127-128`)
-- is refused.
mutual
def ev : Nat → Bool
  | 0 => true
  | n+1 => od n
def od : Nat → Bool
  | 0 => false
  | n+1 => ev n
end
mutual
inductive A where
  | a0
  | a1 : B → A
inductive B where
  | b0
  | b1 : A → List B → B
end
syntax (name := ev.free_name) "tokMa" : term
#check (tokMa)
syntax (name := A.free_name) "tokMb" : term
#check (tokMb)
syntax (name := B.free_name) "tokMc" : term
#check (tokMc)
syntax (name := A.below_1) "tokMd" : term
#check (tokMd)
