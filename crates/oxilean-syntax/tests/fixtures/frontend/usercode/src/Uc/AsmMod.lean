/-! Step S4j: a module whose own run passes over user code (`#eval` runs code taken from the
command) and then declares a notation its importers use. -/
def asmV := 1
#eval asmV
notation "asm_tok" => (2 : Nat)
