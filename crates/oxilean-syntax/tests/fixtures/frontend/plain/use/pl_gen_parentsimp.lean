import PlGenQ
-- W11 S4v, third run, item 2: the fields and parents of an imported module's structures come
-- from its summary (`decl_structs`): free names register below the imported `QB` and below
-- `R`, which extends it; `R.qa` (inherited through two subobjects) is refused.
structure R extends QB where
  r : Nat
syntax (name := QB.free_name) "tokUa" : term
#check (tokUa)
syntax (name := R.free_name) "tokUb" : term
#check (tokUb)
syntax (name := R.qa) "tokUc" : term
#check (tokUc)
