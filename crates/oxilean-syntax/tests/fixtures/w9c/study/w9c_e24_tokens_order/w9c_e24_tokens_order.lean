def before1 := lateTok
syntax "lateTok" : term
macro_rules | `(lateTok) => `(0)
def after1 := lateTok
def before2 := 1 ⋄⋄ 2
infixl:65 " ⋄⋄ " => Nat.add
def after2 := 1 ⋄⋄ 2
def idThenKw := lateTokX
def kwPrefix := lateTok1
syntax "lateTok1" : term
def kwPrefix2 := lateTok1
def x_lateTok := lateTok
syntax "abc" : term
syntax "abcd" : term
syntax "ab" : term
def pr1 := abc
def pr2 := abcd
def pr3 := ab
def pr4 := abcde
def pr5 := ab cd
syntax "+-+" : term
syntax "+-" : term
def pr6 := +-+
def pr7 := +-
def pr8 := +-+-
def pr9 := (+- +-+)
syntax "λλ" : term
def pr10 := λλ
def pr11 := λ x => λλ
