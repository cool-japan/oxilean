import Lean
section
open Lean Parser
macro "zzxce7 " n:ident t:ident : command => `(def $n : Name := $(quote t.getId))
zzxce7 zzdce7 zzk
example : zzdce7 = `zzk := rfl
end
