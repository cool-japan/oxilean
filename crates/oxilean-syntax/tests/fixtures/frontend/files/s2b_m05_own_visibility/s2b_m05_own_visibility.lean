module
public import Lean
open Lean Parser
syntax jabo := num
syntax "pq1" jabo : term
def b1 := pq1 1
def myp : Parser := Term.num
syntax "pq2" myp : term
def b2 := pq2 2
public syntax jabp := num
syntax "pq3" jabp : term
def b3 := pq3 3
public def mypp : Parser := Term.num
syntax "pq4" mypp : term
def b4 := pq4 4
public meta def mypm : Parser := Term.num
syntax "pq18" mypm : term
def b18 := pq18 18
private syntax jabq := num
syntax "pq5" jabq : term
def b5 := pq5 5
local syntax "pq6" jabo : term
def b6 := pq6 6
public section
syntax jabr := num
syntax "pq7" jabr : term
def b7 := pq7 7
meta def mypr : Parser := Term.num
syntax "pq8" mypr : term
def b8 := pq8 8
private syntax jabs := num
syntax "pq9" jabs : term
def b9 := pq9 9
namespace Inner
syntax jabt := num
end Inner
section
syntax jabu := num
end
syntax "pq10" Inner.jabt : term
syntax "pq11" jabu : term
def b10 := pq10 10
def b11 := pq11 11
end
syntax jabv := num
syntax "pq12" jabv : term
def b12 := pq12 12
@[expose] public section
syntax jabw := num
end
syntax "pq13" jabw : term
def b13 := pq13 13
syntax (name := nloc) "pq14" : term
syntax "pq15" nloc : term
def b15 := pq15 pq14
local syntax (name := nloc2) "pq16" : term
syntax "pq17" nloc2 : term
def b17 := pq17 pq16
meta def mypn : Parser := Term.num
syntax "pq19" mypn : term
def b19 := pq19 19
