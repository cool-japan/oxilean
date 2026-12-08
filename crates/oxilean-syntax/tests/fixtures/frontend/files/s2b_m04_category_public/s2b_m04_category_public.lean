module
public import Lean.Data.Json.Elab
syntax "jq1" : json
def a1 := json% jq1
syntax "jq3" json : term
def a3 := jq3 jq1
public syntax jab := json
syntax "jq5" jab : term
def a5 := jq5 jq1
