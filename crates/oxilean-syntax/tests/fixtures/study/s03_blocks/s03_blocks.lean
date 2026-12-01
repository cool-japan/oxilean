set_option doc.verso true
/-- # H1 -/ def b01 := 1
/-- ## H2 *b* `c`
para -/ def b02 := 1
/-- #nospace -/ def b03 := 1
/--
  # indented header
-/ def b04 := 1
/--
text
  # indented after text
-/ def b05 := 1
/--
* # in item
-/ def b06 := 1
/--
- a
- b
  continued
- c

  second para
+ other
-/ def b07 := 1
/--
1. one
2. two
-/ def b08 := 1
/--
3) three
4) four
-/ def b09 := 1
/--
: term
  body text
: term2
  body2
-/ def b10 := 1
/--
> quote
> more
-/ def b11 := 1
/--
```lean
def x := 1

  indented
```
-/ def b12 := 1
/--
``` name arg (k := v) +f
code
```
-/ def b13 := 1
/--
```
unterminated
-/ def b14 := 1
/--
:::note
inside
:::
-/ def b15 := 1
/--
{blockcmd}
-/ def b16 := 1
/--
{blockcmd x (y := 1)}
after
-/ def b17 := 1
/--
see [a][r]

[r]: http://example.com
-/ def b18 := 1
/--
note[^n]

[^n]: the footnote
-/ def b19 := 1
/--
%%%
x := 1
%%%
-/ def b20 := 1
/--
	tab start
-/ def b21 := 1
/--
* [x]: y
-/ def b22 := 1
/-- first line
second line
  third indented -/ def b23 := 1
structure B24 where
  /-- field doc
    continued -/
  x : Nat
  /--
    field doc 2
      deeper
  -/
  y : Nat
/--
* a

* b
-/ def b25 := 1
/--
1. a
   * nested
2. b
-/ def b26 := 1
/--
para
* list right after
-/ def b27 := 1
/--
````
```
inner fence
```
````
-/ def b28 := 1
/--
  indented para
  second
-/ def b29 := 1
/--
a

-/ def b30 := 1
/-!
# Module header
## Sub
text
-/
