import Lean
-- a76_quotseq
section
syntax (name := Zz.quotSeq) "zzq(" command ")" : term
macro "zzk76" : command => zzq(notation "zzold76" => 0)
zzk76
example (zzold76 : Nat) : Nat := zzold76
end
-- a80_antiq_suffix
section
macro (name := X.antiquot_scope) "zzk80" : command => `(notation "zzold80" => 0)
zzk80
example (zzold80 : Nat) : Nat := 0
end
-- a81_kind_scope_splice
section
macro (name := sepBy.antiquot_scope) "zzk81" : command => `(notation "zzold81" => 0)
zzk81
example (zzold81 : Nat) : Nat := 0
end
-- a82_token_antiquot
section
macro (name := token_antiquot) "zzk82" : command => `(notation "zzold82" => 0)
zzk82
example (zzold82 : Nat) : Nat := 0
end
-- a05_choice
section
macro (name := choice) "zzk06" : command => `(notation "zzold6" => 0)
zzk06
example (zzold6 : Nat) : Nat := zzold6
end
-- a78_kind_num
section
macro (name := missing) "zzk78" : command => `(notation "zzold78" => 0)
zzk78
example (zzold78 : Nat) : Nat := 0
end
-- a77_kind_ident
section
macro (name := ident) "zzk77" : command => `(notation "zzold77" => 0)
zzk77
example (zzold77 : Nat) : Nat := 0
end
