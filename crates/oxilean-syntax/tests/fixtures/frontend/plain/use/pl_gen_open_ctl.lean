-- W11 S4t (A-F2, the control of probe P1Names.lean): an unknown namespace drops the whole `open`
-- (`unknown namespace NoSuchNs`); nothing in the file can have generated it: the port's state is known.
structure S where
  x : Nat
namespace N
scoped syntax "zzscoped" : term
end N
open NoSuchNs N
#check zzscoped
syntax (name := freeCtl) "zzfree" : term
#check zzfree
