section
variable (p q : Prop) (hp : p)

include hp

theorem uses_hp : p := hp

include hq

omit hr

theorem plain (h : q) : q := h
end
