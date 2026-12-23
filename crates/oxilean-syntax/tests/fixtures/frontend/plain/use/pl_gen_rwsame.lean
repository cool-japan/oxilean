-- The rule is added by an earlier part of the SAME command.
structure Foo (α : Type) where
  foo0 : α
structure Bar where
  Glob : Nat
structure C0 extends Foo Nat where
  y : Nat
macro "both! " a:command b:command : command => `($a:command $b:command)
both! local macro_rules | `(Foo $_a) => `(Bar)
structure S extends Foo Nat
#check @S.toBar
structure C0.Glob where
  a : Nat
#guard_msgs (drop error) in
structure S.Glob where
  a : Nat
