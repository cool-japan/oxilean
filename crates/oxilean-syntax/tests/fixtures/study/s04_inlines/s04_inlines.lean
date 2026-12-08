set_option doc.verso true
/-- _emph_ and __double__ -/ def i01 := 1
/-- **bold** and *one* and ***three*** -/ def i02 := 1
/-- **outer *inner* outer** -/ def i03 := 1
/-- `code` and ``a`b`` and `` `x` `` -/ def i04 := 1
/-- ` a ` and `  ` -/ def i05 := 1
/-- multi `line
  code` end -/ def i06 := 1
/--
start `code over
    two lines` end
-/ def i07 := 1
/-- unterminated `code -/ def i08 := 1
/-- $`x^2` and $$`\sum` -/ def i09 := 1
/-- [link](http://x.y) and [ref link][r] -/ def i10 := 1
/-- ![alt text](img.png) -/ def i11 := 1
/-- foot[^1] -/ def i12 := 1
/-- {name}`x` and {name arg}[content *b*] -/ def i13 := 1
/-- {name +flag -off (k := v) k2 := "s" 3 i}`x` -/ def i14 := 1
/-- {unclosed -/ def i15 := 1
/-- esc \* \_ \[ \] \{ \} \` \\ done -/ def i16 := 1
/-- a ! b $5 $ x !x -/ def i17 := 1
/-- a ] b -/ def i18 := 1
/-- a { b -/ def i19 := 1
/-- _ a_ -/ def i20 := 1
/-- *a * -/ def i21 := 1
/-- [a [b](c)](d) -/ def i22 := 1
/-- [a](b
c) -/ def i23 := 1
/--
line one
line two
-/ def i24 := 1
/-- trailing spaces
next -/ def i25 := 1
/-- ` `` ` -/ def i26 := 1
/-- ``x``` -/ def i27 := 1
/-- {role}x -/ def i28 := 1
/-- {r}_e_ {r}*b* {r}[x] -/ def i29 := 1
/-- *_mixed_* _*m*_ -/ def i30 := 1
/-- $x$ -/ def i31 := 1
/-- a\
b -/ def i32 := 1
/-- `a` `b` -/ def i33 := 1
/-- text with « and » and 'q' "dq" -/ def i34 := 1
