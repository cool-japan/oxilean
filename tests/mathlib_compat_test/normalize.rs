//! Auto-generated module
//!
//! 🤖 Generated with [SplitRS](https://github.com/cool-japan/splitrs)

use super::normalize_2::{
    normalize_big_prod_sum, normalize_default_binder_values, normalize_exists_quantifier,
    normalize_exists_unique, normalize_fun_bare_binders, normalize_inline_by,
    normalize_lean_method_names, normalize_subtype_braces, parenthesize_bare_forall_binders,
    parenthesize_dot_exprs, replace_proof_with_sorry, strip_attributes, strip_explicit_at_prefix,
    strip_universe_annotations, strip_where_block,
};
use super::normalize_3::{
    normalize_dfinsupp_type, normalize_fun_comma_lambda, normalize_head_binders,
    normalize_list_literal_in_type, normalize_sigma_in_binders, strip_term_type_ascriptions,
    strip_tick_subscript,
};
use super::normalize_bars::{
    brace_literal_shape, build_set_literal, has_depth0_char, normalize_bar_notations, BraceShape,
};
use super::normalize_bigops::{
    normalize_scoped_big_operators, parenthesize_nested_binder_types,
    split_multi_name_sigma_binders,
};
use super::normalize_binders::{annotate_untyped_head_binders, normalize_quote_macro};
use super::normalize_filters::normalize_filter_binders;
use super::normalize_lets::{binder_keyword_at, normalize_let_terms};
use super::normalize_postfix::{
    normalize_cdot_projection_fn, normalize_forall_not_mem_binder,
    normalize_postfix_part_projection, rename_keyword_field_names,
};
use super::normalize_quantifiers::{normalize_binder_chain_groups, normalize_binder_predicates};
use super::normalize_symbols::{
    normalize_carrier_lift_prefix, normalize_restricted_product, normalize_symbol_words,
};
use super::normalize_terms::{
    is_lexer_keyword, ite_operand, normalize_beq_operator, normalize_nested_tuple_lambda,
    normalize_quantifier_brace_binders, normalize_return_term, normalize_show_by_term,
    rename_keyword_field, strip_term_open_in,
};

/// Normalize Lean 4 surface syntax to OxiLean surface syntax.
///
/// Key differences addressed:
/// - `fun x => body`   → `fun x -> body`    (lambda arrow)
/// - `↦` (U+21A6)     → `->`               (mapsto arrow)
/// - `ℕ` (U+2115)     → `Nat`              (natural number type)
/// - `ℤ` (U+2124)     → `Int`              (integer type)
/// - `ℝ` (U+211D)     → `Real`             (real type)
/// - `ℚ` (U+211A)     → `Rat`              (rational type)
/// - `ℂ` (U+2102)     → `Complex`          (complex type)
/// - `Sort*`/`Type*`  → `Type`             (universe polymorphism)
/// - `@[attr] ...`    → stripped            (attributes)
/// - `_root_.` prefix → stripped            (qualified root namespace)
/// - `:= by ...`      → `:= sorry`          (tactic proofs → sorry)
/// - Dotted decl names `Foo.bar` → `Foo_bar` (dotted names in signature)
/// - `⊆` (U+2286)     → `Subset`            (subset operator)
/// - `∈` (U+2208)     → `Mem`               (membership operator)
/// - `∉` (U+2209)     → `NotMem`            (non-membership)
/// - `∪` (U+222A)     → `Union`             (union operator)
/// - `∩` (U+2229)     → `Inter`             (intersection operator)
/// - `⊂` (U+2282)     → `SSubset`           (strict subset)
pub(super) fn normalize_lean4_to_oxilean(src: &str) -> String {
    let s = strip_attributes(src);
    let s = s.replace("_root_.", "");
    // Strip line comments (-- ...) early, before any other normalization
    let s = strip_line_comments(&s);
    // Block terms (`match`, `fun |`, `do`, `calc`) reach the parser intact
    let s = super::normalize_matches::protect_block_terms(&s);
    let s = annotate_untyped_head_binders(&s);
    let s = super::normalize_chains::tactic_type_to_term(&s);
    let s = parenthesize_nested_binder_types(&s);
    let s = split_multi_name_sigma_binders(&s);
    let s = normalize_scoped_big_operators(&s);
    let s = normalize_bar_notations(&s); // |a|, {t | bs}, μ[|s], e(p|R), Proj| U, a | b
    let s = normalize_cdot_projection_fn(&s); // (f ·.1) → (fun cdot_arg -> f cdot_arg.1)
    let s = normalize_metaprogramming(&s);
    // Term syntax: `open scoped X in t` → `t`, `return e` → `pure e`, `a == b` → `a BEq b`
    let s = strip_term_open_in(&s);
    let s = normalize_return_term(&s);
    let s = normalize_beq_operator(&s);
    let s = super::normalize_integrals::normalize_integral_notations(&s); // ∫ᵛ … ∂[B; μ], ∂ a, ∂_{v}
    let s = normalize_restricted_product(&s); // Πʳ i, [R i, A i]_[𝓕]
    let s = super::normalize_postfix::normalize_postfix_type_notations(&s); // Cᵒᵖ → (Opposite C)
    let s = super::normalize_operands::normalize_bracket_operands(&s); // →ₗ[R], =O[l], R[X], Cᵒᵖ
                                                                       // Replace Unicode prime with ASCII apostrophe (valid in identifiers)
    let s = s.replace('\u{2032}', "'"); // ′ → '
                                        // Greek letters as identifiers
    let s = s.replace('\u{0393}', "Gamma"); // Γ → Gamma
    let s = s.replace('\u{21A6}', " -> ");
    let s = s.replace("ℝ≥0∞", "ENNReal");
    let s = s.replace("ℝ≥0", "NNReal");
    let s = s.replace('∞', "Infinity");
    let s = s.replace("\u{2115}\u{221E}", "ENat");
    let s = s.replace("\u{2115}+", "PNat");
    let s = s.replace('\u{2115}', "Nat");
    let s = s.replace('\u{2124}', "Int");
    let s = s.replace('\u{211D}', "Real");
    let s = s.replace('\u{211A}', "Rat");
    let s = s.replace('\u{2102}', "Complex");
    let s = normalize_carrier_lift_prefix(&s); // ↧X → (CatOf X)
    let s = normalize_symbol_words(&s); // ⋔, ^^, +-+, !₂[
                                        // Partial function arrow →. must come before generic → replacement
    let s = s.replace("\u{2192}.", " PartialFun ");
    // Arrow+subscript+bracket operators (must come before generic → replacement)
    let s = normalize_arrow_subscript_brackets(&s);
    let s = s.replace("\u{2192}\u{2099}\u{2090}", " ->na ");
    let s = s.replace("\u{2192}\u{2099}+*", " ->nrh ");
    let s = s.replace("\u{2192}\u{2099}*", " ->nm ");
    let s = s.replace("\u{2192}\u{2099}+", " ->nah ");
    let s = s.replace("\u{2192}\u{22C6}\u{2099}+*", " StarNURingHom "); // →⋆ₙ+*
    let s = s.replace("\u{2243}\u{22C6}+*", " StarRingEquiv "); // ≃⋆+*
    let s = s.replace("\u{2192}\u{22C6}+*", " StarRingHom "); // →⋆+*
    let s = s.replace("\u{2243}\u{22C6}", " StarEquiv "); // ≃⋆
    let s = s.replace("\u{2243}.", " PEquiv "); // ≃. partial equiv (before bare ≃)
    let s = s.replace("\u{2192}+*", " -> ");
    let s = s.replace("\u{2192}\u{2099}\u{2090}", " -> ");
    let s = s.replace("\u{2192}\u{2099}", " -> ");
    let s = s.replace("\u{2192}*\u{2080}o", " -> "); // →*₀o ordered monoid-with-zero hom
    let s = s.replace("\u{2192}*", " -> ");
    let s = s.replace("\u{2192}+", " -> ");
    let s = s.replace('\u{2192}', " -> ");
    let s = s.replace('\u{2286}', " Subset ");
    let s = s.replace('\u{2287}', " Superset ");
    let s = s.replace('\u{2282}', " SSubset ");
    let s = s.replace('\u{2283}', " SSuperset ");
    let s = s.replace('\u{2208}', " Mem ");
    let s = s.replace('\u{2209}', " NotMem ");
    let s = s.replace('\u{220B}', " Contains ");
    let s = s.replace('\u{222A}', " Union ");
    let s = s.replace('\u{2229}', " Inter ");
    let s = s.replace('\u{2205}', "empty_set");
    let s = s.replace('\u{2294}', " Sup ");
    let s = s.replace('\u{2293}', " Inf ");
    let s = s.replace('\u{22A4}', "Top");
    let s = s.replace('\u{22A5}', "Bot");
    let s = s.replace('\u{2A06}', " ISup ");
    let s = s.replace('\u{2A05}', " IInf ");
    let s = normalize_finsum_finprod(&s);
    let s = s.replace("\u{220F}'", " TProd "); // ∏' tprod (infinite product)
    let s = s.replace("\u{2211}'", " Tsum "); // ∑' tsum (infinite sum)
                                              // Strip superscript markers from ∏/∑ before converting to BigProd/BigSum
                                              // ∏ᵖ → BigProd (the ᵖ is a notation marker, not a variable)
    let s = s.replace("\u{220F}\u{1D56}", " BigProd ");
    let s = s.replace("\u{2211}\u{1D56}", " BigSum ");
    let s = s.replace('\u{220F}', " BigProd ");
    let s = s.replace('\u{2211}', " BigSum ");
    let s = s.replace("\u{2218}r", " RelComp ");
    let s = s.replace('\u{2218}', " Compose ");
    let s = s.replace('\u{2022}', " SMul ");
    let s = s.replace('\u{22C5}', " SMul ");
    let s = s.replace('\u{2219}', " Span "); // ∙ bullet operator (span/action)
    let s = s.replace("\u{2295}'", " PSum ");
    let s = s.replace('\u{2044}', "/"); // ⁄ fraction slash → regular slash
    let s = s.replace('\u{2295}', " DirectSum ");
    let s = s.replace('\u{2A01}', " BigDirectSum "); // ⨁ N-ary direct sum
    let s = s.replace("\u{2297}'", " TensorProdMap "); // ⊗' tensor product map (BEFORE bare ⊗)
    let s = s.replace('\u{2297}', " TensorProd ");
    let s = s.replace('\u{2223}', " Dvd ");
    let s = s.replace('\u{2224}', " NotDvd ");
    let s = s.replace('\u{29F8}', " Quotient ");
    let s = s.replace('\u{22D6}', " Covers ");
    let s = s.replace('\u{227A}', " StrongLT ");
    let s = s.replace('\u{227C}', " Preorder "); // ≼ preorder relation
    let s = s.replace('\u{2A3F}', " Coprod2 "); // ⨿ coproduct (alternative)
    let s = s.replace('\u{21BF}', " Uncurry "); // ↿ uncurry operator
    let s = s.replace('\u{22EF}', " Dots "); // ⋯ horizontal ellipsis (midline)
    let s = s.replace('\u{21D2}', " FatArrow "); // ⇒ fat arrow (relator/lifting)
    let s = s.replace("\u{22C2}\u{2080}", " sInter "); // ⋂₀ set intersection
    let s = s.replace('\u{22C2}', " BigInter ");
    let s = s.replace("Π₀", " DFinsupp ");
    let s = s.replace("\u{22C3}\u{2080}", " sUnion ");
    let s = s.replace('\u{22C3}', " BigUnion ");
    let s = s.replace('\u{2206}', " SymmDiff ");
    let s = s.replace('\u{21E8}', " Himp ");
    let s = s.replace('⨯', " CrossProd ");
    let s = s.replace('⬝', " DotProd ");
    let s = s.replace("::\u{1D65}", " VCons "); // ::ᵥ vector cons (BEFORE ᵥ→v)
    let s = s.replace('ᵥ', "v");
    let s = s.replace('≀', " WreathProd ");
    let s = s.replace('ᵣ', "r");
    let s = s.replace('≪', " AbsCont ");
    let s = s.replace('≫', " MuchGreater ");
    // Category Theory operators
    let s = s.replace('\u{27F6}', " -> "); // ⟶ long right arrow (hom morphism)
    let s = s.replace('\u{2964}', " FunctorMap "); // ⥤ functor arrow
    let s = s.replace('\u{22A3}', " LeftAdj "); // ⊣ left adjoint
    let s = s.replace('\u{22D9}', " CompFunctor "); // ⋙ functor composition
    let s = s.replace('\u{1D7D9}', " CatId "); // 𝟙 identity morphism
    let s = s.replace('\u{1D7ED}', " IdFunctor "); // 𝟭 identity functor
    let s = s.replace('\u{25C1}', " WhiskerLeft "); // ◁ left whiskering
    let s = s.replace('\u{25B7}', " WhiskerRight "); // ▷ right whiskering
    let s = s.replace('\u{224C}', " NatIso "); // ≌ natural isomorphism
    let s = s.replace('\u{25EB}', " HComp "); // ◫ horizontal composition (NatTrans)
    let s = s.replace('\u{22BB}', " XOr "); // ⊻ XOR
    let s = s.replace('\u{21D4}', " BiHimp "); // ⇔ biconditional/bihimp
    let s = s.replace('\u{FFE2}', " HNot "); // ￢ fullwidth not sign (Heyting not)
    let s = s.replace('\u{2A7F}', " WCovBy "); // ⩿ weak covering relation
                                               // Analysis / InnerProductSpace
    let s = s.replace('\u{27EA}', "(InnerProd "); // ⟪ inner product open
    let s = s.replace('\u{27EB}', ")"); // ⟫ inner product close
    let s = normalize_nested_tuple_lambda(&s); // `fun ((a, f), w) ↦ e` → projections
    let s = s.replace('\u{27E8}', "("); // ⟨ anonymous constructor open
    let s = s.replace('\u{27E9}', ")"); // ⟩ anonymous constructor close
    let s = s.replace('\u{15EE}', " OrthCompl "); // ᗮ orthogonal complement
                                                  // Superscript/subscript letters
    let s = s.replace('\u{1D50}', "m"); // ᵐ superscript m (ae-measure notation)
    let s = s.replace('\u{1D52}', "o"); // ᵒ superscript o (opposite category)
    let s = s.replace('\u{1D56}', "p"); // ᵖ superscript p
    let s = s.replace("~\u{1D62}", " Inseparable "); // ~ᵢ inseparable (BEFORE ᵢ→i)
    let s = s.replace('\u{1D62}', "i"); // ᵢ subscript i
                                        // Lie algebra brackets
    let s = normalize_lie_brackets(&s); // ⁅x, y⁆ → (LieBracket x y)
    let s = normalize_jacobi_symbol(&s); // J(a | b) → (JacobiSym a b)
    let s = s.replace("\u{2225}\u{2096}", " ParallelComp "); // ∥ₖ kernel parallel composition
    let s = s.replace('\u{2225}', " Parallel "); // ∥ double vertical line
    let s = s.replace('\u{298B}', "("); // ⦋ left subscript bracket → (
    let s = s.replace('\u{298C}', ")"); // ⦌ right subscript bracket → )
    let s = s.replace('\u{22A0}', " TensorProd2 "); // ⊠ tensor product (categorical)
    let s = s.replace('\u{222F}', " SurfaceIntegral "); // ∯ surface integral
    let s = s.replace('\u{22A1}', " BoxDot "); // ⊡ boxed dot operator
    let s = s.replace('\u{291E}', " RightArrow2 "); // ⤞ rightwards two-headed arrow
    let s = s.replace('\u{25B3}', " Triangle "); // △ triangle operator
    let s = s.replace('\u{229E}', " BiProd "); // ⊞ biproduct / boxplus
    let s = s.replace('\u{2210}', " Coprod "); // ∐ coproduct
    let s = s.replace('\u{2220}', " AngleMeasure "); // ∠ angle measure
    let s = s.replace('\u{2221}', " OrientedAngle "); // ∡ oriented angle
                                                      // `^*` is pullback/fixed-points/dual notation in Mathlib
                                                      // e.g., `α^*M` → `α_Star M`, `V^*` → `V_Star`
    let s = s.replace("^*", "_Star ");
    let s = s.replace('\u{203C}', " DoubleFactorial "); // ‼ double factorial
    let s = s.replace('\u{00B2}', "2"); // ² superscript 2 (L² → L2)
    let s = s.replace('\u{00B3}', "3"); // ³ superscript 3
    let s = s.replace('\u{2026}', " Dots2 "); // … horizontal ellipsis
                                              // Misc operators (Phase 2)
    let s = s.replace("~>", " Promises "); // ~> Lean 4 promises/computation arrow
    let s = s.replace('\u{22C8}', " Interleave "); // ⋈ interleave/bowtie/join
    let s = s.replace("++\u{209B}", " StreamAppend "); // ++ₛ stream append (before ++ normalization)
    let s = s.replace('\u{266F}', " sharp "); // ♯ sharp operator
    let s = s.replace('\u{266D}', "_flat"); // ♭ musical flat (e.g. R♭ → R_flat)
    let s = s.replace('\u{22BC}', " Nand "); // ⊼ NAND / lattice inf
    let s = s.replace('\u{290F}', " PartialFun "); // ⤏ partial function arrow
    let s = s.replace('\u{2933}', " Specializes "); // ⤳ specializes arrow
    let s = s.replace('\u{25A1}', " BoxProd "); // □ box product
    let s = s.replace('\u{25CB}', " DisjSups "); // ○ disjoint suprema
    let s = s.replace('\u{25C3}', " ShelfAct "); // ◃ shelf/rack action
    let s = s.replace('\u{2A33}', " Nmul "); // ⨳ smash product / Nmul
    let s = s.replace('\u{27F9}', " LongImpl "); // ⟹ long double arrow (impl)
    let s = s.replace('\u{223C}', " SimRel "); // ∼ similarity relation
    let s = s.replace('\u{22A8}', " Models "); // ⊨ models/satisfies
    let s = s.replace('\u{2198}', " StructMorph "); // ↘ structure morphism (AlgGeom)
    let s = s.replace(">=>", " KleisliFish "); // >=> Kleisli fish operator
    let s = s.replace('\u{2736}', "_dual"); // ✶ matroid dual (no space, becomes M_dual.IsCircuit)
    let s = s.replace('\u{21BE}', " Restrict "); // ↾ restriction
                                                 // Phase 12 fixes
    let s = s.replace('\u{FF0F}', " MatroidContract "); // ／ fullwidth solidus (matroid contract)
    let s = s.replace('\u{FF3C}', " MatroidDelete "); // ＼ fullwidth reverse solidus (matroid delete)
    let s = s.replace('\u{2207}', " Gradient "); // ∇ nabla / gradient
    let s = s.replace('\u{2118}', "WeierstrassP"); // ℘ Weierstrass P function
    let s = s.replace('\u{229B}', " CircledAst "); // ⊛ circled asterisk (Day convolution)
    let s = s.replace('\u{229A}', " CircComp "); // ⊚ circled ring operator (composition)
    let s = normalize_math_flat_parens(&s); // ⟮...⟯ → strip content
    let s = s.replace('\u{29CF}', " GameLF "); // ⧏ game less-fuzzy
    let s = s.replace('\u{29D0}', " GameGF "); // ⧐ game greater-fuzzy
                                               // Strip combining diacritical marks (U+0300-U+036F) — OxiLean lexer can't handle them
    let s = strip_combining_marks(&s);
    let s = s.replace("\u{27C2}\u{2098}", " MutSing "); // ⟂ₘ mutually singular (BEFORE ⟂)
    let s = s.replace('\u{27C2}', " Perp "); // ⟂ perpendicular
                                             // Mathematical alphanumeric symbols
    let s = s.replace('\u{1D4D5}', "FourierF"); // 𝓕 script F (Fourier)
    let s = s.replace('\u{1D4DD}', "Nhds"); // 𝓝 script N (neighborhood)
    let s = s.replace('\u{1D4E2}', "Schwartz"); // 𝓢 script S (Schwartz space)
    let s = s.replace('\u{1D55C}', "K_field"); // 𝕜 blackboard bold k (field)
    let s = s.replace('\u{1D538}', "AffineSpace"); // 𝔸 blackboard bold A (affine)
                                                   // (~ᵢ moved before ᵢ→i to avoid breaking the compound pattern)
    let s = s.replace("~\u{1D64}", " Associated "); // ~ᵤ associated relation
    let s = s.replace('\u{1D64}', "u"); // ᵤ subscript u
                                        // Compound ᵁ patterns before bare ᵁ→U
    let s = s.replace("\u{207B}\u{00B9}\u{1D41}", " UltraPreimage "); // ⁻¹ᵁ
    let s = s.replace("''\u{1D41}", " UltraImage "); // ''ᵁ
    let s = s.replace('\u{1D41}', "U"); // ᵁ superscript U
                                        // Phase 3: New Unicode operators
    let s = s.replace('\u{2197}', " coe_lift "); // ↗ coercion lift (LSeries)
    let s = s.replace("\u{2A0D}\u{207B}", " AvgIntegralInv "); // ⨍⁻ (BEFORE ⨍ and ⁻¹)
    let s = s.replace('\u{2A0D}', " AvgIntegral "); // ⨍ average integral
    let s = s.replace('\u{222E}', " ContourIntegral "); // ∮ contour integral
    let s = s.replace('\u{235F}', " Convolution "); // ⍟ convolution (LSeries)
    let s = s.replace('\u{2E28}', "("); // ⸨ left tortoise shell bracket
    let s = s.replace('\u{2E29}', ")"); // ⸩ right tortoise shell bracket
    let s = s.replace('\u{2299}', " HadamardMul "); // ⊙ Hadamard product
                                                    // Integral notation
    let s = s.replace("\u{222B}\u{1D9C}", " CurveIntegral "); // ∫ᶜ curve integral (BEFORE bare ∫)
    let s = s.replace("\u{222B}\u{207B}", " IntegralInv "); // ∫⁻ lower integral
    let s = s.replace('\u{222B}', " Integral "); // ∫ integral
                                                 // (∑' and ∏' moved before BigSum/BigProd to avoid double-replace)
                                                 // Infix/suffix operators
    let s = s.replace("<:+:", " IsInfix "); // <:+: infix relation
    let s = s.replace("<:+", " IsSuffix "); // <:+ suffix relation
    let s = s.replace('⊑', " IsContained ");
    let s = s.replace('⊒', " Contains2 ");
    let s = s.replace('⊴', " NormalSubgroupLE ");
    let s = s.replace('⊵', " NormalSubgroupGE ");
    let s = s.replace('⊲', " NormalSubgroupLT ");
    let s = s.replace('⊳', " NormalSubgroupGT ");
    let s = s.replace('⋊', " SemiDirProd ");
    let s = s.replace('⋉', " SemiDirProdL ");
    let s = s.replace("^<", " CardPowerlt ");
    let s = s.replace("⟮<", "_lt_interval_");
    let s = s.replace("⟮≤", "_le_interval_");
    let s = s.replace('⟮', "_interval_");
    let s = s.replace('⟯', "_end");
    let s = normalize_guillemet_names(&s);
    let s = s.replace('𝓟', " Principal ");
    let s = normalize_expect_notation(&s);
    let s = normalize_dot_anonymous_fn(&s);
    let s = normalize_star_type_suffix(&s);
    let s = s.replace("\u{2200}*", "\u{2200}");
    let s = s.replace("\u{2203}*", "\u{2203}");
    let s = normalize_filter_binders(&s);
    let s = s.replace('\u{1DA0}', "f");
    let s = s.replace('\u{1D1F}', "f");
    let s = s.replace('ᵐ', "m");
    let s = s.replace('ᵃ', "a");
    let s = s.replace('ᵏ', "k");
    let s = s.replace('ˢ', "s");
    let s = s.replace('ˡ', "l");
    let s = s.replace('ⁱ', "i");
    let s = s.replace('∂', " partial_d ");
    let s = strip_remaining_partial_d(&s);
    let s = s.replace("forall*", "forall");
    let s = s.replace("exists*", "exists");
    let s = normalize_norm_notation(&s);
    let s = normalize_postfix_part_projection(&s); // ‖x‖₊ → (NNNorm x), ‖x‖ₑ → (ENorm x)
    let s = s.replace('₆', "6");
    let s = s.replace('₇', "7");
    let s = s.replace('₈', "8");
    let s = s.replace('₉', "9");
    let s = s.replace('†', " Adjoint ");
    let s = s.replace('\u{21D1}', " CoeFun ");
    let s = s.replace("\u{21AA}o", " OrderEmbedding ");
    let s = s.replace('\u{21AA}', " Embedding ");
    let s = s.replace('\u{2308}', " ceil_left ");
    let s = s.replace('\u{2309}', " ceil_right ");
    let s = s.replace('\u{230A}', " floor_left ");
    let s = s.replace('\u{230B}', " floor_right ");
    let s = s.replace('\u{208A}', "_plus");
    let s = s.replace('\u{208B}', "_minus");
    let s = normalize_shift_prime(&s); // f⟦a⟧' → f (strip shift-prime notation)
    let s = s.replace('\u{27E6}', "(");
    let s = s.replace('\u{27E7}', ")");
    // NOTE: ₗ (U+2097) → "l" is deferred until AFTER ≃ₗ and →ₗ handling
    let s = s.replace("::\u{209B}", " SymCons "); // ::ₛ symmetric list cons
    let s = s.replace("::\u{2098}", " MultisetCons ");
    let s = normalize_mabs_notation(&s); // |expr|ₘ → (mabs expr) before ₘ→m
    let s = s.replace('\u{2098}', "m");
    let s = s.replace('\u{2099}', "n");
    let s = s.replace('\u{209A}', "p"); // ₚ subscript p
    let s = s.replace('\u{209B}', "s"); // ₛ subscript s (after compound patterns)
    let s = s.replace('\u{209C}', "t"); // ₜ subscript t
    let s = s.replace('\u{2080}', "0");
    let s = s.replace('\u{2081}', "1");
    let s = s.replace('\u{2082}', "2");
    let s = s.replace('\u{2083}', "3");
    let s = s.replace('\u{2084}', "4");
    let s = s.replace('\u{2085}', "5");
    let s = s.replace(":::", " AppendTypeVec "); // TypeVec `α ::: β` (before `::`)
    let s = s.replace("::", " Cons ");
    let s = s.replace(" ++ ", " Append ");
    let s = s.replace(" ~ ", " Perm ");
    let s = s.replace(" \\\\ ", " SDiff2 ");
    let s = s.replace(" \\ ", " SDiff ");
    let s = s.replace('\u{2245}', " Congr ");
    let s = s.replace("≃+*o", " RingOrderIso ");
    let s = s.replace("≃+*", " RingEquiv ");
    let s = s.replace("≃+", " AddEquiv ");
    let s = s.replace("≃*", " MulEquiv ");
    let s = s.replace("≃o", " OrderIso ");
    let s = s.replace("\u{2243}\u{209B}\u{2097}", " SemilinearEquiv "); // ≃ₛₗ bare
    let s = s.replace("≃ₗ", " LinearEquiv ");
    let s = s.replace('\u{2243}', " Equiv ");
    // Now safe to convert remaining ₗ subscript (after ≃ₗ and →ₗ have been handled)
    let s = s.replace('\u{2097}', "l");
    let s = s.replace('\u{2248}', " Approx ");
    let s = s.replace('\u{2241}', " NotEquiv ");
    let s = s.replace('\u{2261}', " Equiv3 ");
    let s = s.replace('\u{207A}', "_succ");
    let s = s.replace("\u{207B}\u{00B9}\u{0027}", " Preimage ");
    let s = s.replace(" \u{0027}\u{0027} ", " Image ");
    let s = s.replace("[T;T\u{207B}\u{00B9}]", ""); // R[T;T⁻¹] Laurent polynomial → strip bracket
    let s = normalize_cond_exp(&s); // P⁻[X|mΩ] → condExp X mΩ (BEFORE ⁻¹ replacement)
    let s = s.replace("\u{207B}\u{00B9}", " Inv ");
    let s = s.replace('\u{207B}', "_inv"); // ⁻ bare superscript minus
    let s = s.replace("<$$>", " FMap2 "); // <$$> functor map (double dollar, BEFORE single)
    let s = s.replace("<$>", " FMap ");
    let s = s.replace("<*>", " SeqApply ");
    let s = s.replace(" <* ", " SeqLeft ");
    let s = s.replace(" *> ", " SeqRight ");
    let s = s.replace("<|>", " OrElse ");
    let s = s.replace(" <> ", " HAppend "); // <> append operator (after <|> to avoid conflict)
    let s = s.replace("\u{22C6}", " Star ");
    let s = s.replace("\u{2135}", "Aleph");
    let s = s.replace('\u{215F}', " InvOf ");
    let s = s.replace('\u{2190}', " <- ");
    let s = s.replace('\u{22A2}', " Entails ");
    let s = s.replace('\u{25B8}', " Subst ");
    let s = normalize_kleene_star(&s);
    let s = s.replace(">>>", " ShiftRight ");
    let s = s.replace(">>=", " Bind ");
    let s = s.replace("<<<", " ShiftLeft ");
    let s = s.replace("&&&", " BitAnd ");
    let s = s.replace("|||", " BitOr ");
    let s = s.replace("^^^", " Xor ");
    // Strip `&` (Lean 4 borrow/reference/vector projection like `v &0`)
    let s = s.replace('&', " ");
    let s = s.replace("<+:", " IsPrefix ");
    let s = s.replace(" <| ", " ");
    let s = s.replace(" |> ", " ");
    let s = s.replace("|>.", " ");
    let s = normalize_abs_val_notation(&s);
    let s = super::normalize_bars::group_bracket_word_contents(&s); // (Norm f x) → (Norm (f x))
    let s = s.replace('\u{2308}', "(ceil ");
    let s = s.replace('\u{2309}', ")");
    let s = s.replace('\u{230A}', "(floor ");
    let s = s.replace('\u{230B}', ")");
    let s = s.replace('\u{03A0}', "forall ");
    let s = s.replace("\u{03A3}'", "PSigma ");
    let s = s.replace('\u{03A3}', "Sigma ");
    let s = s.replace('\u{224D}', " HEq ");
    let s = s.replace('\u{2260}', " != ");
    let s = s.replace('\u{1D9C}', " Compl");
    let s = s.replace('\u{207F}', "_n");
    let s = s.replace('\u{2070}', "0");
    let s = s.replace('\u{00D7}', " Prod ");
    let s = s.replace('\u{2983}', "{");
    let s = s.replace('\u{2984}', "}");
    let s = s.replace('\u{2985}', "(");
    let s = s.replace('\u{2986}', ")");
    let s = s.replace('\u{27E6}', "( ");
    let s = s.replace('\u{27E7}', " )");
    let s = normalize_subtype_sets(&s);
    let s = s.replace(" // ", " Subtype ");
    let s = s.replace(" /. ", " RatDiv ");
    let s = s.replace(" $ ", " ");
    let s = s.replace("![]", "VectorNil");
    let s = s.replace("![", "MatVec [");
    let s = s.replace("{#", "{ #").replace("\u{00AC}#", "\u{00AC} #"); // {#s}, ¬#s → ` Card ` below
    let s = s.replace("#{", "CardSet { ");
    let s = s.replace("(#(", "((");
    let s = s.replace("(#", "(");
    let s = s.replace(" #", " Card ");
    let s = s.replace("\u{2135}\u{2080}", "AlephNull");
    let s = s.replace('\u{2135}', "Aleph");
    let s = s.replace("<*>", " ApplySeq ");
    let s = s.replace('\u{22C6}', " StarMul ");
    let s = strip_explicit_at_prefix(&s);
    let s = s.replace("Sort*", "Type");
    let s = s.replace("Type*", "Type");
    let s = s.replace("Sort _", "Type");
    let s = strip_universe_annotations(&s);
    // Normalize unit lambda `fun () =>` / `fun () ->` before => → -> conversion
    let s = s.replace("fun () =>", "fun (_unit : Unit) =>");
    let s = s.replace("fun () ->", "fun (_unit : Unit) ->");
    let s = s.replace("fun ()  ->", "fun (_unit : Unit) ->");
    let s = s.replace("fun ()  =>", "fun (_unit : Unit) =>");
    let s = s.replace(" => ", " -> ");
    let s = s.replace("=>\n", "->\n");
    let s = normalize_fun_comma_lambda(&s); // fun x, body → fun x -> body (after => → ->)
    let s = strip_where_block(&s);
    let s = normalize_let_terms(&s); // `let x := v; b` → `let x := v in b`, `letI`/`haveI`
    let s = replace_proof_with_sorry(&s);
    // Normalize struct literal bodies: `:= { field := val }` -> `:= sorry`
    let s = normalize_struct_literal_body(&s);
    // Strip equation-compiler-style match branches from declarations:
    // e.g. `def f : T | pat1 -> body1 | pat2 -> body2` → `def f : T := sorry`
    let s = strip_equation_branches(&s);
    // Strip empty type ascriptions: `(expr :)` → `(expr)` (Lean 4 coercion idiom)
    let s = super::normalize_chains::strip_empty_ascription(&s);
    // Strip `?` from identifiers (Lean 4 optional/tactic syntax names like `elabrw??Command`)
    let s = s.replace('?', "");
    // Strip backtick from identifiers (Lean 4 name quoting)
    let s = s.replace('`', "");
    // Strip restriction `|_` operator (Lean 4 restriction notation)
    let s = s.replace(" |_ ", " ");
    // Replace `¬` with `Not ` — parser handles Not prefix but fails in some argument positions
    let s = s.replace('\u{00AC}', "Not ");
    let s = normalize_destructuring_binders(&s);
    let s = normalize_lean_method_names(&s);
    let s = normalize_show_by_term(&s); // `show T by tac` → `show T from (by tac)`
    let s = normalize_inline_by(&s);
    let s = s.replace("(.refl ", "(refl ");
    let s = s.replace("(.rfl)", "(rfl)");
    let s = s.replace("(.mk ", "(mk ");
    let s = s.replace("(.intro ", "(intro ");
    let s = s.replace(" .refl _", " refl Underscore");
    let s = s.replace(" .refl ", " refl ");
    let s = s.replace("= .refl _", "= refl Underscore");
    let s = s.replace(" .den", " den");
    let s = s.replace(" .num", " num");
    let s = s.replace("= .cast ", "= cast ");
    let s = s.replace("= .inl ", "= inl ");
    let s = s.replace("= .inr ", "= inr ");
    let s = s.replace("= .symm ", "= symm ");
    let s = s.replace("= .none", "= none");
    let s = s.replace("= .some ", "= some ");
    let s = s.replace(" .cast ", " cast ");
    let s = s.replace(" .symm ", " symm ");
    let s = s.replace(" .inl ", " inl ");
    let s = s.replace("(.inl ", "(inl ");
    let s = s.replace(" .inr ", " inr ");
    let s = s.replace("(.inr ", "(inr ");
    let s = normalize_anon_dot_method(&s);
    let s = normalize_anon_dot_constructors(&s);
    let s = s.replace("= .rfl", "= rfl"); // .rfl anonymous constructor
    let s = normalize_angle_adjoin(&s);
    let s = normalize_spread_syntax(&s);
    let s = normalize_semicolons_in_parens(&s);
    let s = s.replace("#check ", "-- #check ");
    let s = s.replace("#eval ", "-- #eval ");
    let s = normalize_numeric_field_access(&s);
    let s = s.replace(" <+~ ", " Subperm "); // <+~ subperm (BEFORE <+)
    let s = s.replace("<+~ ", " Subperm "); // <+~ at start
    let s = s.replace(" <+ ", " Sublist ");
    let s = s.replace("<+:", " IsPrefix ");
    let s = s.replace('\u{221A}', "Sqrt"); // √ square root
    let s = s.replace('\u{00B7}', " dot ");
    let s = s.replace("(_ :", "(hole_0 :");
    let s = normalize_tilde_relation(&s);
    let s = s.replace(" // ", " suchThat ");
    let s = normalize_quantifier_brace_binders(&s); // `∀ (n) {a b},` → `∀ (n) (a b),`
    let s = normalize_set_literals(&s);
    let s = s.replace('\u{2039}', "( ");
    let s = s.replace('\u{203A}', " )");
    let s = s.replace('\u{21A5}', " coe_subtype ");
    let s = s.replace('\u{2191}', " coe ");
    let s = s.replace('\u{2193}', " coe_down ");
    let s = normalize_cons_without_spaces(&s);
    let s = space_before_comparison_ops(&s);
    let s = normalize_forall_not_mem_binder(&s); // ∀ i ∉ s, P → ∀ (i : _) (_ : i NotMem s), P
    let s = normalize_binder_predicates(&s); // ∀ x ∈ s, P → ∀ (x : _), x  Mem  s -> P
    let s = normalize_finset_card_notation(&s);
    let s = normalize_set_builder_notation(&s);
    let s = normalize_with_filter(&s);
    let s = normalize_double_factorial(&s);
    let s = normalize_postfix_factorial(&s);
    let s = normalize_postfix_primorial(&s);
    let s = normalize_integral_in(&s);
    let s = normalize_integral_in(&s); // second pass for nested integrals
    let s = normalize_big_prod_sum(&s);
    let s = normalize_big_prod_sum(&s);
    let s = normalize_bare_big_quantifiers(&s);
    let s = normalize_big_prod_sum(&s);
    let s = normalize_bare_big_quantifiers(&s);
    let s = normalize_bare_big_quantifiers(&s);
    let s = strip_tick_subscript(&s); // Strip 'ident after ] or ) (proof obligation annotations)
    let s = normalize_list_literal_in_type(&s);
    // Normalize empty list literal `[]` → `ListNil` (after list_literal and subscript normalizations)
    let s = normalize_empty_list_literal(&s);
    let s = normalize_subtype_braces(&s);
    let s = normalize_default_binder_values(&s);
    let s = normalize_fun_bare_binders(&s);
    let s = normalize_dfinsupp_type(&s);
    let s = super::normalize_chains::normalize_dependent_if(&s);
    let s = normalize_if_then_else(&s);
    let s = normalize_head_binders(&s);
    let s = strip_term_type_ascriptions(&s);
    let s = normalize_double_braces(&s);
    let s = normalize_singleton_sets(&s);
    let s = normalize_psigma_binder(&s);
    let s = normalize_exists_unique(&s);
    let s = normalize_exists_quantifier(&s);
    let s = normalize_exists_quantifier(&s); // second pass for nested ∃
    let s = normalize_binder_chain_groups(&s); // ∀ (f : T) [C f], P → ∀ (f : T) (_ : C f), P
    let s = parenthesize_bare_forall_binders(&s);
    let s = normalize_sigma_in_binders(&s);
    // Rename `.then` → `.then_` to avoid keyword clash (then is if/then/else keyword)
    // Also rename `end` when used as expression name (not keyword)
    let s = s.replace("(end ", "(end_ ");
    let s = s.replace("(end)", "(end_)");
    let s = rename_keyword_fields(&s);
    let s = rename_keyword_field_names(&s); // x.class → x.class_
    let s = parenthesize_dot_exprs(&s);
    // Strip `.method` calls on complex (non-ident) expressions: `) .method` → `) `
    let s = super::normalize_chains::keep_paren_dot_method(&s);
    // Strip restriction bar `)|` → `) ` after dot-expr parenthesization
    let s = s.replace(")| ", ") ");
    // Second pass: handle nested set builders exposed after }.field stripping
    let s = normalize_set_builder_notation(&s);
    let s = normalize_singleton_sets(&s);
    // Third pass: handle nested set literals inside singleton (e.g. `(singleton {x, y})`)
    let s = normalize_set_literals(&s);
    let s = normalize_implicit_forall_binders(&s);
    let s = normalize_implicit_arrow_binders(&s);
    // Normalize `by <tactic>` inside parentheses that wasn't caught by normalize_inline_by.
    // E.g., `l'(Nat.mod_lt _ by grind)` → `l'(sorry)`
    let s = normalize_remaining_by_in_parens(&s);
    // Strip `!` postfix from identifiers (Lean 4 syntax like `l1!`, `l2!`)
    let s = normalize_exclamation_postfix(&s);
    // Strip `bif ... then ... else ...` → `sorry` (Boolean if)
    let s = super::normalize_chains::normalize_bif_cond(&s);
    // Normalize operator sections: (*), (+), (-), etc. → named functions
    let s = s.replace("(*)", "mul_op");
    let s = s.replace("(+)", "add_op");
    let s = s.replace("(-)", "sub_op");
    let s = s.replace("(/)", "div_op");
    // Strip `singleton (...)` artifacts of implicit lambda binders: `fun {_ _}` → `fun ((_ _))`
    let s = s.replace("fun (singleton (", "fun ((");
    // `Append [x]` → `Append (x)`
    let s = normalize_bracket_ident_artifact(&s);
    // Fix `hole_0` → `_` (wildcard/hole)
    let s = s.replace("hole_0", "_");
    // Fix destructuring binders more aggressively
    let s = normalize_destructuring_binders_v2(&s);
    // Clean up `dot .method` → `.method` (anonymous placeholder dot-notation)
    let s = s.replace(" dot .", " .");
    // Second pass: normalize anonymous dot methods created by `dot .` cleanup
    let s = normalize_anon_dot_method(&s);
    // Normalize `show ... by ...` in proof bodies → strip to sorry
    let s = normalize_show_by(&s);
    // Late pass: fix `fun (binders), body` → `fun (binders) -> body`
    // This catches comma-lambdas created by intermediate normalizations
    let s = normalize_fun_comma_lambda(&s);
    let s = normalize_fun_comma_lambda(&s); // second pass for nested
                                            // Late pass: fix double parens in forall/exists: `forall ((x : T)), body` → `forall (x : T), body`
    let s = fix_double_parens_in_quantifiers(&s);
    // Late pass: second parenthesize_bare_forall_binders for any new bare binders
    let s = parenthesize_bare_forall_binders(&s);
    // Late pass: fix remaining `fun binder , body` patterns more aggressively
    let s = fix_fun_comma_to_arrow(&s);
    // Late pass: normalize `(show EXPR sorry)` → `sorry` inside types
    let s = normalize_show_sorry_in_parens(&s);
    // Late pass: fix `∀ i)` or `forall i)` patterns (untyped forall inside parens missing comma)
    // These come from `(∀ a, M a)` which gets normalized to `(∀ a) -> M a)` with broken parens
    let s = fix_forall_inside_fun_type(&s);
    // Late pass: fix `∀ IDENT,) -> body` → `∀ IDENT, body)` (forall body moved outside parens)
    let s = fix_forall_empty_body(&s);
    // Strip ` <- ` (monadic bind) from type positions — these are artifacts from
    // `← ` normalization that survived proof replacement (e.g., in do-block bodies)
    let s = strip_bind_arrow_in_type(&s);
    // Final cleanup: ensure space before `:= sorry` (may get lost during normalizations)
    let s = s
        .replace("):= sorry", ") := sorry")
        .replace("]:= sorry", "] := sorry");
    // Fix empty RHS: `= := sorry` → `:= sorry`
    let s = s.replace("= := sorry", ":= sorry");
    // Fix empty type body: `: := sorry` → `: _ := sorry`
    let s = s.replace(": := sorry", ": _ := sorry");
    // Fix empty forall body: `, := sorry` → `, _ := sorry`
    let s = s.replace(", := sorry", ", _ := sorry");
    // Fix trailing binary operators before `:= sorry` — incomplete RHS
    // e.g., `↔ := sorry` → `↔ _ := sorry`, `∧ := sorry` → `∧ _ := sorry`
    let s = fix_trailing_operator_before_sorry(&s);
    // Fix forall with binders but no body before :=
    // `forall (x : T) := sorry` → `forall (x : T), _ := sorry`
    let s = fix_forall_no_body_before_assign(&s);
    // Note: `-> ->` patterns are NOT fixed here because they can be legitimate
    // (e.g., `fun _ -> body fun _ -> body` in higher-order functions).
    // Normalize `if ... then ... else ...` in types to `(ite cond t e)`
    let s = normalize_if_then_else_in_type(&s);
    // Strip orphaned `]` brackets (artifacts from subscript/arrow notation stripping)
    let s = strip_orphan_close_brackets(&s);
    // Strip orphaned `)` parens (artifacts from various normalizations)
    let s = strip_orphan_close_parens(&s);
    // Late pass: strip `by` in type position (truncated tactic-computed types)
    // Pattern: `, by ...` or `: by ...` at the end (no `:= sorry` yet)
    let s = strip_by_in_type_position(&s);
    // Balance unclosed parens before `:= sorry`
    let s = balance_parens_before_sorry(&s);
    // Fix truncated declarations: if it ends without `:= sorry`, add it
    let s = fix_truncated_decl(&s);
    // Fix: sorry placed inside parentheses — truncate after `:= sorry`
    let s = fix_sorry_inside_parens(&s);
    let s = super::normalize_matches::restore_block_terms(&s);
    // Final: strip remaining `by ` after `:= sorry` (leaked proof tactics)
    let s = if let Some(pos) = s.find(":= sorry") {
        let after = &s[pos + 8..];
        if after.trim_start().starts_with("by ") || after.trim_start().starts_with("by\n") {
            s[..pos + 8].to_string()
        } else {
            s
        }
    } else {
        s
    };
    // Final: if output still has ` by ` after `:=` but no sorry, add sorry
    if let Some(assign_pos) = s.find(":= ") {
        let after_assign = &s[assign_pos + 3..];
        if after_assign.starts_with("by ") || after_assign == "by" {
            return format!("{} := sorry", s[..assign_pos].trim_end());
        }
    }
    s
}

/// Fix empty RHS before `:= sorry` — handles `= := sorry` with any amount of whitespace.
/// `= := sorry` → `:= sorry`, `=  := sorry` → `:= sorry`, etc.
#[allow(dead_code)]
fn fix_empty_rhs_before_sorry(src: &str) -> String {
    if let Some(sorry_pos) = src.find(":= sorry") {
        let before = &src[..sorry_pos];
        let trimmed = before.trim_end();
        if trimmed.ends_with('=') && !trimmed.ends_with(":=") {
            let eq_pos = trimmed.len() - 1;
            return format!("{}{}", &src[..eq_pos], &src[sorry_pos..]);
        }
        // Also strip trailing binary operators (preceded by space): ↔, ∧, ∨
        for op in &[
            " \u{2194}", // ↔
            " \u{2227}", // ∧
            " \u{2228}", // ∨
            " Iff",
            " And",
            " Or",
        ] {
            if trimmed.ends_with(op) {
                let op_start = trimmed.len() - op.len();
                return format!("{} _ {}", src[..op_start].trim_end(), &src[sorry_pos..]);
            }
        }
    }
    src.to_string()
}

/// Fix `forall (...) := sorry` where the forall has no body before `:=`.
/// Inserts `, _` before `:= sorry` to give the forall a placeholder body.
fn fix_forall_no_body_before_assign(src: &str) -> String {
    let assign_pat = ":= sorry";
    let Some(assign_pos) = src.find(assign_pat) else {
        return src.to_string();
    };
    let before = src[..assign_pos].trim_end();
    let (close_ch, open_ch) = if before.ends_with(')') {
        (b')', b'(')
    } else if before.ends_with(']') {
        (b']', b'[')
    } else {
        return src.to_string();
    };
    // Walk backwards to find the matching open bracket and check for `:` at depth 1
    let bytes = before.as_bytes();
    let blen = bytes.len();
    let mut depth = 0i32;
    let mut j = blen;
    let mut has_colon_d1 = false;
    loop {
        if j == 0 {
            return src.to_string();
        }
        j -= 1;
        match bytes[j] {
            c if c == close_ch => depth += 1,
            c if c == open_ch => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            b':' if depth == 1 && j + 1 < blen && bytes[j + 1] != b'=' => {
                has_colon_d1 = true;
            }
            _ => {}
        }
    }
    // Must be a typed binder (has `:` at depth 1)
    if !has_colon_d1 {
        return src.to_string();
    }
    // Walk backwards through preceding binder groups to find `forall`/`∀`
    let mut check = before[..j].trim_end();
    loop {
        if check.ends_with("forall") || check.ends_with('\u{2200}') {
            break;
        }
        if check.ends_with(')') || check.ends_with(']') {
            let (inner_close, inner_open) = if check.ends_with(')') {
                (b')', b'(')
            } else {
                (b']', b'[')
            };
            let cb = check.as_bytes();
            let mut d = 0i32;
            let mut k = cb.len();
            loop {
                if k == 0 {
                    return src.to_string();
                }
                k -= 1;
                match cb[k] {
                    c if c == inner_close => d += 1,
                    c if c == inner_open => {
                        d -= 1;
                        if d == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            check = check[..k].trim_end();
        } else {
            return src.to_string();
        }
    }
    format!("{before}, _ {assign_pat}")
}

/// Fix trailing binary operators before `:= sorry`.
///
/// When normalization strips the RHS of a binary operator, the operator is left dangling:
/// - `↔ := sorry` → `↔ _ := sorry`
/// - `∧ := sorry` → `∧ _ := sorry`
/// - `∨ := sorry` → `∨ _ := sorry`
/// - `-> := sorry` → `-> _ := sorry`
/// - `Iff := sorry` → `Iff _ := sorry`
fn fix_trailing_operator_before_sorry(src: &str) -> String {
    let assign_pat = ":= sorry";
    let Some(assign_pos) = src.find(assign_pat) else {
        return src.to_string();
    };
    let before = src[..assign_pos].trim_end();
    // List of trailing operators that indicate an incomplete RHS
    let trailing_ops: &[&str] = &[
        "\u{2194}", // ↔
        "\u{2227}", // ∧
        "\u{2228}", // ∨
        "->", "Iff", "And", "Or", "&&", "||", "\u{2264}", // ≤
        "\u{2265}", // ≥
        "\u{2260}", // ≠
        "!=", "==", "+", "-", "*", "/",
    ];
    for op in trailing_ops {
        if before.ends_with(op) {
            // Make sure the operator is not part of a longer identifier
            let prefix = before.strip_suffix(op).unwrap_or(before);
            let last_char = prefix.chars().next_back();
            let is_boundary = match last_char {
                None => true,
                Some(c) => !c.is_alphanumeric() && c != '_' && c != '\'',
            };
            // For single-char symbolic operators, always treat as boundary
            let is_symbolic =
                op.len() <= 3 && op.chars().next().is_some_and(|c| !c.is_alphanumeric());
            if is_boundary || is_symbolic {
                return format!("{before} _ {assign_pat}");
            }
        }
    }
    src.to_string()
}

/// Fix `-> ->` double arrow patterns in type position.
/// These arise when intermediate expressions are stripped, leaving consecutive arrows.
/// `-> ->` → `->`, also handles `->  ->` with whitespace.
#[allow(dead_code)]
fn fix_double_arrow_in_type(src: &str) -> String {
    if !src.contains("->") {
        return src.to_string();
    }
    // Only fix before `:= sorry`
    let assign_pos = src.find(":= sorry").unwrap_or(src.len());
    let before = &src[..assign_pos];
    if !before.contains("->") {
        return src.to_string();
    }
    // Replace `-> <whitespace> ->` with `->` (repeatedly)
    let mut result = src.to_string();
    for _ in 0..10 {
        let new = result.replace("->  ->", "->").replace("-> ->", "->");
        if new == result {
            break;
        }
        result = new;
    }
    result
}

/// Fix double parentheses in forall/exists binders.
///
/// `forall ((x : T)), body` → `forall (x : T), body`
/// `forall ((x : T)) ((y : U)), body` → `forall (x : T) (y : U), body`
///
/// Also handles `Exists ((fun ...))` → `Exists (fun ...)`.
fn fix_double_parens_in_quantifiers(src: &str) -> String {
    // Simple pattern: replace `((` followed by content with `:` followed by `))` with single parens
    // This handles `forall ((x : T)), body` → `forall (x : T), body`
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        // Detect `((` that might be a double-paren binder
        if i + 1 < len && chars[i] == '(' && chars[i + 1] == '(' {
            // Check if the inner paren group closes with `))` (double close)
            // Find matching inner paren
            let inner_start = i + 1;
            let mut depth = 1usize;
            let mut j = inner_start + 1;
            let mut inner_end = None;
            while j < len && depth > 0 {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            inner_end = Some(j);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if let Some(ie) = inner_end {
                // Check if immediately followed by another `)`
                if ie + 1 < len && chars[ie + 1] == ')' {
                    // Check the inner content has a colon (it's a binder like `(x : T)`)
                    let inner: String = chars[inner_start..ie + 1].iter().collect();
                    if inner.contains(':') || inner.starts_with("fun ") {
                        // Replace `((x : T))` with `(x : T)`
                        result.push_str(&inner);
                        i = ie + 2;
                        continue;
                    }
                }
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Fix remaining `fun BINDERS , body` patterns by replacing comma with `->`.
///
/// This is a more aggressive version of `normalize_fun_comma_lambda` that handles
/// edge cases where the first pass missed patterns due to intermediate normalizations.
/// It specifically targets commas that appear right after a closing paren in fun context.
fn fix_fun_comma_to_arrow(src: &str) -> String {
    if !src.contains("fun ") {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        let prev_is_word = i > 0 && {
            let p = chars[i - 1];
            p.is_alphanumeric() || p == '_' || p == '\''
        };
        // Detect `fun ` keyword
        let is_fun = !prev_is_word
            && i + 4 <= len
            && chars[i] == 'f'
            && chars[i + 1] == 'u'
            && chars[i + 2] == 'n'
            && chars[i + 3] == ' ';
        if is_fun {
            result.push_str("fun ");
            i += 4;
            // Scan forward, tracking depth. Replace first comma at depth 0 with ` ->`
            // but only if there's no `->` before it.
            let scan_start = i;
            let mut depth = 0usize;
            let mut found_arrow = false;
            let mut comma_pos = None;
            let mut j = i;
            while j < len {
                match chars[j] {
                    '(' | '[' | '{' => {
                        depth += 1;
                        j += 1;
                    }
                    ')' | ']' | '}' => {
                        if depth > 0 {
                            depth -= 1;
                            j += 1;
                        } else {
                            break;
                        }
                    }
                    '-' if depth == 0 && j + 1 < len && chars[j + 1] == '>' => {
                        found_arrow = true;
                        break;
                    }
                    ':' if depth == 0 && j + 1 < len && chars[j + 1] == '=' => {
                        break;
                    }
                    ',' if depth == 0 => {
                        comma_pos = Some(j);
                        break;
                    }
                    _ => {
                        j += 1;
                    }
                }
            }
            if !found_arrow {
                if let Some(cp) = comma_pos {
                    // Check if the text before the comma contains ∀/forall/∃/exists at depth 0
                    let binders: String = chars[scan_start..cp].iter().collect();
                    let has_quantifier = {
                        let mut d = 0usize;
                        let mut found_q = false;
                        for ch in binders.chars() {
                            match ch {
                                '(' | '[' | '{' => d += 1,
                                ')' | ']' | '}' => d = d.saturating_sub(1),
                                '\u{2200}' | '\u{2203}' if d == 0 => {
                                    found_q = true;
                                    break;
                                }
                                _ => {}
                            }
                        }
                        if !found_q {
                            found_q = binders.contains("forall ") || binders.contains("exists ");
                        }
                        found_q
                    };
                    if !has_quantifier {
                        result.push_str(&binders);
                        result.push_str(" ->");
                        i = cp + 1;
                        continue;
                    }
                }
            }
            // No comma or already has arrow, continue normally
            continue;
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Normalize `(show EXPR sorry)` patterns inside types → `sorry`.
///
/// In Lean 4, `show` is used for type ascription/proof goals.
/// After normalization, patterns like `(show p + q = r sorry)` remain
/// inside the type and cause parse failures.
fn normalize_show_sorry_in_parens(src: &str) -> String {
    if !src.contains("show ") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        // Look for `(show ` or ` show ` at depth > 0
        if chars[i] == '(' && i + 6 <= len {
            let peek: String = chars[i + 1..i + 6.min(len)].iter().collect();
            if peek == "show " {
                // Find matching `)` and check if content ends with `sorry)`
                let start = i;
                let mut j = i + 1;
                let mut depth = 1usize;
                while j < len && depth > 0 {
                    match chars[j] {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    if depth > 0 {
                        j += 1;
                    }
                }
                if depth == 0 {
                    // Check if the content contains "sorry" near the end
                    let inner: String = chars[start + 1..j].iter().collect();
                    if inner.trim_end().ends_with("sorry") {
                        result.push_str("sorry");
                        i = j + 1;
                        continue;
                    }
                }
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Fix `∀ i)` / `forall i)` patterns where forall without type appears inside parens.
///
/// This comes from Lean 4 patterns like `(∀ a, M a)` which after normalization become
/// something like `(fun (f : ∀ a) -> M a -> f a)` where the forall lost its body.
/// Fix: `∀ i)` → `∀ i,` (add missing comma so the forall can parse its body).
fn fix_forall_inside_fun_type(src: &str) -> String {
    if !src.contains("∀ ") && !src.contains("forall ") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        let prev_is_word = i > 0 && {
            let p = chars[i - 1];
            p.is_alphanumeric() || p == '_' || p == '\''
        };
        let is_forall_unicode = chars[i] == '\u{2200}' && !prev_is_word;
        let is_forall_word = !prev_is_word
            && i + 6 <= len
            && chars[i..i + 6].iter().collect::<String>() == "forall"
            && (i + 6 >= len || {
                let next = chars[i + 6];
                !next.is_alphanumeric() && next != '_' && next != '\''
            });
        if is_forall_unicode || is_forall_word {
            let kw_len = if is_forall_unicode { 1 } else { 6 };
            let kw: String = chars[i..i + kw_len].iter().collect();
            // Check if the pattern is `forall IDENT)` (no comma before close paren)
            let mut j = i + kw_len;
            while j < len && chars[j] == ' ' {
                j += 1;
            }
            // Scan ident(s) - stop at `)`, `,`, `:`
            let ident_start = j;
            while j < len
                && (chars[j].is_alphanumeric()
                    || chars[j] == '_'
                    || chars[j] == '\''
                    || chars[j] == ' ')
            {
                // Only continue if ident chars followed by space then more ident chars
                if chars[j] == ' ' {
                    // Check if next non-space is ident-like or special
                    let mut k = j + 1;
                    while k < len && chars[k] == ' ' {
                        k += 1;
                    }
                    if k < len
                        && (chars[k].is_alphabetic() || chars[k] == '_')
                        && !(k + 1 < len && chars[k] == '-' && chars[k + 1] == '>')
                    {
                        j = k;
                    } else {
                        break;
                    }
                } else {
                    j += 1;
                }
            }
            let idents: String = chars[ident_start..j].iter().collect();
            let idents_trimmed = idents.trim();
            // Skip spaces
            while j < len && chars[j] == ' ' {
                j += 1;
            }
            // If followed by `)`, this is `forall IDENT)` — add comma after ident
            if j < len && chars[j] == ')' && !idents_trimmed.is_empty() {
                result.push_str(&kw);
                result.push(' ');
                result.push_str(idents_trimmed);
                result.push(',');
                // Don't consume the `)`, let it be part of the body
                i = j;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Fix `∀ IDENT,) -> BODY` or `forall IDENT,) -> BODY` patterns.
///
/// When `(f : ∀ i, F i)` gets broken into `(f : ∀ i,) -> F i` by intermediate
/// normalizations, this moves the body back inside the parens:
/// `(f : ∀ i,) -> F i` → `(f : ∀ i, F i)`
fn fix_forall_empty_body(src: &str) -> String {
    // Look for `,) ->` pattern preceded by a forall/∀
    if !src.contains(",) ->") {
        return src.to_string();
    }
    let mut s = src.to_string();
    // Repeatedly fix the pattern
    for _ in 0..10 {
        if let Some(fix) = fix_forall_empty_body_once(&s) {
            s = fix;
        } else {
            break;
        }
    }
    s
}

fn fix_forall_empty_body_once(src: &str) -> Option<String> {
    // Find `,) ->`
    let pat = ",) ->";
    let pos = src.find(pat)?;
    // Check that before the `,)` there's a `∀` or `forall` inside the same paren group
    let before = &src[..pos];
    // Find the matching open `(` for the `)` at pos+1
    let _paren_close = pos + 1; // the `)` position
    let mut depth = 0usize;
    let mut paren_open = None;
    let chars: Vec<char> = before.chars().collect();
    for (idx, &ch) in chars.iter().enumerate().rev() {
        match ch {
            ')' | ']' | '}' => depth += 1,
            '(' | '[' | '{' => {
                if depth == 0 {
                    paren_open = Some(idx);
                    break;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    let paren_open = paren_open?;
    let inner: String = chars[paren_open + 1..].iter().collect();
    // Check if the inner content has ∀ or forall
    if !inner.contains('∀') && !inner.contains("forall") {
        return None;
    }
    // Now we need to find the body after `) ->` and move it inside.
    // The body extends until the next `)` at depth 0 (the matching close paren)
    let after_arrow = &src[pos + pat.len()..];
    let after_trim = after_arrow.trim_start();
    let ws_len = after_arrow.len() - after_trim.len();
    // Scan to find the end of the body (next `)` at depth 0, or `,` at depth 0, or `:=`)
    let body_chars: Vec<char> = after_trim.chars().collect();
    let body_len = body_chars.len();
    let mut body_end = body_len;
    let mut bd = 0usize;
    let mut j = 0;
    while j < body_len {
        match body_chars[j] {
            '(' | '[' | '{' => {
                bd += 1;
                j += 1;
            }
            ')' | ']' | '}' if bd == 0 => {
                body_end = j;
                break;
            }
            ')' | ']' | '}' => {
                bd = bd.saturating_sub(1);
                j += 1;
            }
            ':' if bd == 0 && j + 1 < body_len && body_chars[j + 1] == '=' => {
                body_end = j;
                break;
            }
            ',' if bd == 0 => {
                body_end = j;
                break;
            }
            _ => {
                j += 1;
            }
        }
    }
    let body: String = body_chars[..body_end].iter().collect();
    let body = body.trim_end();
    if body.is_empty() {
        return None;
    }
    // Reconstruct: before_paren_open + `(` + inner + ` ` + body + `)` + rest
    let before_open: String = chars[..paren_open].iter().collect();
    let rest_start = pos + pat.len() + ws_len + body_end;
    let rest = &src[rest_start..];
    let result = format!("{before_open}({inner} {body}){rest}");
    Some(result)
}

/// Lean 4 anonymous struct constructors like `{ toFun := ..., map_add' := ... }`
/// can't be parsed by OxiLean. Replace the entire struct literal with `sorry`.
#[allow(dead_code)]
fn fix_struct_literal_proofs(src: &str) -> String {
    if !src.contains("= {") {
        return src.to_string();
    }
    // Only handle `= { ... := ...` patterns (not just any `= {`)
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        // Look for `= {` at depth 0 that's likely after `:= sorry` was removed
        // Pattern: `= { (IDENT.IDENT) IDENT IDENT ...`
        if i + 3 < len
            && chars[i] == '='
            && chars[i + 1] == ' '
            && chars[i + 2] == '{'
            && chars[i + 3] == ' '
        {
            // Check: is there a `:=` inside the braces?
            let brace_start = i + 2;
            let mut j = brace_start + 1;
            let mut depth = 1usize;
            let mut has_assign = false;
            while j < len && depth > 0 {
                match chars[j] {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    ':' if j + 1 < len && chars[j + 1] == '=' => {
                        has_assign = true;
                    }
                    _ => {}
                }
                if depth > 0 {
                    j += 1;
                }
            }
            if depth == 0 && has_assign {
                // Replace `= { ... }` with `:= sorry`
                // Check if this is preceded by `:` to avoid `:= := sorry`
                let before: String = result.chars().collect();
                if before.trim_end().ends_with(':') {
                    result.push_str("= sorry");
                } else {
                    result.push_str(":= sorry");
                }
                i = j + 1;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Normalize remaining `by <tactic>` inside parentheses.
///
/// Handles patterns like `ident'(... by tactic)` → `ident'(sorry)`.
/// This catches cases not handled by `normalize_inline_by`, where `by` appears
/// after other content inside parens (not at the start).
fn normalize_remaining_by_in_parens(src: &str) -> String {
    if !src.contains(" by ") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        // Look for ` by ` at depth > 0 (inside parens)
        if i + 4 <= len
            && chars[i] == ' '
            && chars[i + 1] == 'b'
            && chars[i + 2] == 'y'
            && chars[i + 3] == ' '
        {
            // Check if we're inside parentheses by scanning backward
            let depth = count_paren_depth(&result);
            if depth > 0 {
                // Skip everything until matching close paren
                let mut j = i + 4;
                let mut d = 0usize;
                while j < len {
                    match chars[j] {
                        '(' | '[' | '{' => {
                            d += 1;
                            j += 1;
                        }
                        ')' | ']' | '}' if d == 0 => break,
                        ')' | ']' | '}' => {
                            d = d.saturating_sub(1);
                            j += 1;
                        }
                        ',' if d == 0 => break,
                        _ => j += 1,
                    }
                }
                result.push_str(" sorry");
                i = j;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Count current parenthesis depth by scanning forward through result string.
fn count_paren_depth(s: &str) -> i32 {
    let mut depth: i32 = 0;
    for ch in s.chars() {
        match ch {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            _ => {}
        }
    }
    depth
}

/// Strip `!` postfix from identifiers.
///
/// Lean 4 uses `l!` for notation (like array element access with panic).
/// OxiLean doesn't support this, so strip the `!`.
fn normalize_exclamation_postfix(src: &str) -> String {
    if !src.contains('!') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        if chars[i] == '!'
            && i > 0
            && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_' || chars[i - 1] == '\'')
        {
            // Skip the `!` — it's a postfix on an identifier
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize empty list literal `[]` → `List.nil` in expression positions.
///
/// After normalization, `[]` can appear in type expressions. OxiLean parser
/// may not handle bare `[]`, so replace with `List.nil`.
#[allow(dead_code)]
fn normalize_empty_list_literal(src: &str) -> String {
    if !src.contains("[]") {
        return src.to_string();
    }
    let mut result = src.to_string();
    // Replace various positions of `[]` → `ListNil`
    result = result.replace("= []", "= ListNil");
    result = result.replace(" [] ", " ListNil ");
    result = result.replace("[],", "ListNil,");
    result = result.replace("([]", "(ListNil");
    result = result.replace("[] ", "ListNil ");
    result
}

/// A list literal after `Append`: `l Append [a]` → `l Append (a)`.
fn normalize_bracket_ident_artifact(src: &str) -> String {
    let mut result = src.to_string();
    // `Append [expr]` → `Append (expr)` (list literal in append context)
    if result.contains("Append [") {
        let chars: Vec<char> = result.chars().collect();
        let mut new_result = String::with_capacity(result.len());
        let mut i = 0;
        let pattern = "Append [";
        while i < chars.len() {
            let rest: String = chars[i..].iter().take(pattern.len()).collect();
            if rest == pattern {
                // Find matching ] at proper depth
                let after_bracket = i + pattern.len();
                let mut depth = 1usize;
                let mut j = after_bracket;
                while j < chars.len() && depth > 0 {
                    match chars[j] {
                        '[' => depth += 1,
                        ']' => depth -= 1,
                        _ => {}
                    }
                    if depth > 0 {
                        j += 1;
                    }
                }
                if depth == 0 {
                    // Replace [content] with (content)
                    let inner: String = chars[after_bracket..j].iter().collect();
                    new_result.push_str("Append (");
                    new_result.push_str(inner.trim());
                    new_result.push(')');
                    i = j + 1; // skip past ]
                } else {
                    new_result.push_str("Append ");
                    i += pattern.len();
                }
            } else {
                new_result.push(chars[i]);
                i += 1;
            }
        }
        result = new_result;
    }
    result
}

/// Fix truncated declarations that end without `:= sorry`.
///
/// Strip `by` in type position — tactic-computed types from truncated multi-line decls.
/// Pattern: `, by ...` or `), by ...` at end of type.
/// Example: `forall (...), by let semiring := ...` → `forall (...), _ := sorry`
/// Works both when `:= sorry` is already present and when not present (truncated
/// declarations). Term-level `let` is translated by `normalize_let_terms`, not stripped.
fn strip_by_in_type_position(src: &str) -> String {
    // Determine the search region: if `:= sorry` is present, only look before it.
    // (The let/by patterns are in the TYPE, not in the proof body.)
    let search_end = src.find(":= sorry").unwrap_or(src.len());
    let search_region = &src[..search_end];

    // Look for `, by ` or `) by ` or `: by ` patterns at depth 0
    let patterns = [", by ", ") by ", ": by "];
    for pat in &patterns {
        if let Some(pos) = search_region.rfind(pat) {
            // Check this is at depth 0
            let before = &src[..pos];
            let mut depth: i32 = 0;
            for ch in before.chars() {
                match ch {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => depth -= 1,
                    _ => {}
                }
            }
            if depth <= 0 {
                let keep_len = if pat.starts_with(')') || pat.starts_with(':') {
                    pos + 1 // keep the `)` or `:`
                } else {
                    pos // keep up to before the pattern
                };
                let prefix = src[..keep_len].trim_end();
                return format!("{prefix}, _ := sorry");
            }
        }
    }
    src.to_string()
}

/// Some multi-line declarations get truncated during extraction, leaving
/// a declaration without a body. Add `:= sorry` if missing.
fn fix_truncated_decl(src: &str) -> String {
    let trimmed = src.trim_end();
    // Only for decl-like strings
    if !(trimmed.starts_with("theorem ")
        || trimmed.starts_with("lemma ")
        || trimmed.starts_with("def ")
        || trimmed.starts_with("axiom "))
    {
        return src.to_string();
    }
    if trimmed.contains(":=") {
        return src.to_string();
    }
    // No `:=` found — add `:= sorry`
    format!("{trimmed} := sorry")
}

/// Balance unclosed parentheses before `:= sorry`.
///
/// After normalization, some declarations end up with unmatched `(` before `:= sorry`.
/// Add missing `)` to balance them.
fn balance_parens_before_sorry(src: &str) -> String {
    if let Some(pos) = src.rfind(":= sorry") {
        let before = &src[..pos];
        let mut depth: i32 = 0;
        for ch in before.chars() {
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
        }
        if depth > 0 {
            let closing = ")".repeat(depth as usize);
            return format!("{}{} := sorry", before.trim_end(), closing);
        }
        if depth < 0 {
            // Excess closing parens — strip trailing ')' from the type before `:= sorry`
            let excess = (-depth) as usize;
            let mut trimmed = before.trim_end().to_string();
            let mut removed = 0usize;
            while removed < excess {
                if trimmed.ends_with(')') {
                    trimmed.pop();
                    trimmed = trimmed.trim_end().to_string();
                    removed += 1;
                } else {
                    break;
                }
            }
            return format!("{} := sorry", trimmed);
        }
    }
    src.to_string()
}

/// Extended destructuring binder normalization.
///
/// Handles patterns missed by `normalize_destructuring_binders`:
/// - `fun ((a, b) : T) ->` with nested parens
/// - `(fun ((a, b) : T) -> body)` in SetOf context
/// - Multi-level: `fun ((a, (b, c)) : T) ->`
fn normalize_destructuring_binders_v2(src: &str) -> String {
    let mut result = src.to_string();
    // Handle `fun (((ident, ident), ident) ...)` patterns that weren't caught
    // by the main pass. Do a simple regex-like scan.
    // Pattern: SetOf (fun ((a, b) : T) -> body)
    // → SetOf (fun (a_b_ : T) -> body)
    let max_iter = 10;
    for _ in 0..max_iter {
        if !result.contains("fun ((")
            && !result.contains("forall ((")
            && !result.contains("\u{2200} ((")
        {
            break;
        }
        let before = result.clone();
        result = normalize_destructuring_binders(&result);
        if result == before {
            break;
        }
    }
    result
}

/// Normalize `show ... by ...` patterns in proof bodies.
/// After proof replacement, some `show P by tactic` remain. Replace with `sorry`.
fn normalize_show_by(src: &str) -> String {
    if !src.contains(" show ") {
        return src.to_string();
    }
    // If we already have `:= sorry` and then ` show ... by ...`, just truncate
    if let Some(sorry_pos) = src.find(":= sorry") {
        let after_sorry = &src[sorry_pos + 8..];
        if after_sorry.contains(" show ") {
            return src[..sorry_pos + 8].to_string();
        }
    }
    // If `:= show ... by ...` → `:= sorry`
    if let Some(pos) = src.find(":= show ") {
        return format!("{} := sorry", src[..pos].trim_end());
    }
    src.to_string()
}

/// Normalize `if cond then e1 else e2` in type position to `(ite cond e1 e2)`.
/// Only handles simple cases where if/then/else appear before `:=`.
fn normalize_if_then_else_in_type(src: &str) -> String {
    if !src.contains(" if ") || !src.contains(" then ") {
        return src.to_string();
    }
    // If the `if` is after `:= sorry`, it's already in proof position — skip
    if let Some(sorry_pos) = src.find(":= sorry") {
        let before_sorry = &src[..sorry_pos];
        if !before_sorry.contains(" if ") {
            return src.to_string();
        }
    }
    // Simple approach: find `if COND then THEN_EXPR else ELSE_EXPR` at depth 0
    // and replace with `(ite COND THEN_EXPR ELSE_EXPR)`
    let mut result = src.to_string();
    // Handle one occurrence at a time (up to 5 iterations)
    for _ in 0..5 {
        if let Some(if_pos) = result.find(" if ") {
            let after_if = &result[if_pos + 4..];
            if let Some(then_rel) = find_keyword_depth0(after_if, " then ") {
                let cond = &after_if[..then_rel];
                let after_then = &after_if[then_rel + 6..];
                if let Some(else_rel) = find_keyword_depth0(after_then, " else ") {
                    let then_expr = &after_then[..else_rel];
                    let else_start = then_rel + 6 + else_rel + 6;
                    // Find end of else expression (next `:=`, `,`, or end)
                    let else_end = find_expr_end(&after_if[else_start..]);
                    let else_expr = &after_if[else_start..else_start + else_end];
                    let replacement = format!(
                        " (ite {} {} {})",
                        cond.trim(),
                        then_expr.trim(),
                        else_expr.trim()
                    );
                    let full_end = if_pos + 4 + else_start + else_end;
                    result = format!(
                        "{}{}{}",
                        &result[..if_pos],
                        replacement,
                        &result[full_end..]
                    );
                    continue;
                }
            }
        }
        break;
    }
    result
}

/// Find a keyword at depth 0 in `src`. Returns byte offset or None.
fn find_keyword_depth0(src: &str, keyword: &str) -> Option<usize> {
    let mut depth = 0usize;
    let bytes = src.as_bytes();
    let kw_bytes = keyword.as_bytes();
    let kw_len = kw_bytes.len();
    let len = bytes.len();
    let mut i = 0;
    while i + kw_len <= len {
        match bytes[i] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            _ if depth == 0 && &bytes[i..i + kw_len] == kw_bytes => {
                return Some(i);
            }
            _ => {
                i += 1;
            }
        }
    }
    None
}

/// Find end of an expression — stop at `:=`, `,` at depth 0, or end of string.
fn find_expr_end(src: &str) -> usize {
    let mut depth = 0usize;
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        match bytes[i] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                if depth == 0 {
                    return i;
                }
                depth -= 1;
                i += 1;
            }
            b':' if depth == 0 && i + 1 < len && bytes[i + 1] == b'=' => {
                return i;
            }
            b',' if depth == 0 => {
                return i;
            }
            _ => {
                i += 1;
            }
        }
    }
    len
}

fn fix_sorry_inside_parens(src: &str) -> String {
    if let Some(pos) =
        super::normalize_2::find_top_level_assign(src).filter(|&p| src[p..].starts_with(":= sorry"))
    {
        let after = src[pos + 8..].trim();
        if !after.is_empty()
            && (after.starts_with(')') || after.starts_with(']') || after.starts_with('}'))
        {
            return src[..pos + 8].to_string();
        }
    }
    src.to_string()
}

/// Convert `{x : T} ->` patterns to `(x : T) ->` at the type level.
///
/// In Lean 4, `{x : T} → body` means an implicit Pi type.
/// OxiLean doesn't support this syntax, so convert to explicit arrow.
fn normalize_implicit_arrow_binders(src: &str) -> String {
    if !src.contains('}') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        if chars[i] == '{' {
            // Find the matching `}` and check if followed by ` ->`
            let start = i;
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut has_colon = false;
            while j < len && depth > 0 {
                match chars[j] {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    ':' if depth == 1 => {
                        let next = if j + 1 < len { chars[j + 1] } else { ' ' };
                        if next != '=' {
                            has_colon = true;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if depth == 0 && has_colon {
                // Check if followed by ` ->` or ` → `
                let rest: String = chars[j..].iter().collect();
                let rest_trimmed = rest.trim_start();
                if rest_trimmed.starts_with("->") || rest_trimmed.starts_with('\u{2192}') {
                    let inner: String = chars[start + 1..j - 1].iter().collect();
                    result.push('(');
                    result.push_str(inner.trim());
                    result.push(')');
                    i = j;
                    continue;
                }
            }
            result.push(chars[i]);
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize destructuring binders: `fun ((a, b) : T) ->` → `fun (ab_ : T) ->`
/// Lean 4 allows tuple destructuring in lambda binders; OxiLean does not.
fn normalize_destructuring_binders(src: &str) -> String {
    let mut result = src.to_string();
    // Handle both `fun ((ident, ident, ...) : T) ->` and `forall ((ident, ident, ...) : T), body`
    for keyword in &["fun", "forall", "\u{2200}"] {
        let pattern = format!("{keyword} ((");
        let pat_len = pattern.len();
        while let Some(kw_pos) = result.find(&pattern) {
            let after = &result[kw_pos + pat_len..]; // after "keyword (("
                                                     // Find matching `)` for inner parens
            let mut depth = 1usize;
            let mut inner_close = None;
            for (i, ch) in after.char_indices() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            inner_close = Some(i);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(ic) = inner_close {
                let inner = &after[..ic]; // e.g. "r, m"
                let rest_after_inner = &after[ic + 1..]; // after inner ")"
                                                         // Check if followed by ` : T) ->` or just `)`
                if rest_after_inner.starts_with(" : ") || rest_after_inner.starts_with(')') {
                    // Generate replacement name from inner idents
                    let replacement_name: String = inner
                        .split(',')
                        .map(|s| s.trim())
                        .filter(|s| !s.is_empty())
                        .collect::<Vec<_>>()
                        .join("_")
                        + "_";
                    let old = format!("{keyword} (({inner})");
                    let new = format!("{keyword} ({replacement_name}");
                    result = result.replacen(&old, &new, 1);
                } else {
                    break; // don't loop forever
                }
            } else {
                break;
            }
        }
    }
    result
}
/// Convert `{binders}` to `(binders)` when they appear in forall/exists binder position.
/// E.g., `∀ (n : _) {α β : T}, body` → `∀ (n : _) (α β : T), body`
fn normalize_implicit_forall_binders(src: &str) -> String {
    if !src.contains('{') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        if chars[i] == '{' {
            // Check if we're in a forall/exists binder context:
            // Look backward for ∀/forall/exists, possibly with intervening binders
            let trimmed = result.trim_end();
            let in_quantifier_context = trimmed.ends_with(')')
                || trimmed.ends_with('\u{2200}')
                || trimmed.ends_with("forall")
                || trimmed.ends_with("exists");
            if in_quantifier_context {
                // Check if this is a typed binder (has `:` at depth 1)
                let start = i;
                let mut j = i + 1;
                let mut depth = 1usize;
                let mut has_colon = false;
                while j < len && depth > 0 {
                    match chars[j] {
                        '{' => depth += 1,
                        '}' => {
                            depth -= 1;
                        }
                        ':' if depth == 1 => {
                            let next = if j + 1 < len { chars[j + 1] } else { ' ' };
                            if next != '=' {
                                has_colon = true;
                            }
                        }
                        _ => {}
                    }
                    j += 1;
                }
                if depth == 0 && has_colon {
                    // Convert {binders} → (binders)
                    let inner: String = chars[start + 1..j - 1].iter().collect();
                    result.push('(');
                    result.push_str(inner.trim());
                    result.push(')');
                    i = j;
                    continue;
                }
            }
            result.push(chars[i]);
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

// The rest of the module, split for the 2,000-line limit (same module, same items).
include!("normalize_part_b.rs");
include!("normalize_part_c.rs");
