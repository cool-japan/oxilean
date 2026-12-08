//! Operands that a notation carries in brackets, and postfix notations glued to an operand.
//!
//! The pass runs early in the pipeline, while the text is still in Mathlib's own spelling (before
//! `ℤ` becomes `Int`, before the generic `→` / `≃` replacements and before the single-letter
//! replacements `ᵒ → o`, `ₗ → l`). Every notation becomes a word between spaces and every operand
//! of the notation stays in the text, in parentheses, in the order of the source:
//!
//! - `M →ₗ[R] N` → `M  LinearMap (R)  N`, `G →+c[a, b] H` → `G  AddConstMap (a) (b)  H`;
//! - `f =O[l] g` → `f  IsBigO (l)  g`, `a ≡ b [MOD n]` → `a ≡ b  NatModEq (n)`;
//! - `IsOpen[t] s` → `IsOpen (t) s`, `𝓝[s] x` → `NhdsWithin (s) x`, `ℤ_[p]` → `(PadicInt (p))`;
//! - `R[X]` → `(Polynomial R)`, `R⟦X⟧` → `(PowerSeries R)`, `l[i]` → `(Subscripted l (i))`;
//! - `M₀⁰` → `(nonZeroDivisors M₀)`, `a⁺ᵐ` → `(OneLePart a)`, `a′` → `(DifferentialDeriv a)` (the
//!   postfix type notations `Cᵒᵖ`, `Mˣ`, `αᵒᵈ`, … are normalize_postfix.rs's
//!   `normalize_postfix_type_notations`, which runs just before this pass);
//! - `!![a, b; c, d]` → `(Matrix.of ![![a, b], ![c, d]])`.
//!
//! A notation that Mathlib spells the same way for several meanings gets a specific word only
//! where its own text decides the meaning (`K⟮X⟯` → `(RatFunc K)`, `f⟦n⟧'` → `(ShiftMap f (n))`,
//! `R[X][Y]`, `Ω[S⁄R]`, `K[n√a]`, `ℤ√d`); everywhere else it gets a neutral word that keeps head
//! and operands (`a ~[R] b` → `a  TildeBracketRel (R)  b`, `X⟦n⟧` → `(WhiteBracketApp X (n))`,
//! `F⟮α⟯` → `(FlatParenApp F (α))`, `L[[A]]` → `(DoubleSubscripted L (A))`, `K⁺` →
//! `(PostfixPlus K)`). `h[X]` is the polynomial ring only when the declaration binds no `X`.

use super::scan::{is_closer, is_opener, top_level_colon, top_level_word};

/// Infix notations whose operands stand in brackets right after the symbol, with the word each
/// one becomes (Mathlib's constant where there is one): `M →ₗ[R] N` → `M  LinearMap (R)  N`.
/// The longest symbol that matches wins.
const BRACKET_INFIXES: &[(&str, &str)] = &[
    // Linear and semilinear maps and equivalences.
    ("\u{2192}\u{2097}", "LinearMap"),               // →ₗ
    ("\u{2192}\u{2097}\u{22C6}", "StarLinearMap"),   // →ₗ⋆
    ("\u{2192}\u{209B}\u{2097}", "SemilinearMap"),   // →ₛₗ
    ("\u{2192}\u{2097}.", "LinearPMap"),             // →ₗ.
    ("\u{2192}\u{209B}\u{2097}.", "LinearPMap"),     // →ₛₗ.
    ("\u{2243}\u{2097}", "LinearEquiv"),             // ≃ₗ
    ("\u{2243}\u{2097}\u{22C6}", "StarLinearEquiv"), // ≃ₗ⋆
    ("\u{2243}\u{209B}\u{2097}", "SemilinearEquiv"), // ≃ₛₗ
    ("\u{2192}\u{2097}\u{1D62}", "LinearIsometry"),  // →ₗᵢ
    ("\u{2192}\u{2097}\u{1D62}\u{22C6}", "StarLinearIsometry"), // →ₗᵢ⋆
    ("\u{2192}\u{209B}\u{2097}\u{1D62}", "SemilinearIsometry"), // →ₛₗᵢ
    ("\u{2243}\u{2097}\u{1D62}", "LinearIsometryEquiv"), // ≃ₗᵢ
    (
        "\u{2243}\u{2097}\u{1D62}\u{22C6}",
        "StarLinearIsometryEquiv",
    ), // ≃ₗᵢ⋆
    (
        "\u{2243}\u{209B}\u{2097}\u{1D62}",
        "SemilinearIsometryEquiv",
    ), // ≃ₛₗᵢ
    ("\u{2192}\u{2098}\u{2097}", "MultilinearMap"),  // →ₘₗ
    (
        "\u{2192}\u{2098}\u{209B}\u{2097}",
        "SemilinearMultilinearMap",
    ), // →ₘₛₗ
    ("\u{2192}\u{209A}", "PositiveLinearMap"),       // →ₚ
    ("\u{2192}P", "PositiveContinuousLinearMap"),    // →P
    ("\u{2192}\u{209A}\u{2097}", "PolynomialLaw"),   // →ₚₗ
    // Algebra, coalgebra and bialgebra maps.
    ("\u{2192}\u{2090}", "AlgHom"),                              // →ₐ
    ("\u{2243}\u{2090}", "AlgEquiv"),                            // ≃ₐ
    ("\u{2192}\u{2090}\u{1D4D}", "GradedAlgHom"),                // →ₐᵍ
    ("\u{2192}\u{2090}c", "BialgHom"),                           // →ₐc
    ("\u{2243}\u{2090}c", "BialgEquiv"),                         // ≃ₐc
    ("\u{2192}\u{2097}c", "CoalgHom"),                           // →ₗc
    ("\u{2243}\u{2097}c", "CoalgEquiv"),                         // ≃ₗc
    ("\u{2192}\u{2099}\u{2090}", "NonUnitalAlgHom"),             // →ₙₐ
    ("\u{2192}\u{209B}\u{2099}\u{2090}", "NonUnitalAlgSemiHom"), // →ₛₙₐ
    ("\u{2192}\u{22C6}\u{2090}", "StarAlgHom"),                  // →⋆ₐ
    ("\u{2192}\u{22C6}\u{2099}\u{2090}", "NonUnitalStarAlgHom"), // →⋆ₙₐ
    ("\u{2243}\u{22C6}\u{2090}", "StarAlgEquiv"),                // ≃⋆ₐ
    ("\u{2192}A", "ContinuousAlgHom"),                           // →A
    ("\u{2243}A", "ContinuousAlgEquiv"),                         // ≃A
    // Continuous linear maps.
    ("\u{2192}L", "ContinuousLinearMap"),                // →L
    ("\u{2192}L\u{22C6}", "StarContinuousLinearMap"),    // →L⋆
    ("\u{2192}SL", "ContinuousSemilinearMap"),           // →SL
    ("\u{2243}L", "ContinuousLinearEquiv"),              // ≃L
    ("\u{2243}L\u{22C6}", "StarContinuousLinearEquiv"),  // ≃L⋆
    ("\u{2243}SL", "ContinuousSemilinearEquiv"),         // ≃SL
    ("\u{2192}L_c", "CompactConvergenceCLM"),            // →L_c
    ("\u{2192}SL_c", "SemilinearCompactConvergenceCLM"), // →SL_c
    ("\u{2192}L\u{209A}\u{209C}", "PointwiseConvergenceCLM"), // →Lₚₜ
    (
        "\u{2192}SL\u{209A}\u{209C}",
        "SemilinearPointwiseConvergenceCLM",
    ), // →SLₚₜ
    ("\u{2192}L\u{1D64}", "UniformConvergenceCLM"),      // →Lᵤ
    ("\u{2192}SL\u{1D64}", "SemilinearUniformConvergenceCLM"), // →SLᵤ
    ("\u{2192}WOT", "ContinuousLinearMapWOT"),           // →WOT
    ("\u{2192}SWOT", "SemilinearContinuousLinearMapWOT"), // →SWOT
    // Affine maps.
    ("\u{2192}\u{1D43}", "AffineMap"),                   // →ᵃ
    ("\u{2243}\u{1D43}", "AffineEquiv"),                 // ≃ᵃ
    ("\u{2192}\u{1D2C}", "ContinuousAffineMap"),         // →ᴬ
    ("\u{2243}\u{1D2C}", "ContinuousAffineEquiv"),       // ≃ᴬ
    ("\u{2192}\u{1D43}\u{2071}", "AffineIsometry"),      // →ᵃⁱ
    ("\u{2243}\u{1D43}\u{2071}", "AffineIsometryEquiv"), // ≃ᵃⁱ
    // Measure theory and function spaces.
    ("\u{2192}\u{2098}", "AEEqFun"),                 // →ₘ
    ("\u{2192}\u{2081}", "LpOne"),                   // →₁
    ("\u{2192}\u{2081}\u{209B}", "LpOneSimpleFunc"), // →₁ₛ
    ("\u{2192}\u{2082}", "LpTwo"),                   // →₂
    ("\u{2192}\u{1D64}", "UniformOnFun"),            // →ᵤ
    ("\u{2192}\u{1D47}\u{1D43}", "BoxAdditiveMap"),  // →ᵇᵃ
    // Equivariant maps, additive-constant maps, Frobenius-semilinear maps.
    ("\u{2192}\u{2091}", "MulActionHom"),                   // →ₑ
    ("\u{2192}\u{2091}+", "DistribMulActionHom"),           // →ₑ+
    ("\u{2192}\u{2091}+*", "MulSemiringActionHom"),         // →ₑ+*
    ("\u{2192}\u{2091}*", "MulDistribMulActionHom"),        // →ₑ*
    ("\u{2192}+c", "AddConstMap"),                          // →+c
    ("\u{2243}+c", "AddConstEquiv"),                        // ≃+c
    ("\u{2192}\u{1DA0}\u{02E1}", "FrobeniusSemilinearMap"), // →ᶠˡ
    ("\u{2243}\u{1DA0}\u{02E1}", "FrobeniusSemilinearEquiv"), // ≃ᶠˡ
    ("\u{2192}\u{1DA0}\u{2071}", "IsocrystalHom"),          // →ᶠⁱ
    ("\u{2243}\u{1DA0}\u{2071}", "IsocrystalEquiv"),        // ≃ᶠⁱ
    // Maps over a language, an action or an enriching category.
    ("\u{2192}", "BracketHom"),                  // →[M]
    ("\u{2243}", "BracketEquiv"),                // ≃[L]
    ("\u{21AA}", "BracketEmbedding"),            // ↪[L]
    ("\u{21AA}\u{2091}", "ElementaryEmbedding"), // ↪ₑ[L]
    ("\u{2243}\u{209A}", "BracketPartialEquiv"), // ≃ₚ[L]
    ("\u{2245}", "ElementarilyEquivalent"),      // ≅[L]
    ("\u{27F6}", "EnrichedHom"),                 // ⟶[V]
    ("\u{2243}\u{2098}", "Diffeomorph"),         // ≃ₘ[𝕜]
    // Tensor products and convolutions.
    ("\u{2297}", "TensorProd"),                    // ⊗[R]
    ("\u{2297}\u{209C}", "Tmul"),                  // ⊗ₜ[R]
    ("\u{2297}\u{2096}\u{209C}", "KroneckerTMul"), // ⊗ₖₜ[R]
    ("\u{22C6}", "Convolution"),                   // ⋆[L, μ]
    ("\u{22C6}\u{208A}", "AddConvolution"),        // ⋆₊[L]
    ("\u{22C6}\u{2097}", "LConvolution"),          // ⋆ₗ[μ]
    ("\u{22C6}\u{2098}\u{2097}", "MLConvolution"), // ⋆ₘₗ[μ]
    // Relations along a filter or a measure.
    ("=\u{1D50}", "AEEq"),                       // =ᵐ[μ]
    ("\u{2264}\u{1D50}", "AELE"),                // ≤ᵐ[μ]
    ("=\u{1DA0}", "FilterEventualEq"),           // =ᶠ[l]
    ("\u{2264}\u{1DA0}", "EventuallyLE"),        // ≤ᶠ[l]
    ("\u{2261}\u{1D50}", "AEIndistinguishable"), // ≡ᵐ[P]
    // `u ~[l] v` (asymptotic equivalence) and `a ~[R] b` (a pair in the relation `R`) share the
    // spelling: a neutral word that keeps the bracket's operand.
    ("~", "TildeBracketRel"),           // ~[l], ~[R]
    ("=O", "IsBigO"),                   // =O[l]
    ("=o", "IsLittleO"),                // =o[l]
    ("=\u{0398}", "IsTheta"),           // =Θ[l]
    ("\u{27C2}\u{1D62}", "IndepFun"),   // ⟂ᵢ[μ]
    ("\u{227C}", "MonomialLE"),         // ≼[m]
    ("\u{227A}", "MonomialLT"),         // ≺[m]
    ("\u{227C}'", "MonomialWithBotLE"), // ≼'[m]
    ("\u{227A}'", "MonomialWithBotLT"), // ≺'[m]
    ("\u{2264}", "LEAt"),               // ≤[i]
];

/// Prefix notations `⋀[R]^n M` and `⨂[R]^n M`: the word, and the word when the power and the
/// module follow.
const POWER_PREFIXES: &[(&str, &str)] = &[
    ("\u{22C0}", "ExteriorPower"), // ⋀[R]^n M
    ("\u{2A02}", "TensorPower"),   // ⨂[R]^n M
];

/// Names that take an instance or a set in brackets glued to the name: `IsOpen[t] s`,
/// `MDiffAt[s] f x`, `cov[X, Y; μ]`. The name stays, the operands follow it in parentheses.
const BRACKET_NAMES: &[&str] = &[
    "IsOpen",
    "IsClosed",
    "IsClopen",
    "Measurable",
    "MeasurableSet",
    "AEMeasurable",
    "StronglyMeasurable",
    "AEStronglyMeasurable",
    "Measure",
    "Continuous",
    "UniformContinuous",
    "closure",
    "interior",
    "MDiffAt",
    "MDiff",
    "CMDiffAt",
    "CMDiff",
    "UniqueMDiffAt",
    "UniqueMDiff",
    "HasMFDerivAt",
    "mfderiv",
    "tangentMap",
    "ordCompl",
    "ordProj",
    "local_hAdd",
    "local_hMul",
    "line",
    "cov",
    "Var",
    "eVar",
    "\u{03BC}HE", // μHE
    "Sym",
];

/// Names glued to a bracket that the notation replaces whole: `ℤ_[p]` → `(PadicInt (p))`.
const BRACKET_CONSTANTS: &[(&str, &str)] = &[
    ("\u{2124}_", "PadicInt"),     // ℤ_[p]
    ("\u{211A}_", "Padic"),        // ℚ_[p]
    ("\u{2102}_", "PadicComplex"), // ℂ_[p]
    ("\u{0394}_", "FwdDiff"),      // Δ_[h]
];

/// Postfix notations glued to their operand, with the constant each one applies:
/// `M₀⁰` → `(nonZeroDivisors M₀)`. The longest suffix that matches wins.
///
/// `⁺` is `posPart` in `Mathlib.Algebra.Notation`, but local notations give it other meanings
/// (`i⁺` is `Order.succ i` in `FieldTheory.CardinalEmb`, `K⁺` the maximal real subfield in
/// `NumberField.CMField`, `log⁺` is `Real.posLog`), so it gets a neutral word.
const POSTFIXES: &[(&str, &str)] = &[
    ("\u{2070}", "nonZeroDivisors"),     // ⁰ (not `A⁰_ f`, `ℓ⁰(ι, E)`)
    ("\u{207A}", "PostfixPlus"),         // ⁺
    ("\u{207B}", "NegPart"),             // ⁻ (not ⁻¹)
    ("\u{207A}\u{1D50}", "OneLePart"),   // ⁺ᵐ
    ("\u{207B}\u{1D50}", "LeOnePart"),   // ⁻ᵐ
    ("\u{207A}\u{00B9}", "Unitization"), // ⁺¹
    ("\u{2032}", "DifferentialDeriv"),   // ′ (a′ = Differential.deriv a)
];

/// What the whole declaration decides about a notation inside it.
#[derive(Clone, Copy)]
struct Context {
    /// The declaration binds a variable named `X` (`{X : Ω → ℝ}`, `∀ X, …`), so `h[X]` applies
    /// `h` to that variable (`μ[X]`, the expectation of `X`) instead of being the polynomial ring
    /// `Polynomial h`.
    x_is_bound: bool,
}

/// Rewrite the notations of this module in `src` (see the module documentation).
pub(super) fn normalize_bracket_operands(src: &str) -> String {
    let ctx = Context {
        x_is_bound: binds_name(src, "X"),
    };
    rewrite_operands(src, ctx)
}

/// Whether `src` binds a variable called `name`: in a binder group of the head (a group at
/// bracket depth 0 before the declaration's `:`, or at depth 0 or 1 after its `where`, the
/// fields), whose names a `:` ends (`(x y : T)`, `{x : T}`, `⦃x : T⦄`), or after `∀`, `∃`, `λ`
/// or `fun`, as a name (`∀ x y, p`, `∃ x ∈ s, p`, `fun x => b`) or in a group
/// (`∀ (x : T) {y : U}, p`). A type ascription in a term (`(X : R[X])`, Mathlib's `aeval_X`)
/// binds nothing.
fn binds_name(src: &str, name: &str) -> bool {
    let fields = top_level_word(src, "where");
    let colon = top_level_colon(src)
        .unwrap_or(src.len())
        .min(fields.unwrap_or(src.len()));
    let mut depth = 0usize;
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        let Some(c) = rest.chars().next() else {
            break;
        };
        let head_group = (i < colon && depth == 0) || fields.is_some_and(|w| i > w && depth <= 1);
        if matches!(c, '(' | '{' | '\u{2983}') && head_group && group_binds(rest, name) {
            return true;
        }
        let after_keyword = if matches!(c, '\u{2200}' | '\u{2203}' | '\u{03BB}') {
            Some(&rest[c.len_utf8()..])
        } else if rest.starts_with("fun ") && !previous_is_word(src, i) {
            Some(&rest["fun".len()..])
        } else {
            None
        };
        if after_keyword.is_some_and(|binders| binder_list_binds(binders, name)) {
            return true;
        }
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth = depth.saturating_sub(1);
        }
        i += c.len_utf8();
    }
    false
}

/// Whether the bracket group at the start of `group` binds `name`: its names end at a `:`.
fn group_binds(group: &str, name: &str) -> bool {
    let Some(open) = group.chars().next() else {
        return false;
    };
    let names = group[open.len_utf8()..].trim_start_matches('{');
    let (found, tail) = leading_names(names, name);
    found && tail.starts_with(':') && !tail.starts_with(":=")
}

/// Whether the binders after a quantifier keyword bind `name`: bare names, then bracket groups
/// (`x y`, `(x : T) {y : U}`).
fn binder_list_binds(binders: &str, name: &str) -> bool {
    let (found, mut rest) = leading_names(binders, name);
    if found {
        return true;
    }
    while rest.starts_with(['(', '{', '\u{2983}']) {
        if group_binds(rest, name) {
            return true;
        }
        match group_end(rest) {
            Some(end) => rest = rest[end..].trim_start(),
            None => return false,
        }
    }
    false
}

/// Byte index just past the bracket group that starts `text`.
fn group_end(text: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, c) in text.char_indices() {
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(index + c.len_utf8());
            }
        }
    }
    None
}

/// The identifiers separated by white space at the start of `text`: whether one of them is
/// `name`, and the text after them (white space trimmed).
fn leading_names<'a>(text: &'a str, name: &str) -> (bool, &'a str) {
    let mut rest = text.trim_start();
    let mut found = false;
    while rest.chars().next().is_some_and(lean_id_start) {
        let end = ident_end(rest, 0);
        found |= &rest[..end] == name;
        rest = rest[end..].trim_start();
    }
    (found, rest)
}

/// Rewrite the notations of this module in `src` for a declaration described by `ctx`.
fn rewrite_operands(src: &str, ctx: Context) -> String {
    let mut out = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < src.len() {
        let rest = &src[i..];
        let Some(c) = rest.chars().next() else {
            break;
        };
        if let Some(used) = rewrite_at(src, i, &mut out, ctx) {
            i += used;
            continue;
        }
        if lean_id_start(c) && !previous_is_word(src, i) {
            // Copy the whole identifier, so that a suffix of it is never matched as a notation.
            let end = ident_end(src, i);
            out.push_str(&src[i..end]);
            i = end;
            continue;
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Try every notation of this module at byte `i` of `src`. On a match, push the rewritten text to
/// `out` and return the number of bytes consumed.
fn rewrite_at(src: &str, i: usize, out: &mut String, ctx: Context) -> Option<usize> {
    let rest = &src[i..];
    let c = rest.chars().next()?;
    if rest.starts_with("!![") {
        return matrix_literal(rest, out, ctx);
    }
    if rest.starts_with("[\u{22C0}^") {
        return alternating_arrow(rest, out, ctx);
    }
    if c == '[' && !glued_to_operand(out) {
        if let Some(used) = mod_congruence(rest, out, ctx) {
            return Some(used);
        }
    }
    if rest.starts_with("\u{2243}\u{2098}^") || rest.starts_with("\u{2243}\u{2098}\u{27EE}") {
        if let Some(used) = diffeomorph(rest, out, ctx) {
            return Some(used);
        }
    }
    if rest.starts_with("\u{1DA0}[") && out.ends_with('\u{1D538}') {
        // 𝔸ᶠ[R, K]: the finite adele ring.
        let open = '\u{1DA0}'.len_utf8();
        let close = closing_bracket(rest, open)?;
        out.truncate(out.len() - '\u{1D538}'.len_utf8());
        push_wrapped(
            out,
            "FiniteAdeleRing",
            None,
            &operand_list(&rest[open + 1..close], ctx),
        );
        return Some(close + 1);
    }
    if rest.starts_with("\u{1D48}[") && glued_to_operand(out) {
        // sᵈ[n]: the n-th iterated derived set.
        let open = '\u{1D48}'.len_utf8();
        let close = closing_bracket(rest, open)?;
        let start = operand_start(out)?;
        let operands = operand_list(&rest[open + 1..close], ctx);
        wrap_operand(out, start, "IteratedDerivedSet", &operands);
        return Some(close + 1);
    }
    if rest.starts_with("\u{27EB}_[") || rest.starts_with("\u{27EB}\u{2099}_[") {
        if let Some(used) = weighted_inner(rest, out, ctx) {
            return Some(used);
        }
    }
    if c == '\u{221A}' {
        if let Some(used) = sqrt_prefix(rest, out, ctx) {
            return Some(used);
        }
    }
    if let Some(used) = power_prefix(rest, out, ctx) {
        return Some(used);
    }
    if let Some(used) = bracket_infix(rest, out, ctx) {
        return Some(used);
    }
    if matches!(c, '[' | '\u{27E6}' | '\u{27EE}') && glued_to_operand(out) {
        return glued_bracket(rest, out, ctx);
    }
    if lean_id_start(c) && !previous_is_word(src, i) {
        if let Some(used) = cont_mdiff_map(rest, out, ctx) {
            return Some(used);
        }
        if let Some(used) = nhds_set(rest, out, ctx) {
            return Some(used);
        }
    }
    if glued_to_operand(out) {
        return postfix(rest, out);
    }
    None
}

/// `M →ₗ[R] N` and the other entries of [`BRACKET_INFIXES`] at the start of `rest`.
fn bracket_infix(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let (symbol, word) = BRACKET_INFIXES
        .iter()
        .filter(|(symbol, _)| rest.starts_with(symbol) && rest[symbol.len()..].starts_with('['))
        .max_by_key(|(symbol, _)| symbol.len())?;
    let open = symbol.len();
    let close = closing_bracket(rest, open)?;
    let operands = operand_list(&rest[open + 1..close], ctx);
    let word = match (*word, operands.len()) {
        ("IsBigO" | "IsLittleO" | "IsTheta", 2) if rest[open..close].contains(';') => {
            format!("{word}TVS")
        }
        ("IndepFun", n) if n > 1 => "CondIndepFun".to_string(),
        _ => (*word).to_string(),
    };
    push_spaced(out, &word, &operands);
    Some(close + 1)
}

/// `⋀[R]^n M` → `(ExteriorPower (R) (n) (M))`; without the power, `⋀[R]` → ` ExteriorPower (R) `.
fn power_prefix(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let (symbol, word) = POWER_PREFIXES
        .iter()
        .find(|(symbol, _)| rest.starts_with(symbol) && rest[symbol.len()..].starts_with('['))?;
    let open = symbol.len();
    let close = closing_bracket(rest, open)?;
    let operands = operand_list(&rest[open + 1..close], ctx);
    let after = &rest[close + 1..];
    if let Some(power_text) = after.strip_prefix('^') {
        if let Some(power_end) = atom_end(power_text) {
            let module_text = &power_text[power_end..];
            let gap = module_text.len() - module_text.trim_start().len();
            if gap > 0 {
                if let Some(module_end) = atom_end(&module_text[gap..]) {
                    let power = rewrite_operands(&power_text[..power_end], ctx);
                    let module = rewrite_operands(&module_text[gap..gap + module_end], ctx);
                    out.push_str(" (");
                    out.push_str(word);
                    for operand in &operands {
                        out.push_str(&format!(" ({operand})"));
                    }
                    out.push_str(&format!(" ({}) ({}))", power.trim(), module.trim()));
                    return Some(close + 2 + power_end + gap + module_end);
                }
            }
        }
    }
    push_spaced(out, word, &operands);
    Some(close + 1)
}

/// `M [⋀^ι]→ₗ[R] N` → `M  AlternatingMap (ι) (R)  N`; `[⋀^ι]→L[𝕜]` →
/// `ContinuousAlternatingMap (ι) (𝕜)`.
fn alternating_arrow(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let close = closing_bracket(rest, 0)?;
    let index = rest["[\u{22C0}^".len()..close].trim();
    let after = &rest[close + 1..];
    let (word, arrow) = if after.starts_with("\u{2192}\u{2097}") {
        ("AlternatingMap", "\u{2192}\u{2097}")
    } else if after.starts_with("\u{2192}L") {
        ("ContinuousAlternatingMap", "\u{2192}L")
    } else {
        return None;
    };
    let mut operands = vec![rewrite_operands(index, ctx)];
    let mut used = close + 1 + arrow.len();
    if after[arrow.len()..].starts_with('[') {
        let open = close + 1 + arrow.len();
        let ring_close = closing_bracket(rest, open)?;
        operands.extend(operand_list(&rest[open + 1..ring_close], ctx));
        used = ring_close + 1;
    }
    push_spaced(out, word, &operands);
    Some(used)
}

/// `M ≃ₘ^n⟮I, J⟯ N` → `M  Diffeomorph (n) (I) (J)  N` (also `≃ₘ⟮I, J⟯` and `≃ₘ^n[𝕜]`).
fn diffeomorph(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let mut at = "\u{2243}\u{2098}".len();
    let mut operands = Vec::new();
    if rest[at..].starts_with('^') {
        let power_end = atom_end(&rest[at + 1..])?;
        operands.push(rewrite_operands(&rest[at + 1..at + 1 + power_end], ctx));
        at += 1 + power_end;
    }
    let open = rest[at..].chars().next()?;
    if open != '\u{27EE}' && open != '[' {
        return None;
    }
    let close = closing_bracket(rest, at)?;
    operands.extend(operand_list(&rest[at + open.len_utf8()..close], ctx));
    push_spaced(out, "Diffeomorph", &operands);
    Some(close + closing_len(rest, close))
}

/// `C^n⟮I, M; I', M'⟯` → `(ContMDiffMap (n) (I) (M) (I') (M'))`, `Cₛ^n⟮I; F, V⟯` →
/// `(ContMDiffSection (n) (I) (F) (V))`.
fn cont_mdiff_map(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let (word, head) = if rest.starts_with("C^") {
        ("ContMDiffMap", "C^")
    } else if rest.starts_with("C\u{209B}^") {
        ("ContMDiffSection", "C\u{209B}^")
    } else {
        return None;
    };
    let power_end = atom_end(&rest[head.len()..])?;
    let open = head.len() + power_end;
    if !rest[open..].starts_with('\u{27EE}') {
        return None;
    }
    let close = closing_bracket(rest, open)?;
    let mut operands = vec![rewrite_operands(&rest[head.len()..open], ctx)];
    operands.extend(operand_list(
        &rest[open + '\u{27EE}'.len_utf8()..close],
        ctx,
    ));
    push_wrapped(out, word, None, &operands);
    Some(close + closing_len(rest, close))
}

/// `⟪f, g⟫_[𝕜, w]` → `(WeightedInner (𝕜) (w) (f) (g))`: the weighted inner product. `rest`
/// starts at the `⟫`; its `⟪` is in `out`.
fn weighted_inner(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let mut depth = 0usize;
    let mut open = None;
    for (index, ch) in out.char_indices().rev() {
        if ch == '\u{27EB}' {
            depth += 1;
        } else if ch == '\u{27EA}' {
            if depth == 0 {
                open = Some(index);
                break;
            }
            depth -= 1;
        }
    }
    let open = open?;
    let compact = rest['\u{27EB}'.len_utf8()..].starts_with('\u{2099}');
    let word = if compact {
        "CWeightInner"
    } else {
        "WeightedInner"
    };
    let bracket = '\u{27EB}'.len_utf8()
        + if compact {
            '\u{2099}'.len_utf8() + 1
        } else {
            1
        };
    let close = closing_bracket(rest, bracket)?;
    let mut operands = operand_list(&rest[bracket + 1..close], ctx);
    operands.extend(operand_list(&out[open + '\u{27EA}'.len_utf8()..], ctx));
    out.truncate(open);
    push_wrapped(out, word, None, &operands);
    Some(close + 1)
}

/// `√x` → `(Sqrt x)`: the prefix notation is applied to the atom after it together with the
/// postfix `⁻¹` on it (`√x⁻¹` is `√(x⁻¹)`, as `Real.sqrt_inv : √x⁻¹ = (√x)⁻¹` shows).
/// `ℤ√d` is the ring `Zsqrtd d`.
fn sqrt_prefix(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let after = &rest['\u{221A}'.len_utf8()..];
    let mut end = atom_end(after)?;
    while after[end..].starts_with("\u{207B}\u{00B9}") {
        end += "\u{207B}\u{00B9}".len();
    }
    let operand = rewrite_operands(&after[..end], ctx);
    let integers = out
        .strip_suffix('\u{2124}')
        .filter(|before| !before.chars().next_back().is_some_and(lean_id_rest))
        .map(str::len);
    if let Some(head) = integers {
        out.truncate(head);
        out.push_str(&format!("(Zsqrtd {})", operand.trim()));
    } else {
        out.push_str(&format!("(Sqrt {})", operand.trim()));
    }
    Some('\u{221A}'.len_utf8() + end)
}

/// `𝓝ˢ s` → ` NhdsSet  s`, `𝓝ˢ[t] s` → ` NhdsSetWithin (t)  s`.
fn nhds_set(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let head = "\u{1D4DD}\u{02E2}";
    let after = rest.strip_prefix(head)?;
    if after.starts_with('[') {
        let open = head.len();
        let close = closing_bracket(rest, open)?;
        push_spaced(
            out,
            "NhdsSetWithin",
            &operand_list(&rest[open + 1..close], ctx),
        );
        return Some(close + 1);
    }
    push_spaced(out, "NhdsSet", &[]);
    Some(head.len())
}

/// `a ≡ b [MOD n]` → `a ≡ b  NatModEq (n)` (also `ZMOD`, `PMOD`, `SMOD`).
fn mod_congruence(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    const KINDS: &[(&str, &str)] = &[
        ("[MOD ", "NatModEq"),
        ("[ZMOD ", "IntModEq"),
        ("[PMOD ", "AddCommGroupModEq"),
        ("[SMOD ", "SModEq"),
        ("[NMOD ", "ModEq"),
    ];
    let (prefix, word) = KINDS.iter().find(|(prefix, _)| rest.starts_with(prefix))?;
    let close = closing_bracket(rest, 0)?;
    let operands = operand_list(&rest[prefix.len()..close], ctx);
    if operands.is_empty() {
        // `[ZMOD ]`: malformed, left for the parser to reject.
        return None;
    }
    push_spaced(out, word, &operands);
    Some(close + 1)
}

/// `!![a, b; c, d]` → `(Matrix.of ![![a, b], ![c, d]])`.
fn matrix_literal(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let open = "!!".len();
    let close = closing_bracket(rest, open)?;
    let inner = rest[open + 1..close].trim();
    out.push_str("(Matrix.of ![");
    if !inner.is_empty() {
        let rows: Vec<String> = split_outside(inner, ';')
            .into_iter()
            .filter(|row| !row.is_empty())
            .map(|row| format!("![{}]", rewrite_operands(row, ctx)))
            .collect();
        out.push_str(&rows.join(", "));
    }
    out.push_str("])");
    Some(close + 1)
}

/// A bracket glued to the operand at the end of `out`: `IsOpen[t]`, `ℤ_[p]`, `R[X]`, `l[i]`,
/// `R⟦X⟧`, `X⟦n⟧`, `F⟮α⟯`.
fn glued_bracket(rest: &str, out: &mut String, ctx: Context) -> Option<usize> {
    let start = operand_start(out)?;
    let operand = out[start..].to_string();
    // `𝔼[X]` (an expectation) is another notation.
    if operand == "\u{1D53C}" {
        return None;
    }
    if out[..start].ends_with('\u{2202}') {
        // `∂Δ[n]`: the boundary of the standard simplex.
        if operand != "\u{0394}" || !rest.starts_with('[') {
            return None;
        }
        let close = closing_bracket(rest, 0)?;
        out.truncate(start - '\u{2202}'.len_utf8());
        push_wrapped(
            out,
            "SSetBoundary",
            None,
            &operand_list(&rest[1..close], ctx),
        );
        return Some(close + 1);
    }
    let open = rest.chars().next()?;
    let close = closing_bracket(rest, 0)?;
    let inner = rest[open.len_utf8()..close].trim();
    if inner.is_empty() {
        // `l[]`, `K⟮⟯`, `R⟦⟧`: malformed, left for the parser to reject.
        return None;
    }
    // `μ[f|m]` (a conditional expectation) is another notation.
    if open == '[' && split_outside(&inner.replace("<|", "").replace("|>", ""), '|').len() > 1 {
        return None;
    }
    let mut used = close + closing_len(rest, close);
    let last_segment = operand.rsplit('.').next().unwrap_or(&operand);
    let is_name = operand
        .chars()
        .next()
        .is_some_and(|c| lean_id_start(c) && c != '.');
    match open {
        '[' if is_name && BRACKET_NAMES.contains(&last_segment) => {
            out.push_str(&spaced_operands(&operand_list(inner, ctx)));
            out.push(' ');
        }
        '[' if is_name && operand == "\u{1D4E4}" => {
            // 𝓤[u]: the uniformity of the uniform structure `u`.
            out.truncate(start);
            out.push_str(&format!(
                " UniformityOf{} ",
                spaced_operands(&operand_list(inner, ctx))
            ));
        }
        '[' if is_name && operand == "\u{1D538}" => {
            // 𝔸[R, K]: the adele ring.
            out.truncate(start);
            push_wrapped(out, "AdeleRing", None, &operand_list(inner, ctx));
        }
        '[' if is_name && operand == "\u{1D4DD}" => {
            // 𝓝[s] x, 𝓝[≠] x
            out.truncate(start);
            let word = match inner {
                "\u{2260}" => "NhdsNE".to_string(),
                "<" => "NhdsLT".to_string(),
                ">" => "NhdsGT".to_string(),
                "\u{2264}" => "NhdsLE".to_string(),
                "\u{2265}" => "NhdsGE".to_string(),
                _ => format!("NhdsWithin{}", spaced_operands(&operand_list(inner, ctx))),
            };
            out.push_str(&format!(" {word} "));
        }
        '[' if is_name && operand == "\u{210D}" => {
            // ℍ[R], ℍ[R, a, b], ℍ[R, a, b, c]
            out.truncate(start);
            let operands = operand_list(inner, ctx);
            let word = if operands.len() == 1 {
                "Quaternion"
            } else {
                "QuaternionAlgebra"
            };
            push_wrapped(out, word, None, &operands);
        }
        '[' if is_name && operand == "\u{2124}" && inner == "i" => {
            // ℤ[i]
            out.truncate(start);
            out.push_str("GaussianInt");
        }
        '[' if is_name && BRACKET_CONSTANTS.iter().any(|(name, _)| *name == operand) => {
            let word = BRACKET_CONSTANTS
                .iter()
                .find(|(name, _)| *name == operand)
                .map(|(_, word)| *word)?;
            out.truncate(start);
            push_wrapped(out, word, None, &operand_list(inner, ctx));
        }
        '[' if inner == "X" && !ctx.x_is_bound => {
            if rest[used..].starts_with("[Y]") {
                // `R[X][Y]`: bivariate polynomials (`Polynomial.Bivariate`).
                used += "[Y]".len();
                out.truncate(start);
                out.push_str(&format!("(Polynomial (Polynomial {operand}))"));
            } else {
                wrap_operand(out, start, "Polynomial", &[]);
            }
        }
        '[' if inner.starts_with('[') && closing_bracket(inner, 0) == Some(inner.len() - 1) => {
            // `L[[α]]` (`Language.withConstants`) and `A[[n]]` (`VertexOperator.ncoeff`) share
            // the spelling: a neutral word.
            let operands = operand_list(&inner[1..inner.len() - 1], ctx);
            wrap_operand(out, start, "DoubleSubscripted", &operands);
        }
        '[' if operand == "\u{03A9}" && split_outside(inner, '\u{2044}').len() == 2 => {
            // `Ω[S⁄R]`: the Kähler differentials `KaehlerDifferential R S`.
            let parts = split_outside(inner, '\u{2044}');
            let operands: Vec<String> = parts
                .iter()
                .rev()
                .map(|part| rewrite_operands(part, ctx).trim().to_string())
                .collect();
            out.truncate(start);
            push_wrapped(out, "KaehlerDifferential", None, &operands);
        }
        '[' if kummer_root(inner).is_some() => {
            // `K[n√a]`: `AdjoinRoot (X ^ n - C a)` (`KummerExtension`).
            let (degree, radicand) = kummer_root(inner)?;
            let operands = [
                rewrite_operands(degree, ctx).trim().to_string(),
                rewrite_operands(radicand, ctx).trim().to_string(),
            ];
            wrap_operand(out, start, "AdjoinRootXPowSubC", &operands);
        }
        '[' if inner == "\u{03B5}" => wrap_operand(out, start, "DualNumber", &[]),
        '[' if inner.replace(' ', "") == "T;T\u{207B}\u{00B9}" => {
            wrap_operand(out, start, "LaurentPolynomial", &[])
        }
        '[' => {
            // `l[i]`, `l[i]?`, `l[i]!`, `l[i]'h`, `R[x]` (adjoin), `k[G]`: one neutral form that
            // keeps every operand.
            let after = &rest[used..];
            let mut operands = operand_list(inner, ctx);
            let word = if after.starts_with('?') {
                used += 1;
                "SubscriptedOpt"
            } else if after.starts_with('!') && !after.starts_with("!=") {
                used += 1;
                "SubscriptedBang"
            } else {
                if let Some(proof) = after.strip_prefix('\'') {
                    // `l[i]'h`, `l[i]'(proof)`: the proof of the bound is an operand too.
                    if let Some(proof_end) =
                        atom_end(proof).filter(|_| !proof.starts_with('\u{221E}'))
                    {
                        let proof_text = &proof[..proof_end];
                        let proof_text = proof_text
                            .strip_prefix('(')
                            .and_then(|p| p.strip_suffix(')'))
                            .unwrap_or(proof_text);
                        operands.push(rewrite_operands(proof_text, ctx).trim().to_string());
                        used += 1 + proof_end;
                    }
                }
                "Subscripted"
            };
            wrap_operand(out, start, word, &operands);
        }
        '\u{27E6}' if inner == "X" => wrap_operand(out, start, "PowerSeries", &[]),
        '\u{27E6}' if split_outside(inner, '|').len() == 2 => {
            // `μ⟦s | m⟧`: the conditional probability of `s` given `m`.
            let operands: Vec<String> = split_outside(inner, '|')
                .into_iter()
                .map(|part| rewrite_operands(part, ctx).trim().to_string())
                .collect();
            wrap_operand(out, start, "CondProb", &operands);
        }
        '\u{27E6}' if rest[used..].starts_with('\'') => {
            // `f⟦n⟧'`: the shift functor applied to a morphism.
            used += 1;
            wrap_operand(out, start, "ShiftMap", &operand_list(inner, ctx));
        }
        '\u{27E6}' => {
            // `X⟦n⟧` (a shift), `R⟦Γ⟧` (Hahn series), `R⟦M⟧` (total monoid algebra) share the
            // spelling: a neutral word.
            wrap_operand(out, start, "WhiteBracketApp", &operand_list(inner, ctx));
        }
        '\u{27EE}' if inner == "X" => {
            // `K⟮X⟯`: rational functions `RatFunc K`.
            wrap_operand(out, start, "RatFunc", &[]);
        }
        '\u{27EE}' => {
            // `E⟮<i⟯` and `E⟮≤i⟯` adjoin the elements below `i` (`FieldTheory.CardinalEmb`);
            // `F⟮α, β⟯` (an adjoin) and `K⟮S,n⟯` (a Selmer group) share the spelling: a neutral
            // word.
            let (word, inner) = if let Some(bound) = inner.strip_prefix('<') {
                ("IntermediateFieldAdjoinLT", bound)
            } else if let Some(bound) = inner.strip_prefix('\u{2264}') {
                ("IntermediateFieldAdjoinLE", bound)
            } else {
                ("FlatParenApp", inner)
            };
            wrap_operand(out, start, word, &operand_list(inner, ctx));
        }
        _ => return None,
    }
    Some(used)
}

/// `n√a` (an atom, `√`, an atom): the degree and the radicand of `K[n√a]`.
fn kummer_root(inner: &str) -> Option<(&str, &str)> {
    let degree_end = atom_end(inner)?;
    let radicand = inner[degree_end..].strip_prefix('\u{221A}')?;
    (atom_end(radicand)? == radicand.len()).then_some((&inner[..degree_end], radicand))
}

/// A postfix notation of [`POSTFIXES`] (a chain of them) glued to the operand at the end of `out`.
fn postfix(rest: &str, out: &mut String) -> Option<usize> {
    let mut used = 0;
    while let Some((suffix, word)) = POSTFIXES
        .iter()
        // `⁻¹` (inverse, preimage) is another notation.
        .filter(|_| !rest[used..].starts_with("\u{207B}\u{00B9}"))
        .filter(|(suffix, _)| rest[used..].starts_with(suffix))
        // `μ⁻[f|m]` (a conditional lower integral) is another notation.
        .filter(|(suffix, _)| {
            !(suffix.starts_with(['\u{207A}', '\u{207B}'])
                && rest[used + suffix.len()..].starts_with('['))
        })
        // `ℓ⁰(ι, E)` (`lp`) is another notation.
        .filter(|(suffix, _)| {
            !(*suffix == "\u{2070}" && rest[used + suffix.len()..].starts_with('('))
        })
        .max_by_key(|(suffix, _)| suffix.len())
    {
        let start = operand_start(out)?;
        if *suffix == "\u{207B}" && &out[start..] == "\u{1D4D5}" {
            // `𝓕⁻ f`: the inverse Fourier transform, one token of its own.
            out.truncate(start);
            out.push_str("FourierInv");
        } else if *suffix == "\u{2070}" && rest[used + suffix.len()..].starts_with('_') {
            // `A⁰_ f`: a local notation of `ProjectiveSpectrum/Scheme.lean` for
            // `HomogeneousLocalization.Away 𝒜 f`, not `nonZeroDivisors A`: a neutral word.
            wrap_operand(out, start, "SuperscriptZeroSub", &[]);
            used += 1;
        } else {
            wrap_operand(out, start, word, &[]);
        }
        used += suffix.len();
    }
    (used > 0).then_some(used)
}

/// Replace the operand that starts at byte `start` of `out` by `(word operand (op)...)`.
fn wrap_operand(out: &mut String, start: usize, word: &str, operands: &[String]) {
    let operand = out[start..].to_string();
    out.truncate(start);
    push_wrapped(out, word, Some(&operand), operands);
}

/// Push `(word operand (op1) (op2))` to `out`.
fn push_wrapped(out: &mut String, word: &str, operand: Option<&str>, operands: &[String]) {
    out.push('(');
    out.push_str(word);
    if let Some(operand) = operand {
        out.push(' ');
        out.push_str(operand);
    }
    out.push_str(&spaced_operands(operands));
    out.push(')');
}

/// Push ` word (op1) (op2) ` to `out`: a notation between its operands.
fn push_spaced(out: &mut String, word: &str, operands: &[String]) {
    out.push(' ');
    out.push_str(word);
    out.push_str(&spaced_operands(operands));
    out.push(' ');
}

/// ` (op1) (op2)` for the given operands.
fn spaced_operands(operands: &[String]) -> String {
    operands.iter().map(|op| format!(" ({op})")).collect()
}

/// The operands written between the brackets of a notation, separated by top-level `,` or `;`,
/// each one normalized by this module in turn.
fn operand_list(inner: &str, ctx: Context) -> Vec<String> {
    split_outside(inner, ';')
        .into_iter()
        .flat_map(comma_operands)
        .filter(|part| !part.is_empty())
        .map(|part| rewrite_operands(&part, ctx).trim().to_string())
        .collect()
}

/// The pieces of `text` between its top-level commas, except that the comma that ends the binders
/// of a binder notation (`∑ i ∈ s, f i`, `∀ x, p x`, `fun x, b`) does not separate operands.
fn comma_operands(text: &str) -> Vec<String> {
    let mut operands: Vec<String> = Vec::new();
    let mut pending = 0usize;
    for piece in split_outside(text, ',') {
        match operands.last_mut() {
            Some(last) if pending > 0 => {
                last.push_str(", ");
                last.push_str(piece);
                pending -= 1;
            }
            _ => operands.push(piece.to_string()),
        }
        pending += binder_heads(piece);
    }
    operands
}

/// Number of binder notations in `piece` (outside brackets) whose binders a comma ends.
fn binder_heads(piece: &str) -> usize {
    const HEADS: &[char] = &[
        '\u{2211}', '\u{220F}', '\u{2A06}', '\u{2A05}', '\u{22C3}', '\u{22C2}', '\u{2200}',
        '\u{2203}', '\u{222B}', '\u{2A01}', '\u{2A02}', '\u{2210}', '\u{03A0}', '\u{03A3}',
        '\u{222E}', '\u{03BB}',
    ];
    let mut depth = 0usize;
    let mut count = 0usize;
    let mut previous = ' ';
    for (index, c) in piece.char_indices() {
        if is_opener(c) {
            depth += 1;
        } else if is_closer(c) {
            depth = depth.saturating_sub(1);
        } else if depth == 0 {
            let word_start = !lean_id_rest(previous) && previous != '.';
            let binder_symbol = HEADS.contains(&c) && !lean_id_rest(previous);
            let comma_lambda = word_start
                && piece[index..].starts_with("fun ")
                && !piece[index..].contains('\u{21A6}')
                && !piece[index..].contains("=>");
            if binder_symbol || comma_lambda {
                count += 1;
            }
        }
        previous = c;
    }
    count
}

/// The pieces of `text` between its `separator`s outside every bracket pair (`⟮ ⟯` included),
/// trimmed.
fn split_outside(text: &str, separator: char) -> Vec<&str> {
    let mut pieces = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    for (index, c) in text.char_indices() {
        if is_opener(c) || c == '\u{27EE}' {
            depth += 1;
        } else if is_closer(c) || c == '\u{27EF}' {
            depth = depth.saturating_sub(1);
        } else if c == separator && depth == 0 {
            pieces.push(text[start..index].trim());
            start = index + c.len_utf8();
        }
    }
    pieces.push(text[start..].trim());
    pieces
}

/// Byte index of the bracket that closes the one at byte `open` of `text` (any bracket kind,
/// `⟮ ⟯` included).
fn closing_bracket(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, c) in text[open..].char_indices() {
        if is_opener(c) || c == '\u{27EE}' {
            depth += 1;
        } else if is_closer(c) || c == '\u{27EF}' {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(open + index);
            }
        }
    }
    None
}

/// Length in bytes of the closing bracket at byte `close` of `text`.
fn closing_len(text: &str, close: usize) -> usize {
    text[close..].chars().next().map_or(1, char::len_utf8)
}

/// Byte length of the atom at the start of `text`: an identifier (with dots), a number, `∞`, or a
/// bracketed group.
fn atom_end(text: &str) -> Option<usize> {
    let c = text.chars().next()?;
    if is_opener(c) {
        return closing_bracket(text, 0).map(|close| close + closing_len(text, close));
    }
    if c == '\u{221E}' || c == '\u{03C9}' {
        return Some(c.len_utf8());
    }
    if c.is_ascii_digit() {
        let end = text
            .char_indices()
            .find(|(_, d)| !d.is_ascii_digit())
            .map_or(text.len(), |(index, _)| index);
        return Some(end);
    }
    if lean_id_start(c) {
        return Some(ident_end(text, 0));
    }
    None
}

/// Whether `out` ends with an operand that a glued bracket or postfix applies to: an identifier
/// character or a closing bracket, with no space before the notation.
fn glued_to_operand(out: &str) -> bool {
    out.chars()
        .next_back()
        .is_some_and(|c| lean_id_rest(c) || is_closer(c))
}

/// Byte index in `out` where the operand that ends `out` starts: a dotted identifier, a bracketed
/// group, or a projection of one (`(f x).left`).
fn operand_start(out: &str) -> Option<usize> {
    let mut end = out.len();
    loop {
        let last = out[..end].chars().next_back()?;
        if is_closer(last) {
            end = matching_opener(out, end - last.len_utf8())?;
            // `Foo.{u}`: the universe annotation belongs to the name before it.
            if out[end..].starts_with('{') && out[..end].ends_with('.') {
                let name_end = end - 1;
                if out[..name_end]
                    .chars()
                    .next_back()
                    .is_some_and(lean_id_rest)
                {
                    end = name_end;
                    continue;
                }
            }
        } else if lean_id_rest(last) {
            let mut start = end;
            while let Some(c) = out[..start].chars().next_back() {
                if lean_id_rest(c) || c == '.' {
                    start -= c.len_utf8();
                } else {
                    break;
                }
            }
            let first = out[start..].chars().next()?;
            if first == '.' {
                // `(f x).left`: the projection of a bracketed group.
                if out[..start].chars().next_back().is_some_and(is_closer) {
                    end = start;
                    continue;
                }
                return None;
            }
            if !lean_id_start(first) || out[..start].chars().next_back().is_some_and(is_closer) {
                return None;
            }
            end = start;
        } else {
            return None;
        }
        // A projection of the operand found so far continues to the left only through a dot.
        return Some(end);
    }
}

/// Byte index of the bracket that opens the group closed at byte `close` of `out`.
fn matching_opener(out: &str, close: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, c) in out[..=close].char_indices().rev() {
        if is_closer(c) || c == '\u{27EF}' {
            depth += 1;
        } else if is_opener(c) || c == '\u{27EE}' {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                return Some(index);
            }
        }
    }
    None
}

/// Whether the character before byte `i` of `src` belongs to a word: an identifier character, a
/// dot or a closing bracket (so that `x` in `a.x[i]` or `)x` is not taken for the start of a name).
fn previous_is_word(src: &str, i: usize) -> bool {
    src[..i]
        .chars()
        .next_back()
        .is_some_and(|c| lean_id_rest(c) || c == '.' || is_closer(c))
}

/// Byte index after the dotted identifier that starts at byte `i` of `text`.
fn ident_end(text: &str, i: usize) -> usize {
    let mut end = i;
    let mut chars = text[i..].char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        if lean_id_rest(c) {
            end = i + offset + c.len_utf8();
        } else if c == '.'
            && end == i + offset
            && chars.peek().is_some_and(|&(_, d)| lean_id_start(d))
        {
            end = i + offset + 1;
        } else {
            break;
        }
    }
    end
}

/// Lean's letter-like characters (Greek, letter-like symbols, script and double-struck letters).
fn letter_like(c: char) -> bool {
    let o = c as u32;
    ((0x3B1..=0x3C9).contains(&o) && o != 0x3BB)
        || ((0x391..=0x3A9).contains(&o) && o != 0x3A0 && o != 0x3A3)
        || (0x3CA..=0x3FB).contains(&o)
        || (0x1F00..=0x1FFE).contains(&o)
        || (0x2100..=0x214F).contains(&o)
        || (0x1D49C..=0x1D59F).contains(&o)
}

/// Lean's subscript characters, which may continue an identifier.
fn subscript(c: char) -> bool {
    let o = c as u32;
    (0x2080..=0x2089).contains(&o)
        || (0x2090..=0x209C).contains(&o)
        || (0x1D62..=0x1D6A).contains(&o)
        || o == 0x2C7C
}

/// Whether `c` may start a Lean identifier.
fn lean_id_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || letter_like(c)
}

/// Whether `c` may continue a Lean identifier.
fn lean_id_rest(c: char) -> bool {
    c.is_ascii_alphanumeric()
        || matches!(c, '_' | '\'' | '!' | '?')
        || letter_like(c)
        || subscript(c)
}

#[cfg(test)]
mod tests {
    use super::normalize_bracket_operands;

    /// `h[X]` on a whole declaration: the polynomial ring only when the declaration binds no `X`
    /// (Mathlib's `tendsto_charFun_inv_sqrt_mul_pow`, `meas_ge_le_evariance_div_sq`,
    /// `Cubic.toPoly`).
    #[test]
    fn x_in_brackets_is_an_operand_when_the_declaration_binds_it() {
        let decl = "lemma tendsto_charFun_inv_sqrt_mul_pow {X : Ω → ℝ} (hX : AEMeasurable X P) (h0 : P[X] = 0) (h1 : P[X ^ 2] = 1) (t : ℝ) : Tendsto (fun (n : ℕ) ↦ (charFun (P.map X) ((√n)⁻¹ * t)) ^ n) atTop (𝓝 (exp (- t ^ 2 / 2))) := sorry";
        let out = normalize_bracket_operands(decl);
        assert!(out.contains("(h0 : (Subscripted P (X)) = 0)"), "{out}");
        assert!(!out.contains("Polynomial"), "{out}");
        let decl = "theorem meas_ge_le_evariance_div_sq {X : Ω → ℝ} (hX : AEStronglyMeasurable X μ) {c : ℝ≥0} (hc : c ≠ 0) : μ {ω | ↑c ≤ |X ω - μ[X]|} ≤ evariance X μ / c ^ 2 := by";
        let out = normalize_bracket_operands(decl);
        assert!(out.contains("|X ω - (Subscripted μ (X))|"), "{out}");
        let out = normalize_bracket_operands("def toPoly (P : Cubic R) : R[X] := sorry");
        assert!(out.contains(": (Polynomial R) :="), "{out}");
        // A type ascription binds nothing: `X` is `Polynomial.X` (Mathlib's `aeval_X`).
        let out = normalize_bracket_operands("theorem aeval_X : aeval x (X : R[X]) = x := sorry");
        assert!(out.contains("(X : (Polynomial R))"), "{out}");
        // `∀` with bracket groups, and the fields of a class (Mathlib's `MarkovCategory`).
        let out = normalize_bracket_operands("theorem t : ∀ (n : ℕ) {X : C}, ε[X] = ε[X] := sorry");
        assert!(!out.contains("Polynomial"), "{out}");
        let decl = "class MarkovCategory (C : Type u) [Category.{v} C] [MonoidalCategory.{v} C] extends CopyDiscardCategory C where (discard_natural {X Y : C} (f : X ⟶ Y) : f ≫ ε[Y] = ε[X])";
        let out = normalize_bracket_operands(decl);
        assert!(out.contains("= (Subscripted ε (X)))"), "{out}");
        // The same term on its own, as a pipeline that normalizes one binder type at a time
        // sees it: the binder of `X` is not in the text.
        let out = normalize_bracket_operands("P[X] = 0");
        assert_eq!(out, "(Polynomial P) = 0");
    }
}
