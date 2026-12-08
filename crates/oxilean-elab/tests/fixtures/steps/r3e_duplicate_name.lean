-- A name declared twice in the file (sites of the verdict, round 3): Lean's
-- `checkNotAlreadyDeclared`, reported at the name.
def a : Type := Prop
def a : Type := Prop

theorem t1 (p : Prop) (hp : p) : p := hp
theorem t1 (p : Prop) (hp : p) : p := hp

namespace N
def b : Nat := 1
end N
def N.b : Nat := 2

def c : Nat := 1
theorem c (p : Prop) (hp : p) : p := hp
