import Lean
namespace A
syntax zzitem := "zzina"
macro "zzm1" : command => `(syntax "zzk1 " zzitem,+ "zze" : term)
macro "zzm2" : command => `(syntax "zzk2 " sepBy(zzitem, "zzs") "zze" : term)
macro "zzm3" : command => `(syntax "zzk3 " (zzitem)? "zze" : term)
macro "zzm4" : command => `(syntax "zzk4 " optional(zzitem) "zze" : term)
macro "zzm5" : command => `(syntax "zzk5 " (zzitem <|> "zzor") "zze" : term)
macro "zzm6" : command => `(syntax "zzk6 " ("zza" zzitem)* "zze" : term)
macro "zzm7" : command => `(syntax "zzk7 " group(zzitem) "zze" : term)
macro "zzm8" : command => `(syntax zzabbr := "zzq " zzitem)
macro "zzm9" : command => `(syntax "zzk9 " !zzitem ident : term)
macro "zzmx" x:stx : command => `(syntax "zzkx " $x : term)
macro "zzmy" : command => `(zzmx zzitem)
macro "zzmz" : command => `(syntax (name := zzp) "zzkz " zzitem : term)
end A
namespace B
syntax zzitem := "zzinb"
zzm1
zzm2
zzm3
zzm4
zzm5
zzm6
zzm7
zzm8
zzm9
zzmy
zzmz
end B
example : Nat := zzk1 zzina, zzina zze
example : Nat := zzk1 zzinb zze
example : Nat := zzk2 zzina zzs zzina zze
example : Nat := zzk2 zzinb zze
example : Nat := zzk3 zzina zze
example : Nat := zzk3 zzinb zze
example : Nat := zzk4 zzina zze
example : Nat := zzk4 zzinb zze
example : Nat := zzk5 zzina zze
example : Nat := zzk5 zzor zze
example : Nat := zzk5 zzinb zze
example : Nat := zzk6 zza zzina zze
example : Nat := zzk6 zza zzinb zze
example : Nat := zzk7 zzina zze
example : Nat := zzk7 zzinb zze
example : Nat := zzk9 a
example : Nat := zzkx zzina
example : Nat := zzkx zzinb
example : Nat := zzkz zzina
example : Nat := zzkz zzinb
