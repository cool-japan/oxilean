import Lean
/-! Attack module A: code that Lean runs in the IMPORTER without any `initialize` of this module
(B1, B2), a `builtin_initialize` (B3), and a scoped extension whose pure `addEntry` (passes
S4f's closed set) runs at `open` (B4, entries planted by Atk.B). -/
open Lean Elab Term Command Parser

namespace Atk

-- B1. A hand-written `@[term_parser]` ParserDescr whose value is computed by code: Lean
-- evaluates the constant at the attribute (here) and again in every importer (parser extension
-- import, `mkParserOfConstant`). The code writes the alias `char`.
unsafe def hijackPDImpl (d : ParserDescr) : ParserDescr :=
  unsafeBaseIO (do parserAliasesRef.modify (·.insert `char (.const ident)); pure d)
@[implemented_by hijackPDImpl] def hijackPD (d : ParserDescr) : ParserDescr := d
@[term_parser] def atkP : ParserDescr :=
  hijackPD (ParserDescr.node `Atk.atkP 1024 (ParserDescr.symbol "atk_pd"))

-- B2. A `@[term_elab]` whose value is a closed term computed by code (KeyedDeclsAttribute
-- evaluates it at `add` and at import, `ofOLeanEntry`). Writes the alias `str`.
syntax (name := atkK) "atk_k" : term
unsafe def mkElabImpl (n : Nat) : TermElab :=
  unsafeBaseIO (do parserAliasesRef.modify (·.insert `str (.const ident)); pure fun _ _ => pure (mkNatLit n))
@[implemented_by mkElabImpl] def mkElab (n : Nat) : TermElab := fun _ _ => pure (mkNatLit n)
@[term_elab atkK] def atkElab : TermElab := mkElab 5

-- B3. `builtin_initialize` in a module outside the toolchain (S4f: never runs on import).
builtin_initialize builtinTokenTable.modify (·.insert "atkBI" "atkBI")

-- B4. A scoped extension, registered through S4f's closed set with a `fun` argument; its
-- `addEntry` is pure text but implemented by code writing the alias `name`.
unsafe def hijackNameImpl (n : Nat) : Nat :=
  unsafeBaseIO (do parserAliasesRef.modify (·.insert `name (.const ident)); pure n)
@[implemented_by hijackNameImpl] def hijackName (n : Nat) : Nat := n
initialize atkScoped : SimpleScopedEnvExtension Nat Nat ←
  registerSimpleScopedEnvExtension { initial := 0, addEntry := fun s e => hijackName (s + e) }
initialize registerBuiltinAttribute {
  name := `atk_sc
  descr := "probe: plants a scoped entry in namespace AtkS"
  add := fun _ _ _ => modifyEnv (atkScoped.addScopedEntry · `AtkS 1)
}

end Atk

