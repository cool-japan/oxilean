declare_syntax_cat w9a
declare_syntax_cat w9b (behavior := symbol)
declare_syntax_cat w9c (behavior := both)
/-- documented category -/
declare_syntax_cat w9d
syntax num : w9a
syntax ident : w9a
syntax w9a " ++ " w9a : w9a
syntax:max "(" w9a ")" : w9a
syntax "a!" w9a : term
def ca1 := a! 1 ++ x ++ (2)
syntax ident : w9b
syntax "kw" : w9b
syntax "b!" w9b : term
def cb1 := b! kw
def cb2 := b! other
syntax ident : w9c
syntax "kw" : w9c
syntax "c!" w9c : term
def cc1 := c! kw
def cc2 := c! other
syntax w9num := num
syntax w9pair := "(" w9num ", " w9num ")"
syntax "pair! " w9pair : term
def cp1 := pair! (1, 2)
syntax w9list := w9num,*
syntax "lst! " "[" w9list "]" : term
def cl1 := lst! [1, 2]
syntax:30 w9a:31 " >> " w9a:30 : w9a
def ca2 := a! 1 >> 2 >> 3
syntax:max w9a "?" : w9a
def ca3 := a! 1 ? ++ 2
syntax (name := w9dEnt) "d" num : w9d
syntax "d!" w9d : term
def cd1 := d! d 3
syntax w9e := (num <|> str) ppSpace
syntax "e!" w9e* : term
def ce1 := e! 1 "x" 2
syntax "n!" ident : w9a
syntax "nest! " w9a,+ : term
def cn1 := nest! n!x, 1, y
