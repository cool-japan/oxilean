module
import Lean.Data.Json.Elab
syntax "jq1" : json
def a1 := json% jq1
local syntax "jq2" : json
def a2 := json% jq2
syntax "jq3" json : term
def a3 := jq3 jq2
local syntax "jq4" json : term
def a4 := jq4 jq2
public syntax jab := json
syntax jab2 := json
local syntax "jq5" jab2 : term
def a5 := jq5 jq2
macro "jq6" x:json : term => `(0)
def a6 := jq6 jq2
local macro "jq7" x:json : term => `(0)
def a7 := jq7 jq2
notation "jq8" => 8
def a8 := jq8
