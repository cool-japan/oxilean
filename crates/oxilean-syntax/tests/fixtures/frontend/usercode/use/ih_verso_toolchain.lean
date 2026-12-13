import Lean
-- audit-cost/ih2.lean part B: a Verso docstring made by toolchain code only, then inherit_doc of a Markdown source
/-- A plain Markdown docstring. -/
def src := 1
set_option doc.verso true in
/-- A Verso docstring: see {name}`src`, *emphasis*, and a list:
 * one
 * two
-/
def tgt5 := 1
attribute [inherit_doc src] tgt5
#check tgt5
