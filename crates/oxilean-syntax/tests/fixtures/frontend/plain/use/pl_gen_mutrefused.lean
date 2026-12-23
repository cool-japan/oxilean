-- R1b-F2: Lean refuses a block whose elements are no declarations; nothing of it runs.
#guard_msgs (drop error) in
mutual
syntax "zzM" : term
end
def usesM (zzM : Nat) : Nat := zzM
syntax "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
#guard_msgs (drop error) in
mutual
syntax "zzN" : term
def a2 : Nat := 1
end
def usesN (zzN : Nat) : Nat := zzN
