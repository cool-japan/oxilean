section Basics
variable {α : Type} (x : α)

theorem s_a : x = x := rfl

def broken : Nat → Nat
  | 0 => 0
  | _ => 1

theorem s_b : x = x := rfl
end Basics

namespace Outer
namespace Inner

theorem i1 (p : Prop) (hp : p) : p := hp

def oops (n : Nat) : Nat := match n with
  | 0 => 0
  | _ => 1

theorem i2 (p : Prop) (hp : p) : p := i1 p hp
end Inner

theorem o1 (p : Prop) (hp : p) : p := Inner.i1 p hp
end Outer

theorem top (p : Prop) (hp : p) : p := Outer.Inner.i2 p hp
