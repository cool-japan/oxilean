-- Names that need guillemets (round 4, S2-08): every surface prints a name as Lean's
-- `Name.toString` does.

def «my weird name» (n : Nat) : Nat := n

theorem «a b» (p : Prop) (hp : p) : p := by
  exact hp

def Foo.«x y» : Nat := 0

def «def» : Nat := 1

theorem «1st» : True := trivial

def «with.dot» : Nat := 2
