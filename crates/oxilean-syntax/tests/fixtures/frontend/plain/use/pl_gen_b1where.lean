-- W11 S4t (finding B1 of the S4b review, its where variant p1_where_decl.lean): `helper.go`.
import Lean
open Lean

def helper (n : Name) : Name := go n
where go (n : Name) : Name := n

macro "mk_tok" x:ident : command => `(def $(mkIdent (helper.go x.getId)) := 1
notation "zzz" => 5)

mk_tok foo

def t := zzz
#print t
