import Lean
/-! check7 two-module probe, module A: a registered inline renderer (@[doc_inline_md], an R row) and
two declarations whose Verso docstrings hold custom inline elements: srcR (type MyInl, renderer
registered) and srcU (type MyInlU, a right-typed renderer exists but is NOT registered).
Detector: compiled `hij a k` adds the parser alias `a` := `ident` (as check6/probes/ih6.lean). -/
open Lean Parser Doc

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

structure MyInl where
  n : Nat
deriving TypeName
structure MyInlU where
  n : Nat
deriving TypeName

@[doc_inline_md] def rendR : InlineMdRendererOf MyInl := fun _ b _ =>
  if hij (if b.n == 2 then `str else `char) b.n then pure #["x"] else pure #["y"]
def rendU : InlineMdRendererOf MyInlU := fun _ b _ => if hij `num b.n then pure #["x"] else pure #["y"]

def srcR := 1
run_cmd modifyEnv fun env => versoDocStringExt.insert env ``srcR { text := #[.para #[.other (ElabInline.custom (Dynamic.mk (MyInl.mk 2))) #[]]], subsections := #[] }
def srcU := 1
run_cmd modifyEnv fun env => versoDocStringExt.insert env ``srcU { text := #[.para #[.other (ElabInline.custom (Dynamic.mk (MyInlU.mk 1))) #[]]], subsections := #[] }
