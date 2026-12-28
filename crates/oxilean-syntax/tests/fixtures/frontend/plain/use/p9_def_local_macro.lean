section
local macro "zzcmd" : command => `(notation "zznew" => 6)
macro "mk1" : command => `(zzcmd)
end
mk1
example (zznew : Nat) : Nat := zznew
