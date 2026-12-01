set_option doc.verso true
/-!  # Header on the opener line
text -/
/--
: term

  body text

: term2

  body2
-/ def m01 := 1
/--
> quote
  continued
>
> * item in quote
-/ def m02 := 1
structure M03 where
  /-- field with `code that
      spans` lines and `more
  code` here -/
  x : Nat
  /--
  ```
  block in field
    deeper
  ```
  -/
  y : Nat
/--
* a
  * b
    * c
  * d
* e
-/ def m04 := 1
/--
- item

  para in item
-/ def m05 := 1
/--
:::outer
::::inner
x
::::
:::
-/ def m06 := 1
/--
::::outer
:::inner
x
:::
::::
-/ def m07 := 1
/--
text {r}`x` more
{blockcmd}
-/ def m08 := 1
/--
#
-/ def m09 := 1
/--
# Header
text right after
## Two
-/ def m10 := 1
/--
1.
2. b
-/ def m11 := 1
/--
*
-/ def m12 := 1
/-- *** -/ def m13 := 1
/--
```
code
```
para after
-/ def m14 := 1
/--
a

   b
-/ def m15 := 1
/-- **a
b** -/ def m16 := 1
/-- [a
b](c) -/ def m17 := 1
/--
see [^a]

[^a]: note *x*
  more
-/ def m18 := 1
/-- ``  a  `` -/ def m19 := 1
/--
  `x
y`
-/ def m20 := 1
