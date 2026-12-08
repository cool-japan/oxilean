macro "mx1" : term => `(1)
def m1 := mx1
macro "mx2 " x:term : term => `($x + 1)
def m2 := mx2 3
macro "mx3 " xs:term,* : term => `([$xs,*])
def m3 := mx3 1, 2
macro (name := mx4) "mx4 " x:ident " := " v:term : command => `(def $x := $v)
mx4 genx := 5
def m4 := genx
macro:65 a:term:66 " ⊞ " b:term:65 : term => `($a + $b)
def m5 := 1 ⊞ 2 ⊞ 3
macro (priority := high) "mx6 " n:num : term => `($n)
def m6 := mx6 7
macro "mx7 " t:tactic : tactic => `(tactic| ($t))
example : True := by mx7 trivial
macro "mx8 " x:term:max ys:term:max* : term => `($x $ys*)
def m8 := mx8 Nat.add 1 2
macro "mx9" : command => `(def mx9gen := 9)
mx9
macro "mx10 " x:(num)? : term => `(0)
def m10 := mx10
def m10b := mx10 4
elab "el1" : term => return Lean.mkNatLit 1
def e1 := el1
elab "el2 " t:term : term => Lean.Elab.Term.elabTerm t none
def e2 := el2 2
elab (name := el3) "el3" : command => pure ()
el3
elab "el4" : tactic => pure ()
example : True := by el4; trivial
elab:max "el5 " x:num : term => return Lean.mkNatLit x.getNat
def e5 := el5 3
syntax "sx1 " term : term
macro_rules
  | `(sx1 $x) => `($x)
def s1 := sx1 1
syntax "sx2 " term : term
elab_rules : term
  | `(sx2 $x) => Lean.Elab.Term.elabTerm x none
def s2 := sx2 1
macro "mx11 " x:ident "," y:ident : term => `(($x, $y))
def m11 (a b : Nat) := mx11 a, b
macro "mx12 " "{" xs:term;* "}" : term => `(0)
def m12 := mx12 { 1; 2 }
macro "mx13 " xs:ident+ : term => `(0)
def m13 := mx13 a b c
local macro "mx14" : term => `(14)
def m14 := mx14
scoped macro "mx15" : term => `(15)
macro "mx16 " &"only" x:term : term => `($x)
def m16 := mx16 only 1
macro "mx17 " x:term:max "|" : term => `($x)
def m17 := mx17 1 |
elab "el6 " "(" x:term ")" : term => Lean.Elab.Term.elabTerm x none
def e6 := el6 (6)
macro_rules | `(mx1) => `(2)
def m18 := mx1
