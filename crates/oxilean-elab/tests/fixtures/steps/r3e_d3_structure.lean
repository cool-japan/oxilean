structure Span where
  lo : Nat
  hi : Nat

def Span.width (s : Span) : Nat := s.hi

def Span.flip (s : Span) : Span := ⟨s.hi, s.lo⟩

def unitSpan : Span := Span.mk Nat.zero (Nat.succ Nat.zero)

theorem flip_lo (s : Span) : s.flip.lo = s.hi := rfl

theorem mk_lo (a b : Nat) : (Span.mk a b).lo = a := rfl

theorem span_eta (s : Span) : Span.mk s.lo s.hi = s := rfl

theorem between_structs (p : Prop) (hp : p) : p := hp

structure Tagged (α : Type) where
  val : α
  tag : Nat

def Tagged.retag {α : Type} (t : Tagged α) (n : Nat) : Tagged α := ⟨t.val, n⟩

theorem retag_val {α : Type} (t : Tagged α) (n : Nat) : (t.retag n).val = t.val := rfl

structure Witness where
  n : Nat
  ok : n = n

def w0 : Witness := ⟨Nat.zero, rfl⟩

structure Wide extends Span where
  mid : Nat

def wideLo (w : Wide) : Nat := w.lo

structure Opts where
  depth : Nat := 3
  loud : Bool := false

def defaultOpts : Opts := {}

class Sized (α : Type) where
  size : α → Nat

instance : Sized Span where
  size s := s.hi

def sizeOf2 {α : Type} [Sized α] (a : α) : Nat := Sized.size a

structure Dot where
  x : Nat
  y : Nat
  deriving Repr

theorem after_structs (p q : Prop) (hp : p) (hq : q) : p ∧ q := ⟨hp, hq⟩

theorem nest_field (p q r : Prop) (h : (p ∧ q) ∧ r) : q := h.1.2

theorem prod_fst (a b : Nat) : (a, b).1 = a := rfl
