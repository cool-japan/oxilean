-- W11 S4v, third run, item 2: structures with parents in an imported module (the importer
-- reads their fields and parents from the module summary, `decl_structs`).
structure QA where
  qa : Nat
structure QB extends QA where
  qb : Nat
