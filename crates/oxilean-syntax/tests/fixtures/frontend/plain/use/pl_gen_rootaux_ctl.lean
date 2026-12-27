-- free control of group 1: names of the same shape WITHOUT an index (also below a namespace), and an indexed name below a namespace
#guard_expr (match (3 : Nat) with | 0 => 1 | _ => 2) =~ 2
syntax (name := match_x) "zzA" : term
namespace N
syntax (name := N.unsafe_x) "zzB" : term
syntax (name := match_1) "zzD" : term
end N
#guard_msgs (drop error) in
example : Nat := zzA
#guard_msgs (drop error) in
example : Nat := zzB
#guard_msgs (drop error) in
example : Nat := zzD
example (zzA : Nat) : Nat := zzA
