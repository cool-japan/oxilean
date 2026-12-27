syntax (name := pp) "inRoot" : term
namespace A
#guard_msgs (drop error) in
def pp : Nat := 1 in
syntax "kk" pp : term
example (kk : Nat) : Nat := kk
end A
