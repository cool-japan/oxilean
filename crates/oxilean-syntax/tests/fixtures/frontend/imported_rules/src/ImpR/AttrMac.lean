import Lean
open Lean

-- A command macro given by the attribute `@[macro k]` on a definition (Mathlib's `lemma` and
-- `expandLemma` have this shape): `macro` is a keyword, so the attribute has its own parser
-- (`Lean.Parser.Attr.macro`).
syntax (name := mkAttr) "mk_attr" : command
@[macro mkAttr] def expandMkAttr : Macro := fun _ => `(notation "zza" => (5 : Nat))
