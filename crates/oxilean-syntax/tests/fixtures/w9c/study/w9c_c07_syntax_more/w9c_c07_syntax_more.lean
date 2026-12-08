namespace W
syntax (name := kindA) "ka " num : term
syntax "kb " num : term
end W
syntax:max "y1 " term:max : term
syntax:lead "y2 " term:lead : term
syntax:arg "y3 " term:arg : term
syntax:min "y4 " term:min : term
syntax:(max+1) "y5 " num : term
syntax:(arg-1) "y6 " num : term
syntax "y7 " term:(max+1) : term
syntax:10 term:11 " y8 " term:10 : term
syntax:10 term:10 " y9 " term:11 : term
syntax (priority := 2000) "y10" : term
syntax (priority := default + 1) "y11" : term
syntax (priority := mid) "y12" : term
syntax (name := y13) (priority := low) "y13" : term
syntax:prec "y14" : term
syntax "y15 " (" a" <|> " b")* : term
syntax "y16 " (num (", " num)*)? : term
syntax "y17 " ((ident ":" num),*) : term
syntax "y18 " (atomic(ident ":") num)? : term
syntax "y19 " "(" ident (" : " term)? ")" : term
syntax "y20" term : tactic
syntax "y21" : command
syntax "y22 " tactic : term
syntax "y23 " doSeq : term
syntax "y24 " Lean.Parser.Term.structInstField : term
syntax "y25 " (priority) : term
syntax "y26 " prec : term
syntax "y27 " level : term
syntax "y28 " attr : term
syntax "y29 " binderIdent : term
syntax "y30 " (ident <|> hole) : term
syntax "y31 " Lean.binderIdent : term
syntax "y32 " (" !" num)* : term
syntax "y33 " "@" ident : term
syntax "y34 " term:max " ↦ " term : term
def z1 := W.ka 1
def z2 := ka 1
def z3 := y1 1
def z4 := y2 1 + 2
def z5 := y3 1
def z6 := y4 1 + 2
def z7 := y5 1
def z8 := y6 1
def z9 := y7 1
def z10 := 1 y8 2 y8 3
def z11 := 1 y9 2 y9 3
def z12 := y10
def z13 := y11
def z14 := y12
def z15 := y13
def z16 := y15 a b a
def z17 := y16 1, 2, 3
def z18 := y17 a : 1, b : 2
def z19 := y18 a : 1
def z20 := y19 (x : Nat)
example : True := by y20 1
y21
def z21 := y22 rfl
def z22 := y23 pure 1
def z23 := y24 x := 1
def z24 := y25 high
def z25 := y26 max
def z26 := y27 u
def z27 := y28 simp
def z28 := y29 _
def z29 := y30 _
def z30 := y32 !1 !2
def z31 := y33 @x
def z32 := y34 a ↦ b
