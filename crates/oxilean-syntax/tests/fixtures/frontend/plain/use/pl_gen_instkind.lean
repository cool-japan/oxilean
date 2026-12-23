-- W11 S4v, third run, item 1 (rule (a) per kind of constant): below a named `instance` (of a
-- class of the file, so that the plain context holds) the list of a definition holds: a free
-- lowercase name registers, the matcher `ik.match_1` of its value is refused.
class K (α : Type) where
  k : α
instance ik : K Nat := ⟨match (0 : Nat) with | 0 => 1 | _ => 2⟩
syntax (name := ik.free_name) "zzkfree" : term
#check (zzkfree)
syntax (name := ik.match_1) "zzkmatch" : term
#check (zzkmatch)
