-- `instance … where` fields (round 3, S2-02, Lean's `whereStructInst`): binders, a type,
-- alternatives, `;` between fields on a line; a later field starts a line in the column of the
-- first one, so one written left of it is a new command (Lean's error).
class Size (α : Type) where
  size : α → Nat
  name : String

instance : Size Nat where
  size n := n
  name := "nat"

instance instSizeBool : Size Bool where
  size
    | true => 1
    | false => 0
  name := "bool"

instance instSizeUnit : Size Unit where
  size (_ : Unit) : Nat := 0
  name := "unit"

instance instSizeString : Size String where size s := s.length; name := "string"

class Two (α : Type) where
  op : α → α → α
  one : α

def f (x : Nat) : Nat → Nat := fun y => y + x

instance : Two Nat where op := f 1
  one := 0

theorem where_after (p : Prop) (hp : p) : p := hp
