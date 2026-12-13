import Lean

-- An initializer that binds a pure fold with `let` before a registration of the closed set
-- (the form of `Batteries.Linter.Basic`, line 182; step S4g, entry 3): the `let` runs no
-- action (`doLet`, not `doLetArrow`), `registerSimplePersistentEnvExtension` adds an extension
-- the parser does not read. Lean runs it in every importer; the importer `u_init_let` is known.
open Lean
initialize impRLetExt : SimplePersistentEnvExtension (Name × Nat) (NameMap Nat) ←
  let addEntryFn := fun (m : NameMap Nat) (p : Name × Nat) => m.insert p.1 p.2
  registerSimplePersistentEnvExtension {
    addImportedFn := fun nss => nss.foldl (init := {}) fun m ns => ns.foldl (init := m) addEntryFn
    addEntryFn
  }
syntax "zzlet" : term
