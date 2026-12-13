import Lean
/-! Attack probes, second file: a delaborator (U8: when does it run?), a gateway reached through
a structure field default and dot notation, `evalConst` of a name built at run time. -/
open Lean Elab Term Tactic Meta PrettyPrinter Delaborator

-- C1. A user delaborator writing channel P when `#check` formats its message.
def AtkD.f (n : Nat) : Nat := n
@[delab app.AtkD.f] def delabAtkF : Delab := do
  Lean.Parser.parserAliasesRef.modify (·.insert `char (.const Lean.Parser.ident))
  failure
syntax "atkd1 " char : term
#check atkd1 xyz
#check AtkD.f 1
syntax "atkd2 " char : term
#check atkd2 xyz
def atkPad1 := 1
def atkPad2 := 2
syntax "atkd3 " char : term
#check atkd3 xyz

-- C2. The gateway in a structure field's DEFAULT, reached by dot notation on a value built
-- with `{}`: the text of `atk_hook` names neither `addToken` nor the default.
structure AtkHook where
  run : String → CoreM Unit := fun s => Lean.Parser.addToken s .global
def theHook : AtkHook := {}
elab "atk_hook" : tactic => theHook.run "tkHook"
def tkHook := 1
def dHook : Nat := by atk_hook; exact 0
#check tkHook

-- C3. `evalConst` of a name built at run time.
def atkEvTarget : CoreM Unit := Lean.Parser.addToken "tkEv" .global
elab "atk_ev" : tactic => do
  let act ← unsafe evalConst (CoreM Unit) (Name.mkSimple ("atkEv" ++ "Target"))
  act
def tkEv := 1
def dEv : Nat := by atk_ev; exact 0
#check tkEv
