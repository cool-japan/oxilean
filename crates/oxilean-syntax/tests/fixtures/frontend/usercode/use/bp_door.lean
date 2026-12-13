-- a template right side holding a door kind (`native_decide`): the use runs the compiler
binder_predicate x " >>>>> " y:term => `($x > $y ∧ (by native_decide : 1 + 1 = 2) = (by native_decide : 1 + 1 = 2))

#check ∃ x >>>>> 3, x = 4
