import Lean

-- Step S4l, entry 7 (finding B2-F1 of the second review of S4i to S4k): an `initialize` that
-- calls `registerPersistentEnvExtension`, a `reg` row of the door table outside the closed set.
-- The extension stores `addImportedFn`, which Lean runs at every import (it prints here). The
-- importer `u_init_pext` is the gap of the stored function whatever a measured answer says.
open Lean
initialize impRPExt : PersistentEnvExtension Name Name (List Name) ←
  registerPersistentEnvExtension {
    mkInitial := pure []
    addImportedFn := fun _ => do
      IO.println "USER CODE: ImpR.InitPExt addImportedFn ran"
      pure []
    addEntryFn := fun s n => n :: s
    exportEntriesFn := fun s => s.toArray
  }
syntax "zzpext" : term
