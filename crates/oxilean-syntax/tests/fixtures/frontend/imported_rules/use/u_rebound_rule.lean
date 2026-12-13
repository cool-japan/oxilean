import ImpR.AliasRule
namespace Foo
scoped syntax "fooTok" : term
end Foo
alias Foo := Nat.add
#check_failure fooTok
