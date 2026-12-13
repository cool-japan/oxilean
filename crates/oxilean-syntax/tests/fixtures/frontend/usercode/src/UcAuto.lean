-- a declaration whose binder has a `by native_decide` default: every use runs native_decide
def needs (_h : 1 = 1 := by native_decide) : Nat := 0
