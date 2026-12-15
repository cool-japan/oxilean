/-
The edge file of wave E1, step S2 (design `e1-kernel-design.DECISION.md` G11.b class 1, G11-ISPROP,
G11-MUTUAL): inductive declarations that Init and Std do not have, dumped by real Lean with
`librarydump file` (RECORDS.md section 13). Whatever real Lean refuses here is recorded as refused
(its error message in `Edge.commands.jsonl`), never changed to make it pass.

* a result sort that is zero only after level normalization (`Sort (imax u 0)`, `Sort (max 0 0)`):
  Lean's kernel decides "inductive predicate" by `normalizes_to_zero` of the result level
  (`src/kernel/inductive.cpp:262-283, 588`), a syntactic `level == zero` test does not;
* a type whose telescope reaches its sort only through a definition (the kernel whnf's each step);
* two small mutual blocks (Prop-valued with an index, Type-valued with a parameter);
* a nested block with a parameter in a user file.
-/
universe u

inductive EdgeImax : Sort (imax u 0) where
  | mk : EdgeImax

inductive EdgeMax00 : Sort (max 0 0) where
  | mk : EdgeMax00

-- the elaborator normalizes the two result levels above to `Sort 0` before the kernel sees them
-- (measured: both records end in `Sort 0`); through a definition the kernel itself meets the
-- level and must normalize it (`whnf`, then `normalizes_to_zero`):
def EdgeImaxSort := Sort (imax u 0)

inductive EdgeImaxDef : EdgeImaxSort.{u} where
  | mk : EdgeImaxDef

-- (refused by real Lean, kept as recorded: the elaborator normalizes `imax u 0` in the value of
-- `EdgeImaxSort`, which then has no universe parameter, so `EdgeImaxSort.{u}` has one level too many)

-- with the level parameters instantiated only when the kernel unfolds the definition:
def EdgeImaxSort2.{a, b} := Sort (imax a b)

inductive EdgeImaxDef2 : EdgeImaxSort2.{u, 0} where
  | mk : EdgeImaxDef2

def EdgeMaxSort := Sort (max 0 0)

inductive EdgeMaxDef : EdgeMaxSort where
  | mk : EdgeMaxDef

def EdgeMySort : Type := Prop

inductive EdgeDefSort : EdgeMySort where
  | a : EdgeDefSort
  | b : EdgeDefSort

def EdgePred : Type := Nat → Prop

inductive EdgeDefPi : EdgePred where
  | zero : EdgeDefPi 0
  | succ (n : Nat) : EdgeDefPi n → EdgeDefPi (n + 1)

mutual
inductive EdgeEven : Nat → Prop where
  | zero : EdgeEven 0
  | succ (n : Nat) : EdgeOdd n → EdgeEven (n + 1)
inductive EdgeOdd : Nat → Prop where
  | succ (n : Nat) : EdgeEven n → EdgeOdd (n + 1)
end

mutual
inductive EdgeTree (α : Type u) : Type u where
  | node : α → EdgeForest α → EdgeTree α
inductive EdgeForest (α : Type u) : Type u where
  | nil : EdgeForest α
  | cons : EdgeTree α → EdgeForest α → EdgeForest α
end

inductive EdgeRose (α : Type u) : Type u where
  | node : α → List (EdgeRose α) → EdgeRose α
