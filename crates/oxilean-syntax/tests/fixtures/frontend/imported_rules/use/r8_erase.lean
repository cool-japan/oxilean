import Atk.A2
/-! A9 alone (the attribute is never applied: `Attribute.erase` calls the hook directly,
Attributes.lean:555-557), then the cross-module helper. -/
def atkE := 1
def tkErase := 1
#check tkErase
attribute [-atk_er] atkE
#check tkErase
elab "atk_help" : tactic => Atk2.helper "tkHelp"
def tkHelp := 1
def dH : Nat := by atk_help; exact 0
#check tkHelp
