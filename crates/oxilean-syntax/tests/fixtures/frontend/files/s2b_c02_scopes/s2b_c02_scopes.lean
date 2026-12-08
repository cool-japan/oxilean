section
local notation "lnA" => 1
def b1 := lnA
end
def b2 := lnA
namespace W
section
local syntax "lsyn" : term
def b3 := lsyn
end
def b4 := lsyn
end W
section Sec
def c1 := (
def c2 := 1
end Sec
def c3 := 2
namespace V
end V
open V in
with_weak_namespace X
def d1 := 1
def d2 := 2
syntax "y21b" : command
y21b
def d3 := 3
