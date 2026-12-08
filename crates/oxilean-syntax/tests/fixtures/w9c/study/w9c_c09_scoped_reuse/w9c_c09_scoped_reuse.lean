scoped syntax "q1" : term
syntax "q1" : term
macro_rules | `(q1) => `(1)
def u1 := q1
section
scoped syntax "q2" : term
end
syntax "q2" : term
macro_rules | `(q2) => `(2)
def u2 := q2
scoped notation "q3" => 3
notation "q3" => 3
def u3 := q3
scoped syntax (name := q4k) "q4" : term
syntax (name := q4k) "q4" : term
macro_rules | `(q4) => `(4)
def u4 := q4
def u5 := 5
