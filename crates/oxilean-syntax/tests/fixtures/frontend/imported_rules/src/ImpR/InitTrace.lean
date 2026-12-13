import Lean

-- Initializers of the closed set (`frontend::initializers`): a trace class, a tag extension and
-- a reference. Lean runs them in every importer; they register nothing the parser reads, so the
-- importer `u_init_trace` stays known.
open Lean
initialize registerTraceClass `ImpR.initTrace
initialize impRTagExt : TagDeclarationExtension ← mkTagDeclarationExtension
initialize impRRef : IO.Ref Nat ← IO.mkRef 0
syntax "zztrace" : term
