-- W11 S4n (instance 3): a parser definition with a parser attribute after an instance from outside the toolchain (assumed rows of ProofWidgets.Data.Html.Elab c10, Mathlib.Util.Delaborators c9, c11)
import Lean
open Lean Parser

-- An instance of a toolchain class at a toolchain type: the port cannot show it harmless
-- (entry 4), so the definition below is undecided (E1); its `term_parser` attribute registers
-- a parser in Lean, so the state after it is a gap, and under the opt-in the registration is
-- applied (the instance assumed inert).
instance myInhabitedNat : Inhabited Nat := ⟨5⟩
@[term_parser] def fooP := leading_parser "fooP " >> ident
#check fooP abc
