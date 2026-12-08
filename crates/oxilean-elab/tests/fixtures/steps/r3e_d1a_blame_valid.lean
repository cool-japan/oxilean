theorem g1 (n : Nat) (h : Nat.succ n = Nat.zero) : False := Nat.noConfusion h

theorem g2 (a b : Nat) : (Nat.succ a = Nat.succ b) = (a = b) := Nat.succ.injEq a b

theorem g3 (p q : Prop) (h : p ∧ q) : q := And.casesOn h (fun _ hq => hq)

theorem g4 (p q r : Prop) (h : p ∨ q) (f : p → r) (g : q → r) : r := Or.casesOn h f g

open Nat in
theorem o1 (n : Nat) : succ n = succ n := rfl

open Or in
theorem o2 (p q : Prop) (hq : q) : p ∨ q := inr hq

open And in
theorem o3 (p q : Prop) (hp : p) (hq : q) : p ∧ q := intro hp hq

open Classical in
theorem o4 (p : Prop) (h : ¬¬p) : p := byContradiction h

namespace Nat

theorem acc_succ (n : Nat) : succ n = succ n := rfl

end Nat

unsafe def spinUnsafe (n : Nat) : Nat := spinUnsafe n

partial def climb (n : Nat) : Nat := climb (Nat.succ n)

inductive Light : Type where
  | on : Light
  | off : Light

theorem light_on : Light.on = Light.on := rfl

def Light.same (l : Light) : Light := l

theorem light_same (l : Light) : l.same = l := rfl

structure Pair2 where
  a : Nat
  b : Nat

def p0 : Pair2 := ⟨Nat.zero, Nat.zero⟩

theorem p0_a : p0.a = Nat.zero := rfl

theorem p0_1 : p0.1 = Nat.zero := rfl

theorem p0_fn : Pair2.b p0 = Nat.zero := rfl

class Marked (α : Type) where
  mark : α

instance natMarked : Marked Nat := ⟨Nat.zero⟩

instance : Marked Prop := ⟨True⟩

universe v

def constV {α : Sort v} (a : α) (_b : α) : α := a

def idW.{w} {α : Sort w} (a : α) : α := a

theorem constV_eq {α : Sort v} (a b : α) : constV a b = a := rfl

theorem k1 (f g : Nat → Nat) (h : f = g) (a : Nat) : f a = g a := congrFun h a

theorem k2 (p q : Prop) (h : p = q) (hp : p) : q := Eq.mp h hp

theorem k3 (a b : Nat) (P : Nat → Prop) (h : a = b) (ha : P a) : P b := Eq.subst h ha

theorem k4 (a b c : Nat) (h1 : a = b) (h2 : b = c) : a = c := h1.trans h2

theorem k5 (p q : Prop) (h : p ↔ q) (hq : q) : p := h.2 hq

theorem k6 (f : Nat → Nat) (a b : Nat) (h : a = b) : f (f a) = f (f b) := congrArg f (congrArg f h)

theorem k7 (a : Nat) : (fun x : Nat => x) a = a := rfl

theorem n1 (p q : Prop) (hnq : ¬q) (hpq : p → q) : ¬p := fun hp => hnq (hpq hp)

theorem n2 (a b : Nat) (h : a ≠ b) : ¬(a = b) := h

theorem n3 (a b : Nat) (h : ¬(a = b)) : a ≠ b := h

theorem n4 (p : Prop) (h : ¬¬¬p) : ¬p := fun hp => h (fun hnp => hnp hp)

theorem n5 (a b : Nat) (h : a ≠ b) (e : a = b) : False := h e

theorem n6 (a b : Nat) (h : a ≠ b) : b ≠ a := fun e => h e.symm

theorem still_checked (p q : Prop) (hp : p) (hq : q) : q ∧ p := ⟨hq, hp⟩
