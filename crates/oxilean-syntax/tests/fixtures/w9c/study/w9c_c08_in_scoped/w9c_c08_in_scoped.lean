syntax "pfx1" : term in
def a := 1
macro_rules | `(pfx1) => `(1)
def a2 := pfx1
notation "pfx2" => 2 in
def b := pfx2
def b2 := pfx2
local syntax "pfx3" : term in
def c := 1
def c2 := pfx3
macro "pfx4" : term => `(4) in
def d := pfx4
def d2 := pfx4
declare_syntax_cat pcat in
def e := 1
syntax "pc" : pcat
infixl:65 " +p5+ " => Nat.add in
def f := 1 +p5+ 2
def f2 := 1 +p5+ 2
syntax "pfx6" : term in
syntax "pfx7" : term in
def g := 1
macro_rules | `(pfx6) => `(6)
macro_rules | `(pfx7) => `(7)
def g2 := pfx6 + pfx7
open Nat in
syntax "pfx8" : term
def h := 1
scoped syntax "r1" : term
def r1u := 1
scoped notation "r2" => 1
def r2u := 1
scoped infixl:65 " +r3+ " => Nat.add
def r3u := 1
section S
scoped syntax "r4" : term
end S
namespace N1
scoped syntax "r5" : term
end N1
local syntax "r6" : term
macro_rules | `(r6) => `(6)
def r6u := r6
section T
local notation "r7" => 7
def r7u := r7
end T
def r7v := r7
namespace N2
section
scoped notation "r8" => 8
def r8u := r8
end
def r8v := r8
end N2
def r8w := r8
