syntax "twin " num : term
syntax "twin " num : term
def ch01 := twin 1
syntax (name := tA) "dup " ident : term
syntax (name := tB) "dup " ident : term
def ch02 := dup x
syntax "lng " num : term
syntax "lng " num " more" : term
def ch03 := lng 1 more
def ch04 := lng 1
syntax (priority := high) "pri " num : term
syntax "pri " num : term
def ch05 := pri 3
syntax (priority := low) "pr2 " num : term
syntax (priority := low) "pr2 " num : term
def ch06 := pr2 3
syntax "kw_ab" : term
def kw_abc := 1
def ch07 := kw_abc
def ch08 := kw_ab
syntax "=|=" : term
syntax "=|==" : term
def ch09 := =|=
def ch10 := =|==
def ch11 := =|= =|==
syntax term " <:> " term : term
syntax term " <:" term : term
def ch12 := 1 <:> 2
def ch13 := 1 <: 2
def ch14 := 1 <:2
def ch15 := 1<:>2
syntax "both " term : term
syntax "both " num : term
def ch16 := both 1
def ch17 := both x
syntax "newtok%%" : term
def ch18 := newtok%%
def ch19 := Nat.succ (newtok%%)
syntax ident "@@" : term
def ch20 := x@@
syntax:max "⟪" term,* "⟫" : term
syntax:max "⟪" term "⟫" : term
def ch21 := ⟪1⟫
def ch22 := ⟪1, 2⟫
def ch23 := ⟪⟫
syntax num "°" : term
syntax num : term
def ch24 := 3°
