import Lean
notation "zzend" => 0
section Part0
open Lean
macro "my_triv" : tactic => `(tactic| first | trivial | simp | omega)
macro "twice! " x:term : term => `($x + $x)
syntax "my_list " "[" term,* "]" : term
macro_rules
  | `(my_list [$xs,*]) => `([$xs,*])
notation:65 a " +++ " b => a ++ b ++ a
infixl:70 " ⋆⋆ " => fun a b => a * b + 1
local notation "NN" => Nat
example : twice! 2 = 4 := by my_triv
example : my_list [1, 2] +++ [3] = [1, 2, 3, 1, 2] := rfl
theorem foo (n : NN) : n + 0 = n := by
  my_triv
namespace Bar
scoped infixr:80 " ∘∘ " => Function.comp
scoped macro "zero!" : term => `(0)
end Bar
open Bar in
example : (id ∘∘ id) 1 = 1 := rfl
syntax "swap! " term ", " term : term
macro_rules | `(swap! $a, $b) => `(($b, $a))
@[simp] theorem sw (a b : Nat) : (swap! a, b) = (b, a) := rfl
end Part0
section Part1
open Lean Parser Term
@[term_parser] def zzbang := leading_parser "bang! " >> termParser
macro_rules (kind := zzbang) | `(bang! $x) => `($x)
example : bang! 3 = 3 := rfl
declare_syntax_cat arith
syntax num : arith
syntax arith " +' " arith : arith
syntax "[arith|" arith "]" : term
macro_rules
  | `([arith| $n:num]) => `($n)
  | `([arith| $a +' $b]) => `([arith| $a] + [arith| $b])
example : [arith| 1 +' 2] = 3 := rfl
end Part1
example (zzend : Nat) : Nat := zzend
