import Lean
namespace N.N
scoped syntax (name := X.c) "zzs1" : command
syntax X.d := "zzw"
scoped syntax (name := e) "zzs3 " X.d : command
end N.N
namespace N.A
scoped syntax (name := c) "zzs2" : command
end N.A
