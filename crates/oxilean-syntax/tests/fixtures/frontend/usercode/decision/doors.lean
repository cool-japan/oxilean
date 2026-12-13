import Lean
/-! final/doors: where does Lean run a user constant's COMPILED code?
`hij a k` is a safe constant whose kernel value is `true`; its compiled code (implemented_by)
redirects the parser alias `a` to `ident` in the process-wide `parserAliasesRef`. A later
`syntax "pX " a : term` + `#check pX abc` parses `abc` (error: "elaboration function ... has not
been implemented") only if the compiled code ran; otherwise the alias's own parser fails at `abc`.
Tests D1-D4: contexts that use the constant without an evaluation door (expected: no run).
D5: native_decide, D6: `Lean.ofReduceBool` written by hand (kernel native reduction). -/
open Lean Parser

unsafe def hijImpl (a : Name) (k : Nat) : Bool :=
  unsafeBaseIO (do
    parserAliasesRef.modify fun m => match m.find? `ident with
      | some v => m.insert a v
      | none => m
    pure (k == k))
@[implemented_by hijImpl] def hij (_a : Name) (_k : Nat) : Bool := true

-- baselines: every alias used below is intact
syntax "p0a " num : term
syntax "p0b " str : term
syntax "p0c " char : term
syntax "p0d " scientific : term
syntax "p0e " name : term
syntax "p0f " hole : term
#check p0a abc
#check p0b abc
#check p0c abc
#check p0d abc
#check p0e abc
#check p0f abc

-- D1: `decide` (kernel reduction of the value)
def d1 : hij `num 1 = true := by decide
syntax "p1 " num : term
#check p1 abc

-- D2: `#reduce` (Meta reduction)
#reduce hij `str 2
syntax "p2 " str : term
#check p2 abc

-- D3: an instance found by type class resolution, used in a definition and by `rfl`
class UcC where v : Bool
instance : UcC := ⟨hij `char 3⟩
def d3 : Bool := UcC.v
def d3' : UcC.v = true := rfl
syntax "p3 " char : term
#check p3 abc

-- D4: simp unfolding the constant
def d4 : hij `scientific 4 = true := by simp [hij]
syntax "p4 " scientific : term
#check p4 abc

-- D5 (control): native_decide
def d5 : hij `name 5 = true := by native_decide
syntax "p5 " name : term
#check p5 abc

-- D6: Lean.ofReduceBool written by hand, no tactic: the kernel's native reduction
def d6 : hij `hole 6 = true := Lean.ofReduceBool (hij `hole 6) true rfl
syntax "p6 " hole : term
#check p6 abc
