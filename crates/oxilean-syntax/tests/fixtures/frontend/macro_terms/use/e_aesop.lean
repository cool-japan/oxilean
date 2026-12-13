import Lean.Data.Options
open Lean
namespace W11A
initialize Check.all : Lean.Option Bool ←
  Option.register `w11a.check.all
    { defValue := false
      descr := "all" }
structure Check where
  toOption : Lean.Option Bool
local macro "register_w11_check_option" optName:ident descr:str : command =>
  `(initialize option : Lean.Option Bool ←
      Lean.Option.register $(quote $ `w11a.check ++ optName.getId)
        { defValue := false, descr := $descr }

    def $(mkIdent $ `Check ++ optName.getId) : W11A.Check := ⟨option⟩)
register_w11_check_option proofReconstruction
    "(w11) first."
register_w11_check_option script.steps
    "(w11) second."
syntax "w11aesop" : term
#check w11aesop
end W11A
