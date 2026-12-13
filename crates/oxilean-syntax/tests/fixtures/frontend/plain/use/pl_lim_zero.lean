-- W11 S4o entry 2: the heartbeat limits at 0 (no limit) and every limit raised: allowed, Lean registers
import Lean
open Lean Parser
-- control
def p0 : Parser := ident >> ident
syntax "foo0 " p0 : term
#check foo0 a b
set_option maxHeartbeats 0 in
set_option synthInstance.maxHeartbeats 0 in
set_option maxRecDepth 2000 in
set_option synthInstance.maxSize 256 in
set_option maxUniverseOffset 64 in
def p1 : Parser := ident >> ident
set_option maxHeartbeats 0 in
syntax "foo1 " p1 : term
#check foo1 a b
