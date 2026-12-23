-- W11 S4v (entry 4, the two-module case): a structure without parents in a module outside the
-- toolchain; its importer `pl_gen_structimp` concludes below it.
structure PL where
  x : Nat
-- W11 S4v, third run, item 1 (the two-module case of rule (a) per kind): a definition with a
-- matcher; its importer `pl_gen_defkindimp` concludes below it.
def pd (n : Nat) : Nat := match n with | 0 => 1 | _ => 2
