import Lean
-- a23_root_kinds
section
theorem _root_.zzA1._root_.b : True := trivial
open zzA1
instance _root_.zzA2._root_.b : Inhabited Nat := ⟨0⟩
open zzA2
axiom _root_.zzA3._root_.b : Nat
open zzA3
opaque _root_.zzA4._root_.b : Nat
open zzA4
abbrev _root_.zzA5._root_.b := Nat
open zzA5
structure _root_.zzA6._root_.b where x : Nat
open zzA6
inductive _root_.zzA7._root_.b where | x
open zzA7
class _root_.zzA8._root_.b where x : Nat
open zzA8
/-- doc -/ @[simp] private def _root_.zzA9._root_.b := 1
open zzA9
class inductive _root_.zzA10._root_.b where | x
open zzA10
section
end
def _root_.zzA11.b := 1
open zzA11
end
-- a23_coind
section
coinductive _root_.zzA12._root_.P : Nat → Prop where
  | mk : P 0 → P 0
open zzA12
end
-- a23_coind2
section
namespace M
coinductive zzA13.P : Nat → Prop where
  | mk : P 0 → P 0
end M
open M.zzA13
end
-- a32_ctor
section
macro "zzm34 " s:ident : command => `(inductive $s where | zzc : $s)
zzm34 zzT34
@[term_parser] def zzT34.zzc : Lean.Parser.Parser := leading_parser "zzk34"
example (zzk34 : Nat) : Nat := 0
end
-- a35_cat_tmpl
section
macro "zzm38" : command => `(declare_syntax_cat zzc38)
zzm38
syntax "zzk38" : zzc38
example (zzk38 : Nat) : Nat := zzk38
end
-- a41_ns_hand
section
namespace zzN41
scoped syntax "zzk41" : term
end zzN41
macro "zzns " n:ident : command => `(namespace $n)
macro "zzm41" : command => `(zzns zzN41)
zzm41
example (zzk41 : Nat) : Nat := zzk41
end
-- a44_export_name
section
namespace zzN44
def zzp44 : Nat := 0
end zzN44
macro "zzex " n:ident x:ident : command => `(export $n ($x))
macro "zzm44 " n:ident : command => `(zzex $n zzp44)
zzm44 zzN44
macro "zzk44" : command => `(notation "zzold44" => $(Lean.quote zzp44))
zzk44
example (zzold44 : Nat) : Nat := zzold44
end
-- a47_root_sc_kind
section
namespace N
macro (name := _root_.X.c) "zzk47" : command => `(notation "zzold47" => 0)
zzk47
end N
example (zzold47 : Nat) : Nat := 0
end
-- a49_auto_after_refused
section
syntax (name := _root_.zza49._root_.zzb) "zzk49" : command
macro "zzk49" : command => `(notation "zzold49" => 0)
zzk49
example (zzold49 : Nat) : Nat := 0
syntax (name := commandZzk50) "zzk50b" : term
macro "zzk50" : command => `(notation "zzold50" => 0)
zzk50
example (zzold50 : Nat) : Nat := 0
end
-- a51_mut_preamble
section
mutual
variable (n : Nat)
def _root_.zzA51._root_.b := 1
end
open zzA51
mutual
def _root_.zzA52.b := 1
def zzA53.c := 1
end
open zzA52
open zzA53
mutual
def zzA54.c := 1
def _root_.zzA55._root_.b := 1
end
open zzA54
open zzA55
end
-- a52_init_root
section
initialize _root_.zzA56._root_.r : IO.Ref Nat ← IO.mkRef 0
open zzA56
initialize _root_.zzA57.r : IO.Ref Nat ← IO.mkRef 0
open zzA57
end
