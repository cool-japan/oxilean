import Lean

-- A template whose quotation names a namespace (step S4c, entry 1 (b)): Lean records the
-- namespaces the identifier resolves to where the macro is defined (`quoteSyntax` stores them
-- as `Preresolved.namespace`, `Lean/Elab/Quotation.lean`, lines 114-130), and `open` reads those
-- first (`resolveNamespace`, `Lean/ResolveName.lean`, lines 358-367).
namespace ImpP
namespace Inner
scoped notation "zzp" => (9 : Nat)
end Inner
macro "mk_open" : command => `(open Inner)
end ImpP
