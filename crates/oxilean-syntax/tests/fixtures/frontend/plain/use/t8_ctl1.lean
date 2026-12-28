import Lean
notation "zzend" => 0
section Part0
macro "my_attr" : attr => `(attr| inline)
macro "my_red" : attr => `(attr| reducible)
syntax "my_ext" : attr
macro_rules | `(attr| my_ext) => `(attr| ext)
theorem bar (h : Nat → True) : ∀ n : Nat, True := fun n => by
  first
  | exact h n
  | trivial
mutual
@[simp] def ev : Nat → Bool | 0 => true | n+1 => od n
@[simp] def od : Nat → Bool | 0 => false | n+1 => ev n
end
def outer (n : Nat) : Nat := go n where
  @[simp] go : Nat → Nat | 0 => 0 | n+1 => go n
macro "grab " h:ident : tactic => `(tactic| (intro $h:ident; exact $h))
example : True → True := by grab h
end Part0
section Part1
universe u v
section
variable {α : Type u} [Add α]
end
class Mag (α : Type u) where
  op : α → α → α
@[inherit_doc] infixl:70 " ◇ " => Mag.op
@[simp] theorem mag_id {α : Type u} [Mag α] (a b : α) : (a ◇ b) = a ◇ b := rfl
@[elab_as_elim] theorem my_rec {p : Nat → Prop} (n : Nat) (h0 : p 0) (hs : ∀ n, p n → p (n+1)) : p n := Nat.rec h0 hs n
@[congr] theorem my_congr {a b : Nat} (h : a = b) : a + 1 = b + 1 := by rw [h]
@[refl] theorem zzr (a : Nat) : a = a := rfl
@[symm] theorem zzs {a b : Nat} (h : a = b) : b = a := h.symm
@[coe] def zzc (n : Nat) : Int := n
instance zzi : Mag Nat := ⟨Nat.add⟩
@[specialize] def zzsp (f : Nat → Nat) (n : Nat) : Nat := f n
@[never_extract, noinline] def zzne (n : Nat) : Nat := n
binder_predicate x " ≻ " y:term => `($x > $y)
example : ∀ x ≻ 0, x = x := fun x _ => rfl
end Part1
section Part2
namespace Foo
@[ext] structure Pt where
  x : Nat
  y : Nat
  deriving Repr
@[simp] theorem Pt.x_mk (a b : Nat) : (Pt.mk a b).x = a := rfl
@[inline, simp] def Pt.swap (p : Pt) : Pt := ⟨p.y, p.x⟩
@[reducible] def Pt.sum (p : Pt) : Nat := p.x + p.y
attribute [local simp] Pt.swap
@[simp, grind =] theorem Pt.swap_swap (p : Pt) : p.swap.swap = p := rfl
instance : Inhabited Pt := ⟨⟨0, 0⟩⟩
@[deprecated Pt.sum (since := "2026-01-01")] def Pt.total (p : Pt) : Nat := p.sum
attribute [-simp] Pt.x_mk
end Foo
end Part2
example (zzend : Nat) : Nat := zzend
