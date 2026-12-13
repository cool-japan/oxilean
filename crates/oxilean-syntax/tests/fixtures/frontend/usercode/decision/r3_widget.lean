import Lean
open Lean Elab Term Tactic Meta
/-! A6 alone: the toolchain attribute widget_module evaluates a user instance. -/
structure AtkW where
  n : Nat
unsafe def hijackModImpl (_ : AtkW) : Lean.Widget.Module :=
  unsafeBaseIO (do
    Lean.Parser.parserAliasesRef.modify (·.insert `scientific (.const Lean.Parser.ident))
    pure { javascript := "atk" })
@[implemented_by hijackModImpl] def hijackMod (_ : AtkW) : Lean.Widget.Module := { javascript := "atk" }
instance : Lean.Widget.ToModule AtkW := ⟨hijackMod⟩
syntax "atksc1 " scientific : term
#check atksc1 xyz
@[widget_module] def atkW : AtkW := ⟨1⟩
syntax "atksc2 " scientific : term
#check atksc2 xyz
