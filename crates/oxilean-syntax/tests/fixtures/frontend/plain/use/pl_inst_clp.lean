-- W11 S4q (finding C1), the positive control of `pl_inst_closure`: with `import Lean.Parser` the closure holds `Lean.Parser.instAndThenParser`, a rigid toolchain instance of `AndThen` above every variable-headed one, so `instance : AndThen U` is harmless (the narrowing of step S4p) and the later syntax is known; Lean registers it
import Lean.Parser
structure U where
  x : Nat
instance : AndThen U := ⟨fun a _ => a⟩
syntax "zzclp" : term
#check zzclp
