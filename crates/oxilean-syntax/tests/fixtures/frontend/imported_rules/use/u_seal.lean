import Lean
-- `seal` and `unseal` (`Init/Notation.lean`, lines 1058-1062; step S4g, their expansion
-- `attribute [local irreducible] …` / `attribute [local semireducible] …`, a quotation
-- template): the attribute is local to the section, nothing the parser reads changes. The port
-- does not expand them (the attribute name is an identifier of the quotation inside `attribute`).
def impRSealF : Nat := 1
@[irreducible] def impRSealG : Nat := 2
section
seal impRSealF
unseal impRSealG
example : impRSealG = 2 := rfl
end
syntax "zzseal" : command
zzseal
