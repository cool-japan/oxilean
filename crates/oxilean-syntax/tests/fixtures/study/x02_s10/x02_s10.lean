set_option doc.verso true
/-- info: 2 -/
#guard_msgs in #eval 2
/-- n12 -/ def n12 := 1
set_option doc.verso false
def n13 : Nat := set_option doc.verso true in
  let rec /-- inner *b* -/ g : Nat := 1
  g
/-- n14 -/ def n14 := 1

