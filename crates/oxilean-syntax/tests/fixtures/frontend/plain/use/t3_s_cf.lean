open Lean
macro (name := zzb) "zzcmdb" : command => `(notation "zzold" => 5)
@[macro Lean.Parser.Command.mutual] def zzF : Macro := fun s => pure (Syntax.setKind s `zzb)
inductive ZzE where
  | a (n : Nat)
  | b (x y : ZzE)
with
  @[computed_field] zzh : ZzE → Nat
    | .a n => n
    | .b x y => x.zzh + y.zzh
example (zzold : Nat) : Nat := zzold
