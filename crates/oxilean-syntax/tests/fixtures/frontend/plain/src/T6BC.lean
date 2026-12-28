import Lean
open Lean
macro "zzm" : command => `(notation "zza" => 0)
macro "zzn " x:ident : command => `(def $x : Nat := 1)
