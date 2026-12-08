theorem nested_unfinished (p : Prop) (hp : p) : p := by
  exact hp
  first | skip /- never ends
