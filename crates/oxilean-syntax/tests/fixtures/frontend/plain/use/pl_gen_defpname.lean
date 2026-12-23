-- W11 S4v, third run, item 1 (finding B-F1 with rule (a) per kind): the parser name `ident`
-- of a syntax item in `namespace US` has the candidate `US.ident` below the definition `US`
-- (the shape of `Aesop.Script.UScript.tacticSeq`); no generator makes `ident` below a
-- definition, so the candidate is absent as in Lean and the item is the category `ident`.
def US := Nat
namespace US
syntax "zzus " ident : term
end US
#check (zzus x)
