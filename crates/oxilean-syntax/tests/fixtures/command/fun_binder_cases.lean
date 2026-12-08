import Lean
open Lean Parser
set_option linter.unusedVariables false
/-! The binders of `fun` (`expandFunBinders`, Lean/Elab/Binders.lean:360) with a parser body
(`fbNN`) and with a body that is not a parser (`fnNN`): the W9 gatekeeper's fix GK-5. -/
def fb01 : Nat → Parser := fun n => "fb01!" >> numLit
def fb02 : Nat → Parser := fun (n : Nat) => "fb02!" >> numLit
def fb03 : Nat → Nat → Parser := fun (n m : Nat) => "fb03!" >> numLit
def fb04 : {α : Type} → α → Parser := fun {α : Type} (a : α) => "fb04!" >> numLit
def fb05 : ⦃α : Type⦄ → α → Parser := fun ⦃α : Type⦄ (a : α) => "fb05!" >> numLit
def fb06 : [Inhabited Nat] → Parser := fun [Inhabited Nat] => "fb06!" >> numLit
def fb07 : Nat × Nat → Parser := fun ⟨a, b⟩ => "fb07!" >> numLit
def fb08 : Nat → Parser := fun _ => "fb08!" >> numLit
def fb09 : Nat → Parser := fun (_ : Nat) => "fb09!" >> numLit
def fb10 : Nat → Parser := fun (n) => "fb10!" >> numLit
def fb11 : Nat → Parser := fun n : Nat => "fb11!" >> numLit
def fb12 : Parser → Parser := fun (p : Parser) => "fb12!" >> p
def fb13 : Parser → Parser → Parser := fun (p q : Parser) => p >> q
def fb14 : Parser → Parser := fun {p} => p
def fb15 : Nat → Nat → {k : Nat} → Parser := fun (n) (m : Nat) {k : Nat} => "fb15!" >> numLit
def fn01 := fun n => n + (1 : Nat)
def fn02 := fun (n : Nat) => n + 1
def fn03 := fun (n m : Nat) => n + m
def fn04 := fun {α : Type} (a : α) => a
def fn05 := fun ⦃α : Type⦄ (a : α) => a
def fn06 := fun [Inhabited Nat] => (default : Nat)
def fn07 : Nat × Nat → Nat := fun ⟨a, b⟩ => a + b
def fn08 : Nat → Nat := fun _ => 0
def fn09 := fun (_ : Nat) => (0 : Nat)
def fn10 := fun (n) => n + (1 : Nat)
def fn11 := fun n : Nat => n
def fn12 := fun (x : Nat) {y : Nat} ⦃z : Nat⦄ [Inhabited Nat] => x
def fn13 := fun (p : Parser) => (0 : Nat)
