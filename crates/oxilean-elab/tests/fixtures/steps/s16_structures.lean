-- Structures, inductive types, instances, namespaces and sections: an outline with more than theorems.

structure Point where
  x : Nat
  y : Nat
  deriving Repr

namespace Point

def add (p q : Point) : Point :=
  ⟨p.x + q.x, p.y + q.y⟩

def origin : Point := { x := 0, y := 0 }

theorem add_origin (p : Point) : p.add origin = p := by
  cases p
  simp [add, origin]

end Point

inductive Color where
  | red
  | green
  | blue
  deriving DecidableEq, Repr

def Color.next : Color → Color
  | .red => .green
  | .green => .blue
  | .blue => .red

instance : Inhabited Point := ⟨Point.origin⟩

abbrev Grid := List (List Color)

theorem next_next_next (c : Color) : c.next.next.next = c := by
  cases c <;> rfl

section Helpers
variable (n : Nat)

def double : Nat := n + n

theorem double_eq : double n = 2 * n := by
  unfold double
  omega

end Helpers
