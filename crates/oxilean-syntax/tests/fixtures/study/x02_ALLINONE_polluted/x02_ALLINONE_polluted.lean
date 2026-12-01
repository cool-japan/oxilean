set_option doc.verso true in namespace NsIn
/-- n1 -/ def n1 := 1
end NsIn
/-- n2 -/ def n2 := 1

set_option doc.verso true in section SecIn
/-- n3 -/ def n3 := 1
end SecIn
/-- n4 -/ def n4 := 1

set_option doc.verso true in section
/-- n5 -/ def n5 := 1
end
/-- n6 -/ def n6 := 1

set_option doc.verso true in
/-! m1 *b* -/

set_option doc.verso.module true in
/-! m2 *b* -/

set_option doc.verso "true" in
/-- n7 *b* -/ def n7 := 1

open Nat in set_option doc.verso true in
/-- n8 -/ def n8 := 1

set_option doc.verso true in set_option doc.verso false in
/-- n9 -/ def n9 := 1

namespace NA.NB
set_option doc.verso true
/-- n10 -/ def n10 := 1
end NB
/-- n11 -/ def n11 := 1
end NA

set_option doc.verso true
/-- info: 2 -/
#guard_msgs in #eval 2
/-- n12 -/ def n12 := 1
set_option doc.verso false
def n13 : Nat := set_option doc.verso true in
  let rec /-- inner *b* -/ g : Nat := 1
  g
/-- n14 -/ def n14 := 1

set_option doc.verso 1
/-- n15 -/ def n15 := 1

section
set_option doc.verso.module false
set_option doc.verso true
/-! m3 -/
/-- n16 -/ def n16 := 1
end
/-! m4 -/
/-- n17 -/ def n17 := 1

/-- a	 -/ def p1 := 1
/-- a  

 -/ def p2 := 1
/---/ def p3 := 1
/-- -/ def p4 := 1
/-- /- c -/ x -/ def p5 := 1
/-- -- l
  y -/ def p6 := 1
/--
  a

  b
-/ def p7 := 1
/-- a /- n -/ b-/ def p8 := 1

set_option doc.verso true in
mutual
/-- mu1 -/ def mu1 : Nat := 1
/-- mu2 -/ def mu2 : Nat := 2
end
/-- n18 -/ def n18 := 1

set_option doc.verso true in
structure St where
  /-- f *b* -/ f : Nat
/-- n19 -/ def n19 := 1
set_option doc.verso true in
inductive Ind where
  | /-- c *b* -/ c : Ind

