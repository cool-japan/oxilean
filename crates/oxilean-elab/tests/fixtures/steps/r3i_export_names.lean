-- Names Lean resolves through the `export` aliases of its library (round 4, S2-01): never
-- "unknown"; and names it does not resolve (`inl` without `open Or`), never accepted.

theorem e1 : True := (fun _ => trivial) (max 1 2)

theorem e5 (x : Nat) : some x = some x := rfl

namespace Foo

theorem m1 : True := (fun _ => trivial) (min 1 2)

end Foo

def dt : Decidable True := isTrue trivial

theorem t_true : true = Bool.true := rfl

theorem inl_bad (p q : Prop) (hp : p) : p ∨ q := inl hp

open Or in
theorem inl_open (p q : Prop) (hp : p) : p ∨ q := inl hp

open Or (inr) in
theorem inl_explicit (p q : Prop) (hp : p) : p ∨ q := inl hp

open Or hiding inl in
theorem inl_hidden (p q : Prop) (hp : p) : p ∨ q := inl hp

open Or renaming inl → left' in
theorem inl_renamed (p q : Prop) (hp : p) : p ∨ q := left' hp

theorem succ_body (n : Nat) : Nat.succ n = Nat.succ n := (fun _ => rfl) (succ n)

theorem add_protected (n : Nat) : n = n := (fun _ => rfl) (Nat.add n n)

open Nat in
theorem add_open_protected (n : Nat) : n = n := (fun _ => rfl) (add n n)

theorem ab1 (h : foo = foo) : True := trivial

theorem ab5 (h : Foo.bar = Foo.bar) : True := trivial

example : True := (fun _ => trivial) (default : Nat)

example : True := (fun _ => trivial) (toString 5)
