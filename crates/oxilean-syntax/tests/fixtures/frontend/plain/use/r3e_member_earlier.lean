-- S4w part 3e (rule R-3e-2): a MEMBER of an element (the constructor `zzA.b`) stands from an earlier command of the
-- file; the constants of the two elements are new.
def zzA.b : Nat := 1
mutual
inductive zzA where | b : zzA
inductive zzB where | c : zzB
end
open zzB in
example : Nat := 1
