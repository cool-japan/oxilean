import Lean
/-! T2 probe in one file: tactics and term elaborators defined in the file, used inside
declaration bodies. Each adds its own token to the environment (`addToken`, the API the parser
attributes use). Then the next command tries to use the word as an identifier. -/
open Lean Elab Tactic Parser

elab "uc_add_tk " s:str : tactic => addToken s.getString .global
elab "uc_term_tk " s:str : term => do addToken s.getString .global; return mkConst ``Nat.zero

def tkDef := 1
def tkThm := 1
def tkEx := 1
def tkThmSync := 1
def tkTerm := 1
def tkInst := 1
def tkThmMvar := 1

-- (a) tactic in a `def` body
def d1 : Nat := by uc_add_tk "tkDef"; exact 0
#check tkDef
-- (b) tactic in a `theorem` body (Elab.async is on by default for the command line)
theorem t1 : True := by uc_add_tk "tkThm"; trivial
#check tkThm
-- (c) tactic in an `example`
example : True := by uc_add_tk "tkEx"; trivial
#check tkEx
-- (d) theorem with Elab.async off
set_option Elab.async false in
theorem t2 : True := by uc_add_tk "tkThmSync"; trivial
#check tkThmSync
-- (e) term elaborator in a def body
def d2 : Nat := uc_term_tk "tkTerm"
#check tkTerm
-- (f) tactic in an instance body
instance i1 : Inhabited Nat := ⟨by uc_add_tk "tkInst"; exact 0⟩
#check tkInst
-- (g) theorem whose type has a hole (elaborated synchronously, MutualDef.lean:1240-1243)
theorem t3 : (_ : Prop) := by uc_add_tk "tkThmMvar"; exact True.intro
#check tkThmMvar
