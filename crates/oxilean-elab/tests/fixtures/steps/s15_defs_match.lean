-- Definitions by pattern matching and recursion, and theorems about them.

def fib : Nat → Nat
  | 0 => 0
  | 1 => 1
  | n + 2 => fib n + fib (n + 1)

def sumList : List Nat → Nat
  | [] => 0
  | x :: xs => x + sumList xs

def headOr {α : Type} (d : α) : List α → α
  | [] => d
  | x :: _ => x

def describe (o : Option Nat) : String :=
  match o with
  | none => "nothing"
  | some 0 => "zero"
  | some (n + 1) => s!"successor of {n}"

theorem fib_five : fib 5 = 5 := by
  decide

theorem sumList_append (xs ys : List Nat) :
    sumList (xs ++ ys) = sumList xs + sumList ys := by
  induction xs with
  | nil => simp [sumList]
  | cons x xs ih => simp [sumList, ih, Nat.add_assoc]

theorem headOr_cons {α : Type} (d x : α) (xs : List α) : headOr d (x :: xs) = x := by
  rfl
