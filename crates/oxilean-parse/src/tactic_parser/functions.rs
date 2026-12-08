//! Tests of [`TacticParser`](super::TacticParser) and the semantic view
//! [`TacticExpr`](super::TacticExpr), on lexed text.

#[cfg(test)]
mod tests {
    use crate::tactic_parser::*;
    use crate::Lexer;

    /// The view of the tactic sequence `src`.
    fn parse(src: &str) -> TacticExpr {
        let tokens = Lexer::new(src).tokenize();
        let mut parser = TacticParser::new(&tokens);
        parser.parse().expect("parsing should succeed")
    }
    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn test_parse_basic_tactic() {
        assert_eq!(parse("intro"), TacticExpr::Intro(Vec::new()));
    }
    #[test]
    fn test_parse_tactic_with_args() {
        // An unknown tactic keeps every argument; a bracket group is one argument.
        assert_eq!(
            parse("custom (foo)"),
            TacticExpr::WithArgs("custom".to_string(), strings(&["(foo)"]))
        );
    }
    #[test]
    fn test_parse_repeat() {
        match parse("repeat assumption") {
            TacticExpr::Repeat(inner) => assert_eq!(*inner, TacticExpr::Assumption),
            other => panic!("expected Repeat, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_try() {
        match parse("try trivial") {
            TacticExpr::Try(inner) => assert_eq!(*inner, TacticExpr::Trivial),
            other => panic!("expected Try, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_seq() {
        match parse("omega; ring") {
            TacticExpr::Seq(left, right) => {
                assert_eq!(*left, TacticExpr::Omega);
                assert_eq!(*right, TacticExpr::Ring);
            }
            other => panic!("expected Seq, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_intro_with_names() {
        assert_eq!(
            parse("intro x y z"),
            TacticExpr::Intro(strings(&["x", "y", "z"]))
        );
    }
    #[test]
    fn test_parse_intro_no_names() {
        assert_eq!(parse("intro"), TacticExpr::Intro(vec![]));
    }
    #[test]
    fn test_parse_apply() {
        assert_eq!(
            parse("apply Nat.add_comm"),
            TacticExpr::Apply("Nat.add_comm".to_string())
        );
    }
    #[test]
    fn test_parse_exact() {
        assert_eq!(parse("exact rfl"), TacticExpr::Exact("rfl".to_string()));
    }
    #[test]
    fn test_parse_rewrite_single() {
        match parse("rewrite [add_comm]") {
            TacticExpr::Rewrite(rules) => {
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].lemma, "add_comm");
                assert!(!rules[0].reverse);
            }
            other => panic!("expected Rewrite, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_rewrite_reverse() {
        match parse("rw [<- mul_comm]") {
            TacticExpr::Rewrite(rules) => {
                assert_eq!(rules.len(), 1);
                assert_eq!(rules[0].lemma, "mul_comm");
                assert!(rules[0].reverse);
            }
            other => panic!("expected Rewrite, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_rewrite_multiple() {
        match parse("rw [add_comm, ← mul_assoc]") {
            TacticExpr::Rewrite(rules) => {
                assert_eq!(rules.len(), 2);
                assert_eq!(rules[0].lemma, "add_comm");
                assert!(!rules[0].reverse);
                assert_eq!(rules[1].lemma, "mul_assoc");
                assert!(rules[1].reverse);
            }
            other => panic!("expected Rewrite, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_simp_basic() {
        assert_eq!(
            parse("simp"),
            TacticExpr::Simp(SimpArgs {
                only: false,
                lemmas: vec![],
                config: vec![],
            })
        );
    }
    #[test]
    fn test_parse_simp_only_with_lemmas() {
        match parse("simp only [add_zero, mul_one]") {
            TacticExpr::Simp(args) => {
                assert!(args.only);
                assert_eq!(args.lemmas, strings(&["add_zero", "mul_one"]));
            }
            other => panic!("expected Simp, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_simp_star() {
        match parse("simp [*]") {
            TacticExpr::Simp(args) => {
                assert!(!args.only);
                assert_eq!(args.lemmas, strings(&["*"]));
            }
            other => panic!("expected Simp, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_cases_no_arms() {
        assert_eq!(parse("cases h"), TacticExpr::Cases("h".to_string(), vec![]));
    }
    #[test]
    fn test_parse_cases_with_arms() {
        match parse("cases h with | zero => rfl | succ n => omega") {
            TacticExpr::Cases(target, arms) => {
                assert_eq!(target, "h");
                assert_eq!(arms.len(), 2);
                assert_eq!(arms[0].name, "zero");
                assert!(arms[0].bindings.is_empty());
                assert_eq!(arms[0].tactic, TacticExpr::Rfl);
                assert_eq!(arms[1].name, "succ");
                assert_eq!(arms[1].bindings, strings(&["n"]));
                assert_eq!(arms[1].tactic, TacticExpr::Omega);
            }
            other => panic!("expected Cases, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_induction_with_arms() {
        match parse("induction n with\n| zero => rfl\n| succ k ih => assumption") {
            TacticExpr::Induction(target, arms) => {
                assert_eq!(target, "n");
                assert_eq!(arms.len(), 2);
                assert_eq!(arms[1].name, "succ");
                assert_eq!(arms[1].bindings, strings(&["k", "ih"]));
                assert_eq!(arms[1].tactic, TacticExpr::Assumption);
            }
            other => panic!("expected Induction, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_have() {
        // `have h : T := e` takes a term: its body is `exact e` (`trivial` is a term here).
        match parse("have h : Nat := trivial") {
            TacticExpr::Have(name, ty, body) => {
                assert_eq!(name, "h");
                assert_eq!(ty, Some("Nat".to_string()));
                assert_eq!(*body, TacticExpr::Exact("trivial".to_string()));
            }
            other => panic!("expected Have, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_let() {
        assert_eq!(
            parse("let x := foo"),
            TacticExpr::Let("x".to_string(), "foo".to_string())
        );
    }
    #[test]
    fn test_parse_show() {
        assert_eq!(parse("show Nat"), TacticExpr::Show("Nat".to_string()));
    }
    #[test]
    fn test_parse_omega() {
        assert_eq!(parse("omega"), TacticExpr::Omega);
    }
    #[test]
    fn test_parse_ring() {
        assert_eq!(parse("ring"), TacticExpr::Ring);
    }
    #[test]
    fn test_parse_decide() {
        assert_eq!(parse("decide"), TacticExpr::Decide);
    }
    #[test]
    fn test_parse_norm_num() {
        assert_eq!(parse("norm_num"), TacticExpr::NormNum);
    }
    #[test]
    fn test_parse_constructor() {
        assert_eq!(parse("constructor"), TacticExpr::Constructor);
    }
    #[test]
    fn test_parse_left_right() {
        assert_eq!(parse("left"), TacticExpr::Left);
        assert_eq!(parse("right"), TacticExpr::Right);
    }
    #[test]
    fn test_parse_existsi() {
        assert_eq!(parse("existsi 42"), TacticExpr::Existsi("42".to_string()));
    }
    #[test]
    fn test_parse_clear() {
        assert_eq!(
            parse("clear h1 h2"),
            TacticExpr::Clear(strings(&["h1", "h2"]))
        );
    }
    #[test]
    fn test_parse_revert() {
        assert_eq!(
            parse("revert x y"),
            TacticExpr::Revert(strings(&["x", "y"]))
        );
    }
    #[test]
    fn test_parse_subst() {
        assert_eq!(parse("subst h"), TacticExpr::Subst("h".to_string()));
    }
    #[test]
    fn test_parse_contradiction() {
        assert_eq!(parse("contradiction"), TacticExpr::Contradiction);
    }
    #[test]
    fn test_parse_exfalso() {
        assert_eq!(parse("exfalso"), TacticExpr::Exfalso);
    }
    #[test]
    fn test_parse_by_contra_with_name() {
        assert_eq!(
            parse("by_contra h"),
            TacticExpr::ByContra(Some("h".to_string()))
        );
    }
    #[test]
    fn test_parse_by_contra_no_name() {
        assert_eq!(parse("by_contra"), TacticExpr::ByContra(None));
    }
    #[test]
    fn test_parse_assumption() {
        assert_eq!(parse("assumption"), TacticExpr::Assumption);
    }
    #[test]
    fn test_parse_trivial() {
        assert_eq!(parse("trivial"), TacticExpr::Trivial);
    }
    #[test]
    fn test_parse_rfl() {
        assert_eq!(parse("rfl"), TacticExpr::Rfl);
    }
    #[test]
    fn test_parse_block() {
        // `{ t₁; t₂ }`: one entry per tactic.
        assert_eq!(
            parse("{ omega; ring }"),
            TacticExpr::Block(vec![TacticExpr::Omega, TacticExpr::Ring])
        );
    }
    #[test]
    fn test_parse_by_block() {
        let tokens = Lexer::new("by { rfl }").tokenize();
        let mut parser = TacticParser::new(&tokens);
        let result = parser.parse_by_block().expect("a by block");
        assert_eq!(result, TacticExpr::Block(vec![TacticExpr::Rfl]));
    }
    #[test]
    fn test_parse_by_single() {
        let tokens = Lexer::new("by rfl").tokenize();
        let mut parser = TacticParser::new(&tokens);
        let result = parser.parse_by_block().expect("a by block");
        assert_eq!(result, TacticExpr::Rfl);
    }
    #[test]
    fn test_parse_conv_lhs() {
        match parse("conv_lhs => ring") {
            TacticExpr::Conv(side, inner) => {
                assert_eq!(side, ConvSide::Lhs);
                assert_eq!(*inner, TacticExpr::Ring);
            }
            other => panic!("expected Conv, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_conv_rhs() {
        match parse("conv_rhs => ring") {
            TacticExpr::Conv(side, inner) => {
                assert_eq!(side, ConvSide::Rhs);
                assert_eq!(*inner, TacticExpr::Ring);
            }
            other => panic!("expected Conv, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_conv_with_side() {
        // Lean has no `conv lhs => …`; the side is the first conversion: `conv => lhs; …`.
        match parse("conv => lhs; ring") {
            TacticExpr::Conv(side, inner) => {
                assert_eq!(side, ConvSide::Lhs);
                assert_eq!(*inner, TacticExpr::Ring);
            }
            other => panic!("expected Conv, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_seq_of_structured() {
        match parse("intro x; apply foo; rfl") {
            TacticExpr::Seq(left, right) => {
                assert_eq!(*right, TacticExpr::Rfl);
                match *left {
                    TacticExpr::Seq(left2, right2) => {
                        assert_eq!(*left2, TacticExpr::Intro(strings(&["x"])));
                        assert_eq!(*right2, TacticExpr::Apply("foo".to_string()));
                    }
                    other => panic!("expected inner Seq, got {other:?}"),
                }
            }
            other => panic!("expected Seq, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_try_structured() {
        match parse("try omega") {
            TacticExpr::Try(inner) => assert_eq!(*inner, TacticExpr::Omega),
            other => panic!("expected Try, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_repeat_structured() {
        match parse("repeat constructor") {
            TacticExpr::Repeat(inner) => assert_eq!(*inner, TacticExpr::Constructor),
            other => panic!("expected Repeat, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_focus() {
        // Lean's way to focus goal 2: `on_goal 2 => tacs` (there is no `focus 2 tacs`).
        match parse("on_goal 2 => ring") {
            TacticExpr::Focus(n, inner) => {
                assert_eq!(n, 2);
                assert_eq!(*inner, TacticExpr::Ring);
            }
            other => panic!("expected Focus, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_suffices() {
        // Lean's `sufficesDecl`: without `h :` the term after `suffices` is the type and the
        // hypothesis is `this`.
        match parse("suffices h by assumption") {
            TacticExpr::Suffices(name, ty, body) => {
                assert_eq!(name, "this");
                assert_eq!(ty, Some("h".to_string()));
                assert_eq!(*body, TacticExpr::Assumption);
            }
            other => panic!("expected Suffices, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_empty_rewrite() {
        match parse("rw []") {
            TacticExpr::Rewrite(rules) => assert!(rules.is_empty()),
            other => panic!("expected Rewrite, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_use_alias() {
        assert_eq!(
            parse("use witness"),
            TacticExpr::Existsi("witness".to_string())
        );
    }
    #[test]
    fn test_rewrite_rule_equality() {
        let r1 = RewriteRule {
            lemma: "foo".to_string(),
            reverse: false,
        };
        let r2 = RewriteRule {
            lemma: "foo".to_string(),
            reverse: true,
        };
        assert_ne!(r1, r2);
    }
    #[test]
    fn test_simp_args_equality() {
        let a1 = SimpArgs {
            only: true,
            lemmas: vec!["a".to_string()],
            config: vec![],
        };
        let a2 = SimpArgs {
            only: false,
            lemmas: vec!["a".to_string()],
            config: vec![],
        };
        assert_ne!(a1, a2);
    }
    #[test]
    fn test_case_arm_equality() {
        let arm = CaseArm {
            name: "zero".to_string(),
            bindings: vec![],
            tactic: TacticExpr::Rfl,
        };
        let arm2 = CaseArm {
            name: "zero".to_string(),
            bindings: vec![],
            tactic: TacticExpr::Rfl,
        };
        assert_eq!(arm, arm2);
    }
    #[test]
    fn test_conv_side_equality() {
        assert_ne!(ConvSide::Lhs, ConvSide::Rhs);
        assert_eq!(ConvSide::Lhs, ConvSide::Lhs);
    }
    #[test]
    fn test_parse_all_goals_combinator() {
        // `<;>` (lexed `<` `;` `>`): `rfl` runs on every goal `intro` leaves.
        assert_eq!(
            parse("intro <;> rfl"),
            TacticExpr::AllGoals(
                Box::new(TacticExpr::Intro(vec![])),
                Box::new(TacticExpr::Rfl)
            )
        );
    }
    #[test]
    fn test_parse_intros() {
        assert_eq!(
            parse("intros x y z"),
            TacticExpr::Intros(strings(&["x", "y", "z"]))
        );
    }
    #[test]
    fn test_parse_intros_empty() {
        assert_eq!(parse("intros"), TacticExpr::Intros(vec![]));
    }
    #[test]
    fn test_parse_generalize() {
        assert_eq!(
            parse("generalize h : n = m"),
            TacticExpr::Generalize("h".to_string(), "n = m".to_string())
        );
    }
    #[test]
    fn test_parse_obtain() {
        match parse("obtain h := rfl") {
            TacticExpr::Obtain(name, body) => {
                assert_eq!(name, "h");
                assert_eq!(*body, TacticExpr::Exact("rfl".to_string()));
            }
            other => panic!("expected Obtain, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_rcases() {
        match parse("rcases h with zero") {
            TacticExpr::Rcases(target, patterns) => {
                assert_eq!(target, "h");
                assert_eq!(patterns, strings(&["zero"]));
            }
            other => panic!("expected Rcases, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_tauto() {
        assert_eq!(parse("tauto"), TacticExpr::Tauto);
    }
    #[test]
    fn test_parse_ac_rfl() {
        assert_eq!(parse("ac_rfl"), TacticExpr::AcRfl);
    }
    #[test]
    fn test_first_tactic_single() {
        assert_eq!(
            parse("first | omega"),
            TacticExpr::First(vec![TacticExpr::Omega])
        );
    }
    #[test]
    fn test_custom_tactic_structure() {
        let custom = CustomTactic {
            name: "my_tactic".to_string(),
            params: vec!["x".to_string(), "y".to_string()],
            body: "simp".to_string(),
        };
        assert_eq!(custom.name, "my_tactic");
        assert_eq!(custom.params.len(), 2);
    }
    #[test]
    fn test_tactic_location_structure() {
        let loc = TacticLocation {
            line: 42,
            column: 10,
            name: "omega".to_string(),
        };
        assert_eq!(loc.line, 42);
        assert_eq!(loc.column, 10);
        assert_eq!(loc.name, "omega");
    }
    #[test]
    fn test_parse_seq_with_all_goals() {
        // Tactics on their own lines in one column are a sequence, as with `;`.
        assert_eq!(
            parse("omega\nring"),
            TacticExpr::Seq(Box::new(TacticExpr::Omega), Box::new(TacticExpr::Ring))
        );
    }
    #[test]
    fn test_parse_apply_with_multiple_names() {
        // `apply` takes a term: `Nat add_comm` is one application.
        assert_eq!(
            parse("apply Nat add_comm"),
            TacticExpr::Apply("Nat add_comm".to_string())
        );
    }
    #[test]
    fn test_parse_repeat_with_apply() {
        match parse("repeat apply Nat.succ") {
            TacticExpr::Repeat(inner) => {
                assert_eq!(*inner, TacticExpr::Apply("Nat.succ".to_string()));
            }
            other => panic!("expected Repeat, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_try_with_omega() {
        match parse("try omega") {
            TacticExpr::Try(inner) => assert_eq!(*inner, TacticExpr::Omega),
            other => panic!("expected Try, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_rewrite_with_multiple_lemmas() {
        match parse("rw [lem1, lem2, lem3]") {
            TacticExpr::Rewrite(rules) => {
                let lemmas: Vec<&str> = rules.iter().map(|r| r.lemma.as_str()).collect();
                assert_eq!(lemmas, vec!["lem1", "lem2", "lem3"]);
            }
            other => panic!("expected Rewrite, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_simp_with_negation() {
        match parse("simp [-lemma]") {
            TacticExpr::Simp(args) => {
                assert_eq!(args.lemmas, strings(&["-lemma"]));
            }
            other => panic!("expected Simp, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_cases_multiple_arms() {
        match parse("cases n with\n| zero => rfl\n| succ k => assumption\n| other => trivial") {
            TacticExpr::Cases(_, arms) => {
                let names: Vec<&str> = arms.iter().map(|a| a.name.as_str()).collect();
                assert_eq!(names, vec!["zero", "succ", "other"]);
            }
            other => panic!("expected Cases, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_induction_base_and_step() {
        match parse("induction n with\n| zero => rfl\n| succ k ih => simp") {
            TacticExpr::Induction(target, arms) => {
                assert_eq!(target, "n");
                assert_eq!(arms.len(), 2);
                assert_eq!(arms[1].bindings.len(), 2);
            }
            other => panic!("expected Induction, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_have_with_by() {
        match parse("have h : P := by assumption") {
            TacticExpr::Have(name, ty, body) => {
                assert_eq!(name, "h");
                assert_eq!(ty, Some("P".to_string()));
                assert_eq!(*body, TacticExpr::Assumption);
            }
            other => panic!("expected Have, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_calc_multiple_steps() {
        match parse("calc a = e1 := by rfl\n  _ = e2 := by simp") {
            TacticExpr::Calc(steps) => {
                assert_eq!(steps.len(), 2);
                assert_eq!(steps[0].lhs, "a");
                assert_eq!(steps[0].relation, "=");
                assert_eq!(steps[0].rhs, "e1");
                assert_eq!(steps[0].justification, TacticExpr::Rfl);
                assert_eq!(steps[1].lhs, "_");
                assert_eq!(steps[1].rhs, "e2");
            }
            other => panic!("expected Calc, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_conv_complex() {
        // The conversion ends at the line break before `ring` (a column left of it).
        match parse("conv_lhs => simp\nring") {
            TacticExpr::Seq(left, right) => {
                match *left {
                    TacticExpr::Conv(side, ref inner) => {
                        assert_eq!(side, ConvSide::Lhs);
                        assert!(matches!(**inner, TacticExpr::Simp(_)));
                    }
                    ref other => panic!("expected Conv in left of Seq, got {other:?}"),
                }
                assert_eq!(*right, TacticExpr::Ring);
            }
            other => panic!("expected Seq(Conv(...), Ring), got {other:?}"),
        }
    }
    #[test]
    fn test_parse_clear_multiple() {
        match parse("clear h1 h2 h3") {
            TacticExpr::Clear(names) => assert_eq!(names.len(), 3),
            other => panic!("expected Clear, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_revert_multiple() {
        match parse("revert x y z") {
            TacticExpr::Revert(names) => assert_eq!(names.len(), 3),
            other => panic!("expected Revert, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_by_contra_full() {
        match parse("by_contra h") {
            TacticExpr::ByContra(Some(name)) => assert_eq!(name, "h"),
            other => panic!("expected ByContra with name, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_block_nested() {
        assert_eq!(
            parse("{ intro x; { apply foo; rfl } }"),
            TacticExpr::Block(vec![
                TacticExpr::Intro(strings(&["x"])),
                TacticExpr::Block(vec![TacticExpr::Apply("foo".to_string()), TacticExpr::Rfl]),
            ])
        );
    }
    #[test]
    fn test_parse_intros_with_underscore() {
        match parse("intros x _ y") {
            TacticExpr::Intros(names) => {
                assert_eq!(names.len(), 3);
                assert_eq!(names[1], "_");
            }
            other => panic!("expected Intros, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_constructor_nullary() {
        assert_eq!(parse("constructor"), TacticExpr::Constructor);
    }
    #[test]
    fn test_parse_left_right_pair() {
        assert_eq!(
            parse("left\nright"),
            TacticExpr::Seq(Box::new(TacticExpr::Left), Box::new(TacticExpr::Right))
        );
    }
    #[test]
    fn test_rewrite_rule_reverse_flag() {
        let rule_fwd = RewriteRule {
            lemma: "add_comm".to_string(),
            reverse: false,
        };
        let rule_rev = RewriteRule {
            lemma: "add_comm".to_string(),
            reverse: true,
        };
        assert_ne!(rule_fwd, rule_rev);
    }
    #[test]
    fn test_simp_args_only_flag() {
        let simp1 = SimpArgs {
            only: true,
            lemmas: vec![],
            config: vec![],
        };
        let simp2 = SimpArgs {
            only: false,
            lemmas: vec![],
            config: vec![],
        };
        assert_ne!(simp1, simp2);
    }
    #[test]
    fn test_case_arm_with_bindings() {
        let arm = CaseArm {
            name: "succ".to_string(),
            bindings: vec!["n".to_string(), "ih".to_string()],
            tactic: TacticExpr::Assumption,
        };
        assert_eq!(arm.bindings.len(), 2);
    }
    #[test]
    fn test_calc_step_relation_symbols() {
        let step_eq = CalcStep {
            lhs: "_".to_string(),
            relation: "=".to_string(),
            rhs: "e2".to_string(),
            justification: TacticExpr::Rfl,
        };
        let step_lt = CalcStep {
            lhs: "_".to_string(),
            relation: "<".to_string(),
            rhs: "n".to_string(),
            justification: TacticExpr::Omega,
        };
        assert_eq!(step_eq.relation, "=");
        assert_eq!(step_lt.relation, "<");
        match parse("calc a ≤ b := h₁\n  _ < c := by omega") {
            TacticExpr::Calc(steps) => {
                let rels: Vec<&str> = steps.iter().map(|s| s.relation.as_str()).collect();
                assert_eq!(rels, vec!["≤", "<"]);
                assert_eq!(steps[0].justification, TacticExpr::Exact("h₁".to_string()));
                assert_eq!(steps[1].justification, TacticExpr::Omega);
            }
            other => panic!("expected Calc, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_focus_with_goal_number() {
        match parse("on_goal 3 => assumption") {
            TacticExpr::Focus(n, inner) => {
                assert_eq!(n, 3);
                assert_eq!(*inner, TacticExpr::Assumption);
            }
            other => panic!("expected Focus, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_all_combinator() {
        match parse("all_goals rfl") {
            TacticExpr::All(inner) => assert_eq!(*inner, TacticExpr::Rfl),
            other => panic!("expected All, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_any_combinator() {
        match parse("any_goals trivial") {
            TacticExpr::Any(inner) => assert_eq!(*inner, TacticExpr::Trivial),
            other => panic!("expected Any, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_suffices_with_type() {
        match parse("suffices h : Q by assumption") {
            TacticExpr::Suffices(name, ty, body) => {
                assert_eq!(name, "h");
                assert_eq!(ty, Some("Q".to_string()));
                assert_eq!(*body, TacticExpr::Assumption);
            }
            other => panic!("expected Suffices, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_show_goal() {
        match parse("show Nat") {
            TacticExpr::Show(ty) => assert_eq!(ty, "Nat"),
            other => panic!("expected Show, got {other:?}"),
        }
    }
    #[test]
    fn test_parse_decision_tactics() {
        assert_eq!(parse("decide"), TacticExpr::Decide);
        assert_eq!(parse("norm_num"), TacticExpr::NormNum);
    }
    #[test]
    fn test_parse_let_in_tactic() {
        assert_eq!(
            parse("let x := 42"),
            TacticExpr::Let("x".to_string(), "42".to_string())
        );
    }
    #[test]
    fn test_parse_existsi_witness() {
        match parse("existsi witness_expr") {
            TacticExpr::Existsi(witness) => assert_eq!(witness, "witness_expr"),
            other => panic!("expected Existsi, got {other:?}"),
        }
    }
    #[test]
    fn test_generalize_expr_simple() {
        match parse("generalize h : m = k") {
            TacticExpr::Generalize(name, expr) => {
                assert_eq!(name, "h");
                assert_eq!(expr, "m = k");
            }
            other => panic!("expected Generalize, got {other:?}"),
        }
    }
    #[test]
    fn test_obtain_simple_pattern() {
        match parse("obtain ⟨x, hx⟩ := h") {
            TacticExpr::Obtain(pattern, body) => {
                assert_eq!(pattern, "⟨x, hx⟩");
                assert_eq!(*body, TacticExpr::Exact("h".to_string()));
            }
            other => panic!("expected Obtain, got {other:?}"),
        }
    }
    #[test]
    fn test_rcases_pattern_destructuring() {
        match parse("rcases h with ⟨a, b⟩ | c") {
            TacticExpr::Rcases(target, patterns) => {
                assert_eq!(target, "h");
                assert_eq!(patterns, strings(&["⟨a, b⟩", "c"]));
            }
            other => panic!("expected Rcases, got {other:?}"),
        }
    }
    #[test]
    fn test_first_list_alternatives() {
        assert_eq!(
            parse("first | omega | ring"),
            TacticExpr::First(vec![TacticExpr::Omega, TacticExpr::Ring])
        );
    }
    #[test]
    fn test_tauto_propositional_solver() {
        assert_eq!(parse("tauto"), TacticExpr::Tauto);
    }
    #[test]
    fn test_ac_rfl_associative_commutative() {
        assert_eq!(parse("ac_rfl"), TacticExpr::AcRfl);
    }
    #[test]
    fn test_custom_tactic_parameters() {
        let custom = CustomTactic {
            name: "my_solver".to_string(),
            params: vec!["strategy".to_string(), "depth".to_string()],
            body: "omega".to_string(),
        };
        assert_eq!(custom.params.len(), 2);
        assert_eq!(custom.params[0], "strategy");
    }
    #[test]
    fn test_tactic_location_line_column() {
        let tokens = Lexer::new("intro h\nsimp at h\n· exact h").tokenize();
        let mut parser = TacticParser::new(&tokens);
        let view = parser.parse_located().expect("located view");
        let mut found = Vec::new();
        collect_locations(&view, &mut found);
        assert_eq!(
            found,
            vec![
                (1, 1, "intro".to_string()),
                (2, 1, "simp".to_string()),
                (3, 1, "·".to_string()),
                (3, 3, "exact".to_string()),
            ]
        );
        assert_eq!(
            view.strip_locations(),
            TacticExpr::Seq(
                Box::new(TacticExpr::Seq(
                    Box::new(TacticExpr::Intro(strings(&["h"]))),
                    Box::new(TacticExpr::WithArgs(
                        "simp".to_string(),
                        strings(&["at", "h"])
                    ))
                )),
                Box::new(TacticExpr::Focus(
                    1,
                    Box::new(TacticExpr::Exact("h".to_string()))
                ))
            )
        );
    }
    /// `(line, column, name)` of every located tactic, in order.
    fn collect_locations(view: &TacticExpr, out: &mut Vec<(usize, usize, String)>) {
        match view {
            TacticExpr::Located(inner, loc) => {
                out.push((loc.line, loc.column, loc.name.clone()));
                collect_locations(inner, out);
            }
            TacticExpr::Seq(a, b) | TacticExpr::AllGoals(a, b) => {
                collect_locations(a, out);
                collect_locations(b, out);
            }
            TacticExpr::Focus(_, a)
            | TacticExpr::Try(a)
            | TacticExpr::Repeat(a)
            | TacticExpr::All(a)
            | TacticExpr::Any(a)
            | TacticExpr::Next(_, a)
            | TacticExpr::Case { body: a, .. } => collect_locations(a, out),
            TacticExpr::First(v) | TacticExpr::Block(v) => {
                for e in v {
                    collect_locations(e, out);
                }
            }
            _ => {}
        }
    }
    #[test]
    fn test_parse_alternative_combinator() {
        // Lean 4.37 has no tactic-level `<|>` (probe p08 of tui-1a, gk09 of the gatekeeper:
        // "unexpected token '<|>'; expected command"): after a tactic without arguments it
        // ends the tactic (GK-M04); the rest is not part of the tactic.
        assert_eq!(parse("omega <|> ring"), TacticExpr::Omega);
    }
    #[test]
    fn test_parse_simp_with_config() {
        match parse("simp (config := { arith := true }) [lem]") {
            TacticExpr::Simp(args) => {
                assert_eq!(args.config, vec![("arith".to_string(), "true".to_string())]);
                assert_eq!(args.lemmas, strings(&["lem"]));
            }
            other => panic!("expected Simp, got {other:?}"),
        }
    }
    #[test]
    fn test_view_keeps_what_a_variant_cannot_hold() {
        // `rw … at h` has no place in `Rewrite`: every argument is kept.
        assert_eq!(
            parse("rw [h] at h'"),
            TacticExpr::WithArgs("rw".to_string(), strings(&["[h]", "at", "h'"]))
        );
        assert_eq!(
            parse("simp at h"),
            TacticExpr::WithArgs("simp".to_string(), strings(&["at", "h"]))
        );
        assert_eq!(
            parse("induction n using Nat.strong_induction_on"),
            TacticExpr::WithArgs(
                "induction".to_string(),
                strings(&["n", "using", "Nat.strong_induction_on"])
            )
        );
    }
    #[test]
    fn test_case_next_and_cdot_views() {
        let src = "constructor\n· exact hp\ncase right => exact hq\nnext h => simp [h]";
        match parse(src) {
            TacticExpr::Seq(left, next) => {
                assert_eq!(
                    *next,
                    TacticExpr::Next(
                        strings(&["h"]),
                        Box::new(TacticExpr::Simp(SimpArgs {
                            only: false,
                            lemmas: strings(&["h"]),
                            config: vec![],
                        }))
                    )
                );
                match *left {
                    TacticExpr::Seq(left2, case) => {
                        assert_eq!(
                            *case,
                            TacticExpr::Case {
                                primed: false,
                                tags: strings(&["right"]),
                                body: Box::new(TacticExpr::Exact("hq".to_string())),
                            }
                        );
                        assert_eq!(
                            *left2,
                            TacticExpr::Seq(
                                Box::new(TacticExpr::Constructor),
                                Box::new(TacticExpr::Focus(
                                    1,
                                    Box::new(TacticExpr::Exact("hp".to_string()))
                                ))
                            )
                        );
                    }
                    other => panic!("expected Seq, got {other:?}"),
                }
            }
            other => panic!("expected Seq, got {other:?}"),
        }
    }
    #[test]
    fn test_parser_position_and_tree_match_the_block_parser() {
        // The facade runs the term parser's tactic-block parser: same tactics, same spans.
        let src = "by\n  intro h\n  cases h with\n  | inl a => exact a\n  | inr b => exact b\n";
        let tokens = Lexer::new(src).tokenize();
        let mut parser = TacticParser::new(&tokens);
        let block = parser.parse_block_tree().expect("block");
        assert_eq!(
            parser.position(),
            tokens.len() - 1,
            "stops at the end of input"
        );
        let direct = TacticBlock::parse(src).expect("block from source");
        let spans = |b: &TacticBlock| -> Vec<(usize, usize, String)> {
            b.tactics()
                .iter()
                .map(|w| {
                    (
                        w.node.span.start,
                        w.node.span.end,
                        w.node.name().to_string(),
                    )
                })
                .collect()
        };
        assert_eq!(spans(&block), spans(&direct));
        assert_eq!(spans(&block).len(), 4);
    }
}
