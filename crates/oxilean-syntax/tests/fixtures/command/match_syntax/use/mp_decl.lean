macro_rules
  | `($[$doc?:docComment]? $(attrs?)? $(vis?)? $[noncomputable]? $(unsafe?)?
      $(recKind?)? def $id $sig:optDeclSig $val:declVal) => `(#print "arm1")
  | `($[$doc?:docComment]? $(attrs?)? $(vis?)? $[noncomputable]? $(unsafe?)?
      $(recKind?)? def $id $sig:optDeclSig $val:declVal deriving $derivs,*) => `(#print "arm2")
  | `($[$doc?:docComment]? $(attrs?)? $(vis?)? $[noncomputable]? $(unsafe?)?
      $(recKind?)? $(attrKind?)? instance $(prio?)? $(id?)? $sig:declSig $val:declVal) => `(#print "arm3")
  | `($[$doc?:docComment]? $(attrs?)? $(vis?)? $[noncomputable]? $(unsafe?)?
      $(recKind?)? example $sig:optDeclSig $val:declVal) => `(#print "arm4")
  | `($[$doc?:docComment]? $(attrs?)? $(vis?)? $[noncomputable]? $(unsafe?)?
      $(recKind?)? abbrev $id $sig:optDeclSig $val:declVal) => `(#print "arm5")
def a1 := 1
#print "next"
noncomputable def a2 : Nat := 2
#print "next"
/-- doc -/ @[simp] private def a3 (n : Nat) : Nat := n
#print "next"
def A.b := 1
#print "next"
partial def f (n : Nat) : Nat := n
#print "next"
def T := Nat deriving Inhabited
#print "next"
instance : Inhabited Nat := ⟨0⟩
#print "next"
@[instance] local instance (priority := low) instX : Inhabited Nat := ⟨1⟩
#print "next"
example : 1 = 1 := rfl
#print "next"
abbrev a6 := 3
#print "next"
theorem t1 : 1 = 1 := rfl
#print "next"
structure S where
  x : Nat
#print "next"
def a7 : Nat
  | _ => 1
#print "next"
macro_rules
  | `($[$doc?:docComment]? $(attrs?)? $(attrKind)? notation
      $(prec?)? $(name?)? $(prio?)? $items* => $v) => `(#print "arm1")
notation "foo" => 1
#print "next"
local notation:50 "bar" x => x
#print "next"
