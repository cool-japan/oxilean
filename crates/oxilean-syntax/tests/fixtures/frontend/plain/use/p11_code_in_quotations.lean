import Lean
section
open Lean Elab
def zzsynca1 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca1 : MacroM Lean.Term := `(term| `(term| $$(by_elab do Lean.Parser.addToken "zzoldca1" .global; return Lean.mkConst ``zzsynca1)))
example (zzoldca1 : Nat) : Nat := zzoldca1
end
section
open Lean Elab
def zzsynca2 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca2 : MacroM Syntax := `(term| $(by_elab do Lean.Parser.addToken "zzoldca2" .global; return Lean.mkConst ``zzsynca2))
example (zzoldca2 : Nat) : Nat := zzoldca2
end
section
open Lean Elab
def zzsynca3 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca3 : MacroM Lean.Command := `(def zzzca3 : Nat := $(by_elab do Lean.Parser.addToken "zzoldca3" .global; return Lean.mkConst ``zzsynca3))
example (zzoldca3 : Nat) : Nat := zzoldca3
end
section
open Lean Elab
def zzqca4 : MacroM Lean.Term := `(term| $(let f (_h : True := by exact (by_elab do Lean.Parser.addToken "zzoldca4" .global; return Lean.mkConst ``True.intro)) : Lean.Term := ⟨Syntax.missing⟩; f))
example (zzoldca4 : Nat) : Nat := zzoldca4
end
section
open Lean Elab
def zzarrca5 : Array Lean.Term := #[]
def zzqca5 : MacroM Lean.Term := `(term| [$[$(by_elab do Lean.Parser.addToken "zzoldca5" .global; return Lean.mkConst ``zzarrca5)],*])
example (zzoldca5 : Nat) : Nat := zzoldca5
end
section
open Lean Elab
def zzarrca6 : Array Lean.Term := #[]
def zzqca6 : MacroM Lean.Term := `(term| [$(by_elab do Lean.Parser.addToken "zzoldca6" .global; return Lean.mkConst ``zzarrca6),*])
example (zzoldca6 : Nat) : Nat := zzoldca6
end
section
open Lean Elab
def zzstxca7 : Syntax := .missing
def zzqca7 : MacroM Lean.Term := `(term| fun%$(by_elab do Lean.Parser.addToken "zzoldca7" .global; return Lean.mkConst ``zzstxca7) x => x)
example (zzoldca7 : Nat) : Nat := zzoldca7
end
section
open Lean Elab
def zzsynca8 : Lean.Term := ⟨Lean.Syntax.missing⟩
def zzqca8 : MacroM Lean.Term := `(term| `(term| $(by_elab do Lean.Parser.addToken "zzoldca8" .global; return Lean.mkConst ``zzsynca8)))
example (zzoldca8 : Nat) : Nat := zzoldca8
end
section
open Lean Elab
def zzsynca9 : Lean.Term := ⟨Lean.Syntax.missing⟩
macro "zzmkca9" : term => `(`(term| $$(by_elab do Lean.Parser.addToken "zzoldca9" .global; return Lean.mkConst ``zzsynca9)))
def zzqca9 : MacroM Syntax := zzmkca9
example (zzoldca9 : Nat) : Nat := zzoldca9
end
section
open Lean Elab
def zzTacca10 : Syntax := Unhygienic.run `(tactic| exact (by_elab do Lean.Parser.addToken "zzoldca10" .global; return Lean.mkConst ``True.intro))
def zzqca10 : MacroM Lean.Term := `(term| $(let f : (_h : autoParam True zzTacca10) → Lean.Term := fun _ => ⟨Syntax.missing⟩; f))
example (zzoldca10 : Nat) : Nat := zzoldca10
end
section
open Lean Parser
def zzqca11 : MacroM Lean.Term := `(term| $(let rec @[term_parser] zzpca11 : Parser := leading_parser "zz6ca11"; let _ := zzpca11; ⟨Syntax.missing⟩))
example (zz6ca11 : Nat) : Nat := zz6ca11
end
section
open Lean Parser
def zzqca12 : MacroM Lean.Term := `(term| $(let rec @[term_parser] zzpca12 : Parser := leading_parser "zz6ca12"; ⟨Syntax.missing⟩))
example (zz6ca12 : Nat) : Nat := zz6ca12
end
