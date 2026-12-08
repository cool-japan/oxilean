-- Lean 4 core term-level notation commands, copied verbatim from the sources of Lean v4.37.0-rc1
-- (the toolchain Mathlib pins; release archive commit 0b77e12952ad).
-- Lean 4: Copyright (c) Microsoft Corporation and the Lean FRO. Released under the Apache License,
-- Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0).
--
-- Each command is preceded by its source position (`-- file:first-last`). The `namespace` / `end`
-- lines around a command restore the namespace it was declared in (it decides what `scoped` means
-- and the namespace of the generated parser name). OxiLean reads this file with
-- `SyntaxEnv::add_command` when it builds the core environment; commands of kinds the reader does
-- not support yet are skipped by the list in `core_table.rs`.

namespace Lean
-- Init/BinderPredicates.lean:27-27
syntax "satisfies_binder_pred% " term:max binderPred : term

-- Init/BinderPredicates.lean:35-35
syntax "∃ " binderIdent binderPred ", " term : term

-- Init/BinderPredicates.lean:40-40
syntax "∀ " binderIdent binderPred ", " term : term

-- Init/BinderPredicates.lean:55-55
binder_predicate x " > " y:term => `($x > $y)

-- Init/BinderPredicates.lean:57-57
binder_predicate x " ≥ " y:term => `($x ≥ $y)

-- Init/BinderPredicates.lean:59-59
binder_predicate x " < " y:term => `($x < $y)

-- Init/BinderPredicates.lean:61-61
binder_predicate x " ≤ " y:term => `($x ≤ $y)

-- Init/BinderPredicates.lean:63-63
binder_predicate x " ≠ " y:term => `($x ≠ $y)

-- Init/BinderPredicates.lean:67-67
binder_predicate x " ∈ " y:term => `($x ∈ $y)

-- Init/BinderPredicates.lean:71-71
binder_predicate x " ∉ " y:term => `($x ∉ $y)

-- Init/BinderPredicates.lean:75-75
binder_predicate x " ⊆ " y:term => `($x ⊆ $y)

-- Init/BinderPredicates.lean:79-79
binder_predicate x " ⊂ " y:term => `($x ⊂ $y)

-- Init/BinderPredicates.lean:83-83
binder_predicate x " ⊇ " y:term => `($x ⊇ $y)

-- Init/BinderPredicates.lean:87-87
binder_predicate x " ⊃ " y:term => `($x ⊃ $y)

end Lean

-- Init/Coe.lean:296-296
syntax:1024 (name := coeNotation) "↑" term:1024 : term

-- Init/Coe.lean:299-299
syntax:1024 (name := coeFunNotation) "⇑" term:1024 : term

-- Init/Coe.lean:302-302
syntax:1024 (name := coeSortNotation) "↥" term:1024 : term

-- Init/Control/Basic.lean:72-73
@[inherit_doc Functor.mapRev]
infixr:100 " <&> " => Functor.mapRev

-- Init/Control/Basic.lean:160-160
infixr:30 " <||> " => orM

-- Init/Control/Basic.lean:177-177
infixr:35 " <&&> " => andM

-- Init/Control/Basic.lean:435-435
@[inherit_doc] infixr:55 " >=> " => Bind.kleisliRight

-- Init/Control/Basic.lean:436-436
@[inherit_doc] infixr:55 " <=< " => Bind.kleisliLeft

-- Init/Control/Basic.lean:437-437
@[inherit_doc] infixr:55 " =<< " => Bind.bindLeft

-- Init/Core.lean:194-194
@[inherit_doc] infix:20 " <-> " => Iff

-- Init/Core.lean:195-195
@[inherit_doc] infix:20 " ↔ "   => Iff

-- Init/Core.lean:216-216
@[inherit_doc] infixr:30 " ⊕ " => Sum

-- Init/Core.lean:232-232
@[inherit_doc] infixr:30 " ⊕' " => PSum

-- Init/Core.lean:494-494
@[inherit_doc] infix:50 " ≈ "  => HasEquiv.Equiv

-- Init/Core.lean:537-537
infix:50 " ⊆ " => Subset

-- Init/Core.lean:540-540
infix:50 " ⊂ " => SSubset

-- Init/Core.lean:543-543
infix:50 " ⊇ " => Superset

-- Init/Core.lean:546-546
infix:50 " ⊃ " => SSuperset

-- Init/Core.lean:549-549
infixl:65 " ∪ " => Union.union

-- Init/Core.lean:552-552
infixl:70 " ∩ " => Inter.inter

-- Init/Core.lean:558-558
infix:70 " \\ " => SDiff.sdiff

-- Init/Core.lean:578-578
@[inherit_doc] notation "{" "}" => EmptyCollection.emptyCollection

-- Init/Core.lean:579-579
@[inherit_doc] notation "∅"     => EmptyCollection.emptyCollection

-- Init/Core.lean:773-773
@[inherit_doc] infix:50 " != " => bne

-- Init/Core.lean:870-870
@[inherit_doc] infix:50 " ≠ "  => Ne

-- Init/Data/Array/Basic.lean:29-29
syntax (name := «term#[_,]») "#[" withoutPosition(term,*,?) "]" : term

namespace Array
-- Init/Data/Array/Perm.lean:36-36
@[inherit_doc] scoped infixl:50 " ~ " => Perm

-- Init/Data/Array/Subarray.lean:404-404
syntax:max term noWs "[" withoutPosition(term ":" term) "]" : term

-- Init/Data/Array/Subarray.lean:406-406
syntax:max term noWs "[" withoutPosition(term ":") "]" : term

-- Init/Data/Array/Subarray.lean:408-408
syntax:max term noWs "[" withoutPosition(":" term) "]" : term

end Array

namespace BitVec
-- Init/Data/BitVec/Basic.lean:177-177
syntax:max num noWs "#" noWs term:max : term

-- Init/Data/BitVec/Basic.lean:191-191
scoped syntax:max term:max noWs "#'" noWs term:max : term

end BitVec

namespace Bool
-- Init/Data/Bool.lean:30-30
@[inherit_doc] infixl:33 " ^^ " => xor

end Bool

namespace Std
-- Init/Data/Format/Macro.lean:16-16
syntax:max "f!" interpolatedStr(term) : term

end Std

namespace Int
-- Init/Data/Int/Basic.lean:74-74
scoped notation "-[" n "+1]" => negSucc n

end Int

namespace List
-- Init/Data/List/Basic.lean:1236-1236
@[inherit_doc] scoped infixl:50 " <+ " => Sublist

-- Init/Data/List/Basic.lean:1268-1268
@[inherit_doc] infixl:50 " <+: " => IsPrefix

-- Init/Data/List/Basic.lean:1360-1360
@[inherit_doc] infixl:50 " <:+ " => IsSuffix

-- Init/Data/List/Basic.lean:1376-1376
@[inherit_doc] infixl:50 " <:+: " => IsInfix

-- Init/Data/List/Basic.lean:2002-2002
@[inherit_doc] scoped infixl:50 " ~ " => Perm

end List

-- Init/Data/List/Notation.lean:35-35
syntax "[" withoutPosition(term,*,?) "]"  : term

-- Init/Data/List/Notation.lean:45-45
syntax (name := listTreeLit) "%[" withoutPosition(term,*,?) "]" : term

namespace Std.Legacy.Range
-- Init/Data/Range/Basic.lean:69-69
syntax:max "[" withoutPosition(":" term) "]" : term

-- Init/Data/Range/Basic.lean:70-70
syntax:max "[" withoutPosition(term ":" term) "]" : term

-- Init/Data/Range/Basic.lean:71-71
syntax:max "[" withoutPosition(":" term ":" term) "]" : term

-- Init/Data/Range/Basic.lean:72-72
syntax:max "[" withoutPosition(term ":" term ":" term) "]" : term

end Std.Legacy.Range

namespace Std
-- Init/Data/Range/Polymorphic/PRange.lean:152-152
syntax:51 (term:52 "...*") : term

-- Init/Data/Range/Polymorphic/PRange.lean:154-154
syntax:max ("*...*") : term

-- Init/Data/Range/Polymorphic/PRange.lean:156-156
syntax:51 (term:52 "<...*") : term

-- Init/Data/Range/Polymorphic/PRange.lean:161-161
syntax:51 (term:52 "...<" term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:166-166
syntax:51 (term:52 "..." term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:168-168
syntax:max ("*...<" term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:170-170
syntax:max ("*..." term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:175-175
syntax:51 (term:52 "<...<" term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:180-180
syntax:51 (term:52 "<..." term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:185-185
syntax:51 (term:52 "...=" term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:187-187
syntax:max ("*...=" term:52) : term

-- Init/Data/Range/Polymorphic/PRange.lean:192-192
syntax:51 (term:52 "<...=" term:52) : term

end Std

namespace Rat
-- Init/Data/Rat/Basic.lean:127-127
@[inherit_doc] scoped infixl:70 " /. " => Rat.divInt

end Rat

-- Init/Data/ToString/Macro.lean:14-14
syntax:max "s!" interpolatedStr(term) : term

namespace Vector
-- Init/Data/Vector/Basic.lean:51-51
syntax (name := «term#v[_,]») "#v[" withoutPosition(term,*,?) "]" : term

-- Init/Data/Vector/Perm.lean:35-35
@[inherit_doc] scoped infixl:50 " ~ " => Perm

end Vector

-- Init/GetElem.lean:80-81
@[inherit_doc getElem]
syntax:max term noWs "[" withoutPosition(term) "]" : term

-- Init/GetElem.lean:84-85
@[inherit_doc getElem]
syntax term noWs "[" withoutPosition(term) "]'" term:max : term

-- Init/GetElem.lean:116-116
macro:max x:term noWs "[" i:term "]" noWs "?" : term => `(getElem? $x $i)

-- Init/GetElem.lean:122-122
macro:max x:term noWs "[" i:term "]" noWs "!" : term => `(getElem! $x $i)

namespace Lean.Order
-- Init/Internal/Order/Basic.lean:53-53
@[inherit_doc] scoped infix:50 " ⊑ " => PartialOrder.rel

-- Init/Internal/Order/Basic.lean:138-138
scoped notation "⊥" => bot

end Lean.Order

namespace Lean
-- Init/MacroTrace.lean:20-21
macro "Macro.trace[" id:ident "]" s:interpolatedStr(term) : term =>
  `(Macro.trace $(quote id.getId.eraseMacroScopes) (s! $s))

-- Init/Meta.lean:22-22
macro "eval_prec " p:prec:max : term => return quote (k := `term) (← evalPrec p)

-- Init/Meta.lean:30-30
macro "eval_prio " p:prio:max : term => return quote (k := `term) (← evalPrio p)

end Lean

-- Init/Notation.lean:132-132
macro "max_prec" : term => `(1024)

-- Init/Notation.lean:270-270
syntax (name := rawNatLit) "nat_lit " num : term

-- Init/Notation.lean:272-272
@[inherit_doc] infixr:90 " ∘ "  => Function.comp

-- Init/Notation.lean:273-273
@[inherit_doc] infixr:35 " × "  => Prod

-- Init/Notation.lean:274-274
@[inherit_doc] infixr:35 " ×' " => PProd

-- Init/Notation.lean:280-280
@[inherit_doc] infix:50  " ∣ " => Dvd.dvd

-- Init/Notation.lean:281-281
@[inherit_doc] infixl:55 " ||| " => HOr.hOr

-- Init/Notation.lean:282-282
@[inherit_doc] infixl:58 " ^^^ " => HXor.hXor

-- Init/Notation.lean:283-283
@[inherit_doc] infixl:60 " &&& " => HAnd.hAnd

-- Init/Notation.lean:284-284
@[inherit_doc] infixl:65 " + "   => HAdd.hAdd

-- Init/Notation.lean:285-285
@[inherit_doc] infixl:65 " - "   => HSub.hSub

-- Init/Notation.lean:286-286
@[inherit_doc] infixl:70 " * "   => HMul.hMul

-- Init/Notation.lean:287-287
@[inherit_doc] infixl:70 " / "   => HDiv.hDiv

-- Init/Notation.lean:288-288
@[inherit_doc] infixl:70 " % "   => HMod.hMod

-- Init/Notation.lean:289-289
@[inherit_doc] infixl:75 " <<< " => HShiftLeft.hShiftLeft

-- Init/Notation.lean:290-290
@[inherit_doc] infixl:75 " >>> " => HShiftRight.hShiftRight

-- Init/Notation.lean:291-291
@[inherit_doc] infixr:80 " ^ "   => HPow.hPow

-- Init/Notation.lean:292-292
@[inherit_doc] infixl:65 " ++ "  => HAppend.hAppend

-- Init/Notation.lean:293-293
@[inherit_doc] prefix:75 "-"     => Neg.neg

-- Init/Notation.lean:294-294
@[inherit_doc] prefix:100 "~~~"  => Complement.complement

-- Init/Notation.lean:295-295
@[inherit_doc] postfix:max "⁻¹"  => Inv.inv

-- Init/Notation.lean:296-296
@[inherit_doc] infixr:73 " • " => HSMul.hSMul

-- Init/Notation.lean:370-370
@[inherit_doc] infix:50 (priority := low) " >= " => GE.ge

-- Init/Notation.lean:371-371
@[inherit_doc] infix:50 (priority := low) " <= " => LE.le

-- Init/Notation.lean:375-375
@[inherit_doc] infix:50 unicode(" ≤ ", " <= ") => LE.le

-- Init/Notation.lean:376-376
@[inherit_doc] infix:50 " < "                  => LT.lt

-- Init/Notation.lean:377-377
@[inherit_doc] infix:50 unicode(" ≥ ", " >= ") => GE.ge

-- Init/Notation.lean:378-378
@[inherit_doc] infix:50 " > "                  => GT.gt

-- Init/Notation.lean:379-379
@[inherit_doc] infix:50 " = "                  => Eq

-- Init/Notation.lean:380-380
@[inherit_doc] infix:50 " == "                 => BEq.beq

-- Init/Notation.lean:381-381
@[inherit_doc] infix:50 " ≍ "                  => HEq

-- Init/Notation.lean:404-404
@[inherit_doc] infixr:35 unicode(" ∧ ", " /\\ ") => And

-- Init/Notation.lean:405-405
@[inherit_doc] infixr:30 unicode(" ∨ ", " \\/ ") => Or

-- Init/Notation.lean:406-406
@[inherit_doc] notation:max "¬" p:40 => Not p

-- Init/Notation.lean:412-412
@[inherit_doc] infixl:35 " && " => and

-- Init/Notation.lean:413-413
@[inherit_doc] infixl:30 " || " => or

-- Init/Notation.lean:414-414
@[inherit_doc] notation:max "!" b:40 => not b

-- Init/Notation.lean:420-420
@[inherit_doc] notation:50 a:50 " ∈ " b:50 => Membership.mem b a

-- Init/Notation.lean:422-422
notation:50 a:50 " ∉ " b:50 => ¬ (a ∈ b)

-- Init/Notation.lean:427-427
@[inherit_doc] infixr:67 " :: " => List.cons

-- Init/Notation.lean:428-428
@[inherit_doc] infixr:100 " <$> " => Functor.map

-- Init/Notation.lean:429-429
@[inherit_doc] infixl:55  " >>= " => Bind.bind

-- Init/Notation.lean:430-430
@[inherit_doc HOrElse.hOrElse]   syntax:20 term:21 " <|> " term:20 : term

-- Init/Notation.lean:431-431
@[inherit_doc HAndThen.hAndThen] syntax:60 term:61 " >> " term:60 : term

-- Init/Notation.lean:432-432
@[inherit_doc Seq.seq]           syntax:60 term:60 " <*> " term:61 : term

-- Init/Notation.lean:433-433
@[inherit_doc SeqLeft.seqLeft]   syntax:60 term:60 " <* " term:61 : term

-- Init/Notation.lean:434-434
@[inherit_doc SeqRight.seqRight] syntax:60 term:60 " *> " term:61 : term

-- Init/Notation.lean:470-472
@[inherit_doc dite] syntax (name := termDepIfThenElse)
  ppRealGroup(ppRealFill(ppIndent("if " Lean.binderIdent " : " term " then") ppSpace term)
    ppDedent(ppSpace) ppRealFill("else " term)) : term

-- Init/Notation.lean:485-487
@[inherit_doc ite] syntax (name := termIfThenElse)
  ppRealGroup(ppRealFill(ppIndent("if " term " then") ppSpace term)
    ppDedent(ppSpace) ppRealFill("else " term)) : term

-- Init/Notation.lean:507-509
syntax (name := termIfLet)
  ppRealGroup(ppRealFill(ppIndent("if " "let " term " := " term " then") ppSpace term)
    ppDedent(ppSpace) ppRealFill("else " term)) : term

-- Init/Notation.lean:515-517
@[inherit_doc cond] syntax (name := boolIfThenElse)
  ppRealGroup(ppRealFill(ppIndent("bif " term " then") ppSpace term)
    ppDedent(ppSpace) ppRealFill("else " term)) : term

-- Init/Notation.lean:528-528
syntax:min term " <| " term:min : term

-- Init/Notation.lean:552-552
syntax:min term " |> " term:min1 : term

-- Init/Notation.lean:564-564
syntax:min term atomic(" $" ws) term:min : term

-- Init/Notation.lean:583-583
@[inherit_doc Subtype] syntax "{ " withoutPosition(ident (" : " term)? " // " term) " }" : term

-- Init/Notation.lean:596-596
macro "without_expected_type " x:term : term => `(let aux := $x; aux)

namespace Lean
-- Init/Notation.lean:606-606
syntax (name := byElab) "by_elab " doSeq : term

-- Init/Notation.lean:618-618
scoped syntax (name := withAnnotateTerm) "with_annotate_term " rawStx ppSpace term : term

-- Init/Notation.lean:621-621
syntax (name := modCast) "mod_cast " term : term

-- Init/Notation.lean:748-748
syntax (name := includeStr) "include_str " term : term

end Lean

-- Init/NotationExtra.lean:89-89
macro "∃" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``Exists xs b

-- Init/NotationExtra.lean:90-90
macro "exists" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``Exists xs b

-- Init/NotationExtra.lean:91-91
macro "Σ" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``Sigma xs b

-- Init/NotationExtra.lean:92-92
macro "Σ'" xs:explicitBinders ", " b:term : term => expandExplicitBinders ``PSigma xs b

-- Init/NotationExtra.lean:93-93
macro:35 xs:bracketedExplicitBinders " × " b:term:35  : term => expandBracketedBinders ``Sigma xs b

-- Init/NotationExtra.lean:94-94
macro:35 xs:bracketedExplicitBinders " ×' " b:term:35 : term => expandBracketedBinders ``PSigma xs b

namespace Lean
-- Init/NotationExtra.lean:139-139
syntax (name := calc) "calc" calcSteps : term

-- Init/NotationExtra.lean:320-321
macro:50 e:term:51 " matches " p:sepBy1(term:51, " | ") : term =>
  `(((match $e:term with | $[$p:term]|* => true | _ => false) : Bool))

end Lean

-- Init/NotationExtra.lean:335-335
syntax "{" withPosition(term),+ "}" : term

-- Init/System/IO.lean:1971-1971
syntax "println! " (interpolatedStr(term) <|> term) : term

namespace Lean.Parser.Tactic
-- Init/Tactics.lean:1890-1891
macro (name := showTermElab) tk:"show_term " t:term : term =>
  `(term| no_implicit_lambda% (show_term_elab%$tk $t))

-- Init/Tactics.lean:1897-1897
macro (name := by?) tk:"by?" t:tacticSeq : term => `(show_term%$tk by%$tk $t)

end Lean.Parser.Tactic

-- Init/Tactics.lean:2737-2737
syntax "‹" withoutPosition(term) "›" : term

-- Init/Tactics.lean:2802-2802
syntax (name := Lean.Parser.Syntax.exact?) "exact?%" : term

-- Init/Try.lean:90-90
macro "∎" : term => `(by try? (wrapWithBy := true))

namespace Std.Do
-- Std/Do/PostCond.lean:262-263
@[inherit_doc ExceptConds.imp]
infixr:25 " →ₑ " => ExceptConds.imp

end Std.Do

namespace Lean.Json
-- Lean/Data/Json/Elab.lean:58-58
syntax "json% " json : term

end Lean.Json

namespace Lean
-- Lean/Exception.lean:264-264
syntax "throwError " (interpolatedStr(term) <|> term) : term

-- Lean/Exception.lean:272-272
syntax "throwErrorAt " term:max ppSpace (interpolatedStr(term) <|> term) : term

-- Lean/Message.lean:856-856
syntax:max "m!" interpolatedStr(term) : term

-- Lean/Parser/Extra.lean:329-329
syntax "register_parser_alias " group("(" &"kind" " := " term ") ")? (str ppSpace)? ident (ppSpace colGt term)? : term

end Lean
