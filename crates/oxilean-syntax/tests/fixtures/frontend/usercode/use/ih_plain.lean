import Lean
-- inherit_doc (an attrnot row since door round six): copying a Markdown docstring runs nothing (known)
/-- A plain Markdown docstring. -/
def src := 1
@[inherit_doc src] def tgt := 1
def tgt2 := 1
attribute [inherit_doc src] tgt2
#check tgt2
