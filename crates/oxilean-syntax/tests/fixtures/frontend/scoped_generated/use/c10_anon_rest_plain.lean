import Lean
namespace zzN
end zzN
macro "zzmks " s:ident c:ident : command => `(structure $s where
    $c:ident ::
    zzx : Nat)
macro "zzmki " i:ident a:ident b:ident : command => `(inductive $i where
    | $a:ident (n : Nat)
    | $b:ident (n : Nat))
zzmks zzS zzc
@[term_parser] def injEq : Lean.Parser.Parser := leading_parser "zzk36"
zzmki zzN.zzI zza zzb
open zzN (zzI)
example (zzk36 : zzI) : zzI := zzk36
