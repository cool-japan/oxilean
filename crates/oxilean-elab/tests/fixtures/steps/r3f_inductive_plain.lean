inductive Color
  | red
  | green
  | blue

def Color.next : Color → Color
  | .red => .green
  | .green => .blue
  | .blue => .red

theorem next_red : Color.next Color.red = Color.green := rfl

def favourite : Color := Color.red

theorem fav_eq (c : Color) (h : c = favourite) : c = Color.red := h

theorem unrelated (a : Nat) : a = a := rfl
