-- A template that writes a `let rec` without hygiene, used in a `variable` command.
set_option hygiene false in
macro "mkq! " : term => `(let rec goH : Nat → Nat := fun n => n; goH 1)
section
variable (h : Fin mkq!)
def dx (n : Nat) : Nat := n
end
