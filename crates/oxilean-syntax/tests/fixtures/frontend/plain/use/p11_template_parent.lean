import Lean
open Lean Parser
structure zzPcd3 where
  zzacd3 : Nat
namespace Ucd3
structure zzPcd3 where
  zzbcd3 : Nat
end Ucd3
macro "zzmkcd3" n:ident : command => `(structure $n extends zzPcd3)
namespace Ucd3
zzmkcd3 zzScd3
#check @zzScd3.zzacd3
#check @zzScd3.zzbcd3
end Ucd3
