namespace N

def bad : Nat → Nat
  | 0 => 0
  | _ => 1

theorem ok (p : Prop) (hp : p) : p := hp

end N

theorem use_bad : N.bad Nat.zero = Nat.zero := rfl

open N in
theorem use_bad2 : bad Nat.zero = Nat.zero := rfl

theorem use_ok (p : Prop) (hp : p) : p := N.ok p hp
