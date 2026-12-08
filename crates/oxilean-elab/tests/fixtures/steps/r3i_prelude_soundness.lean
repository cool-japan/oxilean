-- Declarations Lean rejects that OxiLean's old prelude accepted or could have accepted (round 4,
-- R4-S1): every constant of the prelude now states Lean's declaration of the same name, or it left.

theorem bad : False := Classical.choice True

def pick : Nat := Classical.choice True

theorem pe_bad (p q : Prop) (hp : p) : p = q := propext hp

theorem pe_ok (p q : Prop) (h : p ↔ q) : p = q := propext h

def emptyProp : Prop := Empty

theorem false_rec_bad (h : False) : 1 = 2 := False.rec h

def empty_rec_bad (e : Empty) : Nat := Empty.rec e

theorem subst_bad (a b : Nat) (h : a = b) (p : Nat → Prop) (hp : p a) : p b := Eq.subst p h hp

theorem subst_ok (a b : Nat) (h : a = b) (p : Nat → Prop) (hp : p a) : p b := Eq.subst h hp

theorem symm_type (α β : Type) (h : α = β) : β = α := Eq.symm h

theorem congrArg_type (f : Type → Type) (α β : Type) (h : α = β) : f α = f β := congrArg f h

def decEqProp : Prop := DecidableEq Nat

def decEqDecide := DecidableEq.decide

def u0 : Unit := unit

def unitRec := Unit.rec

def sbeq : Bool := String.beq "a" "a"

theorem eti (p : Prop) (hp : p) : p = True := eq_true_intro hp

theorem efi (p : Prop) (hp : ¬p) : p = False := eq_false_intro hp

def ianc := Int.add_neg_cancel

theorem sub_bad : Nat.sub 2 3 = 1 := rfl

theorem ble_bad : Nat.ble 3 2 = true := rfl

theorem sub_ok : Nat.sub 2 3 = 0 := rfl

theorem choice_thm (h : Nonempty Nat) : Nat := Classical.choice h
