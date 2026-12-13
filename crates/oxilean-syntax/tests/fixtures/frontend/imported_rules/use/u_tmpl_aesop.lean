import ImpR.Tmpl
open Lean
namespace ImpT
decl_exc fooExc fooExcId isFooExc
#check fooExc
#check isFooExc
end ImpT
open ImpT
decl_exc barExc barExcId isBarExc
#check barExc
