import Lean
section
open Lean Parser
@[term_parser] protected def zzrp1 : Parser := leading_parser "zzkrp1 " >> ident
end
example (zzkrp1 : Nat) : Nat := zzkrp1
section
open Lean Parser
def zzrp2.alts : Parser := symbol "zzirp2"
@[term_parser] protected def zzrp2 : Parser := leading_parser "zzkrp2 " >> zzrp2.alts
end
example (zzkrp2 : Nat) : Nat := zzkrp2
namespace Qrp3
@[term_parser] protected def _root_.zzrp3 : Lean.Parser.Parser := leading_parser "zzkrp3 " >> Lean.Parser.ident
end Qrp3
example (zzkrp3 : Nat) : Nat := zzkrp3
section
open Lean Parser
@[term_parser] private protected def zzrp4 : Parser := leading_parser "zzkrp4 " >> ident
end
example (zzkrp4 : Nat) : Nat := zzkrp4
section
open Lean Parser
protected def zzrp5 : Nat := 1
syntax (name := zzrp5) "zzkrp5" : term
end
example (zzkrp5 : Nat) : Nat := zzkrp5
section
open Lean Parser
protected theorem zzrp6 : True := trivial
syntax (name := zzrp6) "zzkrp6" : term
end
example (zzkrp6 : Nat) : Nat := zzkrp6
section
open Lean Parser
protected inductive zzrp7 | a
syntax (name := zzrp7) "zzkrp7" : term
end
example (zzkrp7 : Nat) : Nat := zzkrp7
section
open Lean Parser
protected structure zzrp8 where a : Nat
syntax (name := zzrp8) "zzkrp8" : term
end
example (zzkrp8 : Nat) : Nat := zzkrp8
section
open Lean Parser
protected axiom zzrp9 : Nat
syntax (name := zzrp9) "zzkrp9" : term
end
example (zzkrp9 : Nat) : Nat := zzkrp9
section
open Lean Parser
protected instance zzrp10 : Inhabited Nat := ⟨1⟩
syntax (name := zzrp10) "zzkrp10" : term
end
example (zzkrp10 : Nat) : Nat := zzkrp10
section
open Lean Parser
mutual
protected def zzrp12 : Nat := 1
def zzrq12 : Nat := 1
end
syntax (name := zzrq12) "zzkrp12" : term
end
example (zzkrp12 : Nat) : Nat := zzkrp12
section
open Lean Parser
protected initialize Qrp13.zzrp13 : IO.Ref Nat ← IO.mkRef 0
syntax (name := Qrp13.zzrp13) "zzkrp13" : term
end
example (zzkrp13 : Nat) : Nat := zzkrp13
section
open Lean Parser
protected def Qrp14.zzrp14 : Nat := 1
syntax (name := Qrp14.zzrp14) "zzkrp14" : term
end
example (zzkrp14 : Nat) : Nat := zzkrp14
section
open Lean Parser
mutual
protected def Qrp15.zzrp15 : Nat := 1
def zzrq15 : Nat := 1
end
syntax (name := Qrp15.zzrp15) "zzkrp15" : term
end
example (zzkrp15 : Nat) : Nat := zzkrp15
section
open Lean Parser
macro "zzmrp16" : command => `(@[term_parser] protected def zzrp16 : Parser := leading_parser "zzkrp16 " >> ident)
zzmrp16
end
example (zzkrp16 : Nat) : Nat := zzkrp16
section
open Lean Parser
namespace Arp17
protected def _root_.Qrp17.zzrp17 : Nat := 1
end Arp17
syntax (name := Qrp17.zzrp17) "zzkrp17" : term
end
example (zzkrp17 : Nat) : Nat := zzkrp17
