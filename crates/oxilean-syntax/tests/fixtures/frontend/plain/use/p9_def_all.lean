import Lean
open Lean Elab Command
namespace ZzN
macro "zzm_g" : command => `(open Nat)
local macro "zzm_l" : command => `(open Nat)
scoped macro "zzm_s" : command => `(open Nat)
notation "zzn_g" => 5
local notation "zzn_l" => 5
scoped notation "zzn_s" => 5
binder_predicate x " zzb_g " y:term => `($x > $y)
local binder_predicate x " zzb_l " y:term => `($x > $y)
scoped binder_predicate x " zzb_s " y:term => `($x > $y)
elab "zze_g" : command => pure ()
local elab "zze_l" : command => pure ()
scoped elab "zze_s" : command => pure ()
end ZzN
