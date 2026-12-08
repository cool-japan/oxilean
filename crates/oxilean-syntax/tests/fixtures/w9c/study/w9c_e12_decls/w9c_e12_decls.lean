/-!
# Module doc
with lines
-/
namespace A
namespace B.C
/-- A doc comment. -/
def f (n : Nat) : Nat := g n + 1
where
  g (k : Nat) : Nat := k * 2
  h := 3
end B.C
section S
variable {α : Type} [Inhabited α]
/-- doc
  over lines -/
@[simp, inline] def dflt : α := default
private def hidden := 1
protected def prot := 2
noncomputable def nc : Nat := Classical.choice ⟨1⟩
partial def loop (n : Nat) : Nat := loop n
unsafe def uns := 1
@[reducible] def red := 3
end S
end A
mutual
  def ev : Nat → Bool
    | 0 => true
    | n + 1 => od n
  def od : Nat → Bool
    | 0 => false
    | n + 1 => ev n
end
def ack : Nat → Nat → Nat
  | 0, n => n + 1
  | m + 1, 0 => ack m 1
  | m + 1, n + 1 => ack m (ack (m + 1) n)
termination_by m n => (m, n)
def fact (n : Nat) : Nat := if h : n = 0 then 1 else n * fact (n - 1)
decreasing_by omega
inductive Tree (α : Type) where
  | leaf : Tree α
  | node (l : Tree α) (v : α) (r : Tree α) : Tree α
deriving Repr, BEq
inductive Color | red | green | blue
deriving DecidableEq
structure Pt (α : Type) extends Inhabited α where
  mk' ::
  x : α
  y : α := x
  deriving Repr
class Foo (α : Type) where
  foo : α → Nat
  bar : Nat := 0
instance : Foo Nat where
  foo n := n
instance (priority := low) instFooBool : Foo Bool := ⟨fun _ => 0, 1⟩
attribute [simp] A.red
attribute [-simp] A.red
attribute [local simp] Nat.add_comm in
theorem tt : True := trivial
set_option maxHeartbeats 1000 in
def withOpt := 1
open Nat in
def useSucc := succ 1
open Nat (succ zero) in
def useSucc2 := succ zero
open Nat hiding add in
def h1 := 1
open Nat renaming succ → sc in
def h2 := sc 0
universe u v
variable (β : Sort u)
@[inherit_doc A.f] def f2 := A.B.C.f
theorem th {p : Prop} (h : p) : p := h
abbrev MyNat := Nat
opaque op : Nat
axiom ax : 1 = 1
example : MyNat := (3 : Nat)
deriving instance Repr for Color
#check Color.red
#eval 1 + 1
#print axioms th
#reduce 2 + 2
set_option pp.all true
namespace X
export Nat (succ)
end X
section
end
initialize pure ()
