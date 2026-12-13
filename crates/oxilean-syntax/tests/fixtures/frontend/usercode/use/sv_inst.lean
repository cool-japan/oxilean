import Lean
open Lean Parser
-- S4m entry 2: an instance-implicit section variable that the body's elaboration may need
-- (`>>` is `HAndThen.hAndThen`, found through an `AndThen Parser` instance); the text cannot
-- rule its use out.
section I
variable [inst : AndThen Parser]
def pInst2 : Parser := ident >> ident
end I
#check pInst2
def q : MetaM Syntax := `(pInst2| abc def)
#check 1
