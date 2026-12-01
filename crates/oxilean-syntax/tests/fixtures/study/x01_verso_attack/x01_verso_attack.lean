set_option doc.verso true

/-- `a -/ def a01 := 1

/-- a /- inner -/ b -/ def a02 := 1

/-- /- c -/ x -/ def a03 := 1

/-- -- line
 y -/ def a04 := 1

/--
    a
    `code
    span`
  -/ def a05 := 1

/-- *-/ def a06 := 1

/-- # h-/ def a07 := 1

/-- a\-/ def a08 := 1

/-- snake_case_name and x_1 -/ def a09 := 1

/-- a * b * c -/ def a10 := 1

/-- __a__ -/ def a11 := 1

/-- _a_b_ -/ def a12 := 1

/-- `a	b` -/ def a13 := 1

/--
```
x	y
```
-/ def a14 := 1

/-- a b and
 c -/ def a15 := 1

/-- 𝔸 `x` -/ def a16 := 1

/--
# 𝔸 head
-/ def a17 := 1

/--
* a
  * b
    * c
      * d
        * e
          * f
-/ def a18 := 1

/--
> > > x
-/ def a19 := 1

/--
1) a
2) b
-/ def a20 := 1

/--
10. a
11. b
-/ def a21 := 1

/--
{x}
-/ def a22 := 1

/-- {x}[a] -/ def a23 := 1

/-- {x} y -/ def a24 := 1

/-- {r (k := v)}[x] -/ def a25 := 1

/-- {r k := v}[x] -/ def a26 := 1

/-- {r "a\"b"}[x] -/ def a27 := 1

/-- {r 0x10}[x] -/ def a28 := 1

/-- {r 1.5}[x] -/ def a29 := 1

/--
%%%
%%%
-/ def a30 := 1

/-- ab -/ def a31 := 1

/-- ***x*** -/ def a32 := 1

/-- **a *b* c** -/ def a33 := 1

/-- *a _b_ c* -/ def a34 := 1

/-- _ a_ -/ def a35 := 1

/-- [a](b) and [c][r]

[r]: http://x
-/ def a36 := 1

/-- ![img](u) x[^1]

[^1]: note
-/ def a37 := 1

/-- [a [b] c](u) -/ def a38 := 1

/-- [a](u(x)) -/ def a39 := 1

/--
:::name
body
:::
-/ def a40 := 1

/--
::::outer
:::inner
x
:::
::::
-/ def a41 := 1

/--
: term

  body
-/ def a42 := 1

/--
###### h6

####### h7
-/ def a43 := 1

/--
* # h in item
-/ def a44 := 1

/--
```lean +x -y "s" 3
code
```
-/ def a45 := 1

/--
````
```
inner
```
````
-/ def a46 := 1

/--
```
never closed
-/ def a47 := 1

/---/ def a48 := 1

/--
-/ def a49 := 1

/--
   
   
-/ def a50 := 1

/-- a  
b
-/ def a51 := 1

/-- para
+ item
-/ def a52 := 1

/--
# H
- item
-/ def a53 := 1

/-- 1.5 is a number -/ def a54 := 1

/--
*bold* start
-/ def a55 := 1

/--
-
  cont
-/ def a56 := 1

/-- `` a ` b `` -/ def a57 := 1

/--
  x `a
b` y
  -/ def a58 := 1

/-- $`x` and $$`y` -/ def a59 := 1

/-- a \ -/ def a60 := 1

/-- \*not bold\* -/ def a61 := 1

/-- a <b> c > d # e -/ def a62 := 1

/--
* a
  ```
  code
  ```
* b
-/ def a63 := 1

/--
0. a
-/ def a64 := 1

/-- {a}{b}[c] -/ def a65 := 1

/-- {r}*x* -/ def a66 := 1

/-- a ] b -/ def a67 := 1

/-- a [ b -/ def a68 := 1

/-- [a](ht
tp) -/ def a69 := 1

/-- {α.β}[x] {«a b»}[y] -/ def a70 := 1

/-- _a
b_ -/ def a71 := 1

/-- 3)x -/ def a72 := 1

/--
	tabbed
-/ def a73 := 1

/-- # h #
-/ def a74 := 1

/--
> ```
> x
> ```
-/ def a75 := 1

/--
> * a
>   b
-/ def a76 := 1

/-- a   -/ def a77 := 1

/--
- a


- b
-/ def a78 := 1

/-- _a*b*c_ -/ def a79 := 1

/-- `a`b`c` -/ def a80 := 1

/--
:::name
body
-/ def a81 := 1

/-- x

  ## indented h
-/ def a82 := 1

/--
  ## indented first
  text
-/ def a83 := 1

/--
*
-/ def a84 := 1

/-- x `` -/ def a85 := 1

/-- {r +a -b c}[x] -/ def a86 := 1

/-- {r (k := "s")}[x] -/ def a87 := 1

/-- {r x.y}[z] -/ def a88 := 1

/-! # T

text -/

def m01 := 1

/-!
* list -/

def m02 := 1

