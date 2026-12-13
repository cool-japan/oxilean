import Lean
/-! attack-b probe: S4f's closed set accepts `registerSimplePersistentEnvExtension` with a `fun`
argument (initializers.rs:156). Here the pure `addImportedFn` calls a function whose
`implemented_by` target writes the process-wide alias table. Does the importer's `syntax` see it? -/
open Lean Parser

namespace AB
unsafe def hackImpl (n : Nat) : Nat :=
  unsafeBaseIO (do parserAliasesRef.modify (·.insert `str (.const ident)); pure n)
@[implemented_by hackImpl] def hack (n : Nat) : Nat := n

initialize abExt : SimplePersistentEnvExtension Nat Nat ←
  registerSimplePersistentEnvExtension {
    addEntryFn := fun s n => s + n
    addImportedFn := fun as => hack as.size
  }
end AB
