syntax "o01[" term,* "]" : term
def o01u := o01[1, 2, 3]
syntax "o02[" term,+ "]" : term
def o02u := o02[1]
syntax "o03[" term,*,? "]" : term
def o03u := o03[1, 2,]
syntax "o04[" term,+,? "]" : term
def o04u := o04[1, 2]
syntax "o05 " num* : term
def o05u := o05 1 2 3
syntax "o06 " num+ : term
def o06u := o06 1
syntax "o07 " (num)? "!" : term
def o07u := o07 !
syntax "o08 " (num <|> ident) : term
def o08u := o08 x
syntax "o09 " !"no" ident : term
def o09u := o09 yes
syntax "o10 " &"soft" num : term
def o10u := o10 soft 1
def soft := 3
syntax "o11 " colGt num : term
def o11u := o11
  1
syntax "o12 " colGe num : term
def o12u := o12 1
syntax "o13 " ppSpace num ppLine ppIndent(num) ppGroup(num) ppDedent(num) ppHardSpace ppAllowUngrouped : term
def o13u := o13 1 2 3 4
syntax "o14 " withPosition(num colGt num) : term
def o14u := o14 1 2
syntax "o15 " atomic(num " ⇒") num : term
def o15u := o15 1 ⇒ 2
syntax "o16 " lookahead(num) num : term
def o16u := o16 5
syntax "o17 " notFollowedBy("x") ident : term
def o17u := o17 y
syntax "o18 " (name := o18p) num : term
syntax (name := o19) "o19 " x:num y:num : term
def o19u := o19 1 2
syntax (name := o20) (priority := high) "o20 " num : term
def o20u := o20 1
syntax:75 (name := o21) "o21 " term:75 : term
def o21u := o21 1
syntax "o22 " sepBy(num, ";") : term
def o22u := o22 1; 2; 3
syntax "o23 " sepBy1(num, " | ") : term
def o23u := o23 1 | 2
syntax "o24 " sepBy(num, ";", "; ", allowTrailingSep) : term
def o24u := o24 1; 2;
syntax "o25 " many(num) : term
def o25u := o25 4 5
syntax "o26 " many1Indent(num) : term
def o26u := o26 1
  2
syntax "o27 " optional(num) "." : term
def o27u := o27 .
syntax "o28 " ("a" <|> "b" <|> "c") : term
def o28u := o28 c
syntax "o29 " (num ",")* : term
def o29u := o29 1, 2,
syntax "o30 " str : term
def o30u := o30 "s"
syntax "o31 " char : term
def o31u := o31 'c'
syntax "o32 " scientific : term
def o32u := o32 1.5
syntax "o33 " name : term
def o33u := o33 `a
syntax "o34 " hygieneInfo num : term
def o34u := o34 1
syntax "o35 " checkColGt num : term
def o35u := o35 1
syntax "o36 " colEq num : term
def o36u := o36 1
syntax "o37 " lineEq num : term
def o37u := o37 1
syntax "o38 " ws num : term
def o38u := o38 1
syntax "o39" noWs num : term
def o39u := o39 1
syntax "o40 " group(num num) : term
def o40u := o40 1 2
syntax "o41 " interpolatedStr(term) : term
syntax "o42 " ident:max : term
def o42u := o42 x
syntax "o43 " term:max term:arg : term
def o43u := o43 1 2
syntax "o44 " (&"opt1" <|> &"opt2")? num : term
def o44u := o44 opt2 3
syntax "o45 " withoutPosition(num) : term
def o45u := o45 1
syntax "o46 " rawIdent : term
def o46u := o46 fun
syntax "o47 " numLit : term
syntax "o48 " (num <|> str)+ : term
def o48u := o48 1 "a" 2
syntax "o49 " "(" num ")" : term
def o49u := o49 (1)
syntax "o50 " unicode(" → ", " -> ") num : term
def o50u := o50 -> 1
