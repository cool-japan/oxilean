-- S4w part 3d (case 4): a block of inductive types, the first named as the recursor Lean generates below the
-- second.
mutual
inductive zzT.rec where
  | c : zzT.rec
inductive zzT where
  | a : zzT
end
example : Nat := 1
