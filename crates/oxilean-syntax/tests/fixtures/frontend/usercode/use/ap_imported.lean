import Uc.ApRule
-- S4l entry 5: the rule of `Uc.ApRule` puts the user `autoParam` here; Lean evaluates `tacStx`.
def f (_h : ap) : Nat := 1

example : Nat := f
