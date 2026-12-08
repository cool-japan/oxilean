namespace NS1
scoped syntax "sc1!" : term
scoped notation "sc2!" => 2
scoped infixl:65 " +sc " => Nat.add
scoped macro "sc3!" : term => `(3)
local syntax "lo1!" : term
macro_rules | `(sc1!) => `(1)
macro_rules | `(lo1!) => `(1)
def u1 := sc1!
def u2 := sc2! +sc 1
def u3 := lo1!
end NS1
def v1 := sc1!
open NS1 in
def v2 := sc1! + sc3!
open NS1 in def v3 := 1 +sc 2
def v4 := sc2!
open NS1
def v5 := sc1! +sc sc2!
section Sec
local notation "lo2!" => 22
def w1 := lo2!
syntax "global!" : term
end Sec
def w2 := lo2!
macro_rules | `(global!) => `(0)
def w3 := global!
namespace NS2
scoped[NS3] syntax "sc4!" : term
end NS2
def w4 := sc4!
open NS3 in
def w5 := sc4!
set_option hygiene false in
notation "hyg!" => x
local syntax "in1!" : term
syntax "in2!" : term in
def w6 := 1
namespace NS4
scoped syntax (name := sc5) "sc5!" : term
scoped syntax:max term:max "‼" : term
end NS4
open NS4 in
example := sc5!
open NS4 in
example := 1 ‼
example := 1 ‼
section
open NS4
example := (1 ‼)‼
end
example := sc5!
namespace NS5.Inner
scoped notation "deep!" => 5
end NS5.Inner
open NS5.Inner in
def w7 := deep!
open NS5 in
def w8 := deep!
