macro "mk_def " x:ident " := " v:term : command => `(def $x := $v)
mk_def a1 := 1
def a1b := a1
macro "mk_tok" : command => `(syntax "tokA" : term)
mk_tok
def a2 := tokA
macro "two_defs " x:ident y:ident : command => `(def $x := 1
def $y := 2)
two_defs b1 b2
macro "in_ns " n:ident : command => `(namespace $n
scoped syntax "nsTok" : term
end $n)
in_ns NS1
def a3 := nsTok
open NS1 in
def a4 := nsTok
macro "loc_notation" : command => `(local notation "locN" => 5)
section
loc_notation
def a5 := locN
end
def a6 := locN
macro "op " xs:ident* : command => `(open $xs* in def a7 := nsTok)
op NS1
macro "self_ns" : command => `(namespace Hyg
def hx := 1
end Hyg)
self_ns
open Hyg in
def a8 := 1
macro "nested" : command => `(mk_def a9 := 9)
nested
def a10 := a9
macro "computed " x:ident : command => `(def $(Lean.mkIdent (x.getId ++ `z)) := 1)
computed c
def a11 := tokA
