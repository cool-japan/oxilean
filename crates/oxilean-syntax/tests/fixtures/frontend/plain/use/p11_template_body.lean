import Lean
-- a70_body_other
section
namespace A0
def zzitem0 : Lean.Parser.Parser := leading_parser "zzin"
macro "zzd70" : command => `(@[term_parser] def zzd : Lean.Parser.Parser := leading_parser "zzk70 " >> zzitem0)
end A0
namespace B0
def zzitem0 : Lean.Parser.Parser := leading_parser "zzjn"
zzd70
end B0
example (zzjn : Nat) : Nat := zzjn
example (zzin : Nat) : Nat := 0
end
-- a71_type_own
section
section
open Lean Parser
macro "zzd71" : command => `(@[term_parser] def zzd : Parser := leading_parser "zzk71")
end
zzd71
example (zzk71 : Nat) : Nat := 0
end
-- a75_type_root
section
macro "zzd75" : command => `(@[term_parser] def zzd : Lean.Parser.Parser := leading_parser "zzk75")
namespace B2
def Lean.Parser.Parser : Nat := 0
zzd75
end B2
example (zzk75 : Nat) : Nat := 0
end
-- a73_init_tmpl
section
namespace N3
macro "zzd73" : command => `(initialize X.zzr : IO.Ref Nat ← IO.mkRef 0)
zzd73
open X
end N3
end
-- a73_init_plain
section
namespace N4
initialize X.zzr : IO.Ref Nat ← IO.mkRef 0
open X
end N4
end
-- a86_coind_ok
section
namespace N5
coinductive zzA86.P : Nat → Prop where
  | mk (n : Nat) : zzA86.P n → zzA86.P n
end N5
open N5.zzA86
end
-- a87_coind_top
section
coinductive zzA87.P (n : Nat) : Prop where
  | mk : zzA87.P n → zzA87.P n
open zzA87
end
