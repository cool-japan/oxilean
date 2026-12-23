declare_syntax_cat barcat

syntax ident : barcat

#check `(barcat| x)

def foocat.quot : Nat := 1

declare_syntax_cat foocat

syntax ident : foocat

syntax "#foocat " foocat : command

#foocat x

#check `(foocat| x)

#check Lean.Parser.Category.foocat
