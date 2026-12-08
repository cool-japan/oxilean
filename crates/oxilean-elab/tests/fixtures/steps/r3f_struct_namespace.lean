namespace Geo

structure Vec2 where
  x : Nat
  y : Nat

def Vec2.swap (v : Vec2) : Vec2 := ⟨v.y, v.x⟩

def Vec2.zeroX : Vec2 → Nat
  | ⟨_, _⟩ => 0

theorem swap_x (v : Vec2) : v.swap.x = v.y := rfl

end Geo

theorem outside (v : Geo.Vec2) : v = v := rfl

theorem still_fine (p : Prop) (hp : p) : p := hp

def useX (v : Geo.Vec2) : Nat := v.x
