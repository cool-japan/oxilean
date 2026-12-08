-- Unterminated literals (round 3, S2-03): a string, an identifier escape `«` without `»` and a
-- character literal without its end; every declaration after each is read.
theorem lit_before (p : Prop) (hp : p) : p := hp

def msg : String := "hello

theorem after_string (p : Prop) (hp : p) : p := hp

def «weird : Nat := 1

theorem after_guillemet (p : Prop) (hp : p) : p := hp

def c : Char := 'ab

theorem after_char (p q : Prop) (hp : p) (hq : q) : p ∧ q := ⟨hp, hq⟩
