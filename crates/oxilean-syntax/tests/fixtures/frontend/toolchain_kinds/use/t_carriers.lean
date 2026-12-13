import Lean
open Lean Elab Command

#guard_msgs in
syntax "zzz_guard" : term

#check zzz_guard

#time syntax "zzz_time" : term

#check zzz_time

#with_exporting syntax "zzz_exp" : term

#check zzz_exp

#info_trees in
syntax "zzz_info" : term

#check zzz_info

namespace Foo
scoped syntax "zzz_scoped" : term
end Foo

#guard_msgs in
namespace Foo

#check zzz_scoped

end Foo

#time namespace Foo

#check zzz_scoped

end Foo

open Foo in
#guard_msgs in
syntax "zzz_open_guard" : term

#check zzz_open_guard

macro "mk_hyg_syn" : command => `(syntax (name := hygKind) "zzz_hyg" : term)

#guard_msgs in
mk_hyg_syn

#check zzz_hyg

#time mk_hyg_syn

#guard_msgs in
#guard_msgs in
mk_hyg_syn

#check zzz_hyg

#guard_msgs in
section Sec

#check zzz_scoped

end Sec
