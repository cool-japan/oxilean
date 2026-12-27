-- S4w part 3c (checker B's note N1): two plain definitions, the second right below the first.
#guard_msgs (drop error) in
mutual
def zzg (n : Nat) : Nat := n
def zzg.eq_1 : Nat := 1
end
#guard_msgs (drop error) in
@[simp] theorem zzt : zzg 1 = 1 := rfl
example (zzg : Nat) : Nat := zzg
