-- `with_decl_name% ?Yed` in a stored tactic: the matcher lies in the namespace of the use.
syntax (name := B.Free.match_1) "zzC" : term
macro_rules | `(zzC) => `(3)
example : Nat := zzC
namespace A
def bar (h : Nat := by
    exact with_decl_name% ?Yed (match (3 : Nat) with | 0 => 1 | _ => 2)) : Nat := h
end A
namespace B
def g : Nat := A.bar
end B
#guard_msgs (drop error) in
syntax (name := B.Yed.match_1) "zz1" : term
example (zz1 : Nat) : Nat := zz1
#check @B.Yed.match_1
