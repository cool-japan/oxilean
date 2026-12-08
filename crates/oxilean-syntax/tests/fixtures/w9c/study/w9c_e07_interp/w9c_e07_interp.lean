def i01 (n : Nat) := s!"n = {n}"
def i02 (n : Nat) := s!"a{n}b{n + 1}c"
def i03 := s!"no holes"
def i04 (n : Nat) := toString n ++ "x"
def i05 := m!"msg {1}"
def i06 := f!"fmt {1}"
def i07 (n : Nat) := s!"nested {s!"{n}"}"
def i08 := 1
