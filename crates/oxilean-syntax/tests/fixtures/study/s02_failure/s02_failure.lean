set_option doc.verso true
/-- unterminated *bold -/ def f1 := 1
/-- a {role -/ def f2 := 1
/-- tab	inside -/ def f3 := 1
/-- ok -/ def f4 := 1
/-- [link](x -/ def f5 := 1
/-- x `code -/ def f6 := 1
set_option doc.verso false
set_option doc.verso true in
section
/-- s1 -/ def f7 := 1
end
/-- s2 -/ def f8 := 1
set_option doc.verso true
/--
* a
 * b
-/ def f9 := 1
/-!   lead
  trail   

-/
/-- -/ def f10 := 1
/---/ def f11 := 1
