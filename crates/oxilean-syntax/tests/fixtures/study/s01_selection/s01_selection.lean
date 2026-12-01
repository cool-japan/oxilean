/-- d1 *b* -/ def a1 := 1
/-! m1 *x* -/
set_option doc.verso true in
/-- d2 *b* -/ def a2 := 1
/-- d3 *b* -/ def a3 := 1
section
set_option doc.verso true
/-- d4 *b* -/ def a4 := 1
/-! m2 -/
set_option doc.verso.module false
/-! m3 -/
end
/-- d5 *b* -/ def a5 := 1
/-! m4 -/
namespace N
set_option doc.verso true
/-- d6 -/ def a6 := 1
end N
/-- d7 -/ def a7 := 1
namespace A.B
set_option doc.verso true
/-- d8 -/ def a8 := 1
end B
/-- d9 -/ def a9 := 1
end A
section S1.S2
set_option doc.verso true
end S2
/-- d10 -/ def a10 := 1
end S1
set_option doc.verso true
/-- d11 -/ structure St where
  /-- f1 -/ x : Nat
/-- d12 -/ inductive I where
  /-- c1 -/ | c : I
set_option doc.verso false in
/-- d13 -/ def a13 := 1
def a14 := set_option doc.verso false in (let rec /-- d14 -/ f := 1; f)
def a15 := (let rec /-- d15 -/ g := 1; g)
set_option doc.verso.module true
set_option doc.verso false
/-! m5 -/
/-- d16 -/ def a16 := 1
set_option doc.verso.module false in
/-! m6 -/
set_option doc.verso 1 in
/-- d17 -/ def a17 := 1
set_option doc.verso true
mutual
/-- d18 -/ def a18 : Nat := 1
end
/-- d19 -/ def a19 := 1
