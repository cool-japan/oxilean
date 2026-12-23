-- `@[ext]` on a `where` theorem declares `d.go_iff`.
structure S where
  x : Nat
def d : Nat := 1
where
  @[ext] go (a b : S) (h : a.x = b.x) : a = b := by
    cases a; cases b; cases h; rfl
def e : Nat := 1
where
  gu (a b : S) (h : a.x = b.x) : a = b := by
    cases a; cases b; cases h; rfl
