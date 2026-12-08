//! **The functions of phase 3c's scope each quotation oracle is a line for** (gate G-k): the
//! primitives and the `def`s of Lean's antiquotation, quotation and cache machinery, by case of
//! [`super::quot::CASES`]. The cases' own `prims` name the primitives a case was written for;
//! this table names everything of the scope a line exercises, so that the lines per function
//! can be counted ([`lines_per_function`]) and a function without a line is noticed.
//!
//! Written from the cases by fixed rules (the parser expression, the input and the stack Lean
//! printed): an antiquotation `$` (not `%$`) is a line for `mkAntiquot`, `withAntiquot` and
//! `antiquotExpr`, and in a category position (or with a category's `<cat>.pseudo.antiquot` in
//! Lean's stack) for `mkCategoryAntiquotParser` with `withAntiquotAcceptLhs` (the
//! `withAntiquotFn … acceptLhs` of `leadingParser`); `$(` for `antiquotNestedExpr` and
//! `decQuotDepth`; `$_` for `antiquotExpr.hole`; `$$` for `mkAntiquot.escaped`; `$x:k` for
//! `mkAntiquot.named`; `$[` for `mkAntiquotSplice` and `withAntiquotSpliceAndSuffix`; a suffix
//! `*`, `?` or `,*` after an antiquotation for `withAntiquotSuffixSplice` and
//! `withAntiquotSpliceAndSuffix`; `,*` in a `sepBy` for `sepByElemParser`; `%$` for
//! `tokenWithAntiquot`; a quotation for `incQuotDepth` and the quotation parser in Lean's stack
//! (`Term.quot`, `Command.quot`, `Tactic.quot`, or `declareSyntaxCatQuotParser` for the
//! quotation of the declared category); the functions the expression names (`nodeWithAntiquot`,
//! `sepByElemParser`, `suppressInsideQuot`, `evalInsideQuot`, `withCache`, `categoryParser`, and
//! so on); `evalParserConst` for the cases in which `evalInsideQuot` evaluates (depth above 0
//! and the option set, or the fallback of an unknown declaration). A negative case (an input
//! the function must refuse, such as `$[x]*` at a term position) counts as a line for it too.

use std::collections::BTreeMap;

/// The functions of the scope (E-l, E-m, E-n of phase 3c) that must have at least one line;
/// `withResetCache` (with `adaptUncacheableContextFn`) since the W9 gatekeeper's fix GK-7.
pub const SCOPE: &[&str] = &[
    "Command.quot",
    "Tactic.quot",
    "Term.quot",
    "antiquotExpr",
    "antiquotExpr.hole",
    "antiquotNestedExpr",
    "categoryParser",
    "decQuotDepth",
    "declareSyntaxCatQuotParser",
    "evalInsideQuot",
    "evalParserConst",
    "incQuotDepth",
    "mkAntiquot",
    "mkAntiquot.escaped",
    "mkAntiquot.named",
    "mkAntiquotSplice",
    "mkCategoryAntiquotParser",
    "nodeWithAntiquot",
    "sepByElemParser",
    "suppressInsideQuot",
    "tokenWithAntiquot",
    "withAntiquot",
    "withAntiquotAcceptLhs",
    "withAntiquotSpliceAndSuffix",
    "withAntiquotSuffixSplice",
    "withCache",
    "withResetCache",
];

/// The table: `<case id>: <function> …`, continued on indented lines.
pub const TABLE: &str = "
q-term-anti: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-anti-plus: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-app-arg: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-app-dollar-op: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-app-two: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-named: antiquotExpr categoryParser mkAntiquot mkAntiquot.named mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-term-named-ident: antiquotExpr categoryParser mkAntiquot mkAntiquot.named
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-term-named-other: antiquotExpr categoryParser mkAntiquot mkAntiquot.named
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-term-colon-end: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-colon-space: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-space: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-alone: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-escaped: antiquotExpr categoryParser mkAntiquot mkAntiquot.escaped mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-term-escaped-twice: antiquotExpr categoryParser mkAntiquot mkAntiquot.escaped
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-term-escaped-space: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-hole: antiquotExpr antiquotExpr.hole categoryParser mkAntiquot mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-term-nested: antiquotExpr antiquotNestedExpr categoryParser decQuotDepth mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-term-nested-named: antiquotExpr antiquotNestedExpr categoryParser decQuotDepth mkAntiquot
    mkAntiquot.named mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-term-nested-anti: antiquotExpr antiquotNestedExpr categoryParser decQuotDepth mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-term-splice-alone: antiquotExpr categoryParser mkAntiquot mkAntiquotSplice
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-term-many-suffix: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-term-many-splice: antiquotExpr categoryParser mkAntiquot mkAntiquotSplice
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-term-list-suffix: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser sepByElemParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-term-list-elems: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-list-splice: antiquotExpr categoryParser mkAntiquot mkAntiquotSplice
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-term-list-mixed: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser sepByElemParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-term-fun-binder: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-fun-binders: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-term-paren: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-proj: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-field: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-trailing-fail: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-term-opt-type: antiquotExpr categoryParser mkAntiquot mkAntiquotSplice mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-term-tokanti: antiquotExpr categoryParser tokenWithAntiquot
q-term-tokanti-space: antiquotExpr categoryParser tokenWithAntiquot
q-quot-term: Term.quot antiquotExpr categoryParser incQuotDepth mkAntiquot mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-quot-nested: Term.quot antiquotExpr antiquotNestedExpr categoryParser decQuotDepth incQuotDepth
    mkAntiquot mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-quot-escaped: Term.quot antiquotExpr categoryParser incQuotDepth mkAntiquot mkAntiquot.escaped
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-quot-command: Command.quot antiquotExpr categoryParser incQuotDepth mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-quot-commands: Command.quot antiquotExpr categoryParser incQuotDepth mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-quot-tactic: Tactic.quot antiquotExpr categoryParser incQuotDepth mkAntiquot
    mkCategoryAntiquotParser sepByElemParser withAntiquot withAntiquotAcceptLhs
    withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-quot-tactic-seq: Tactic.quot antiquotExpr categoryParser incQuotDepth mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-quot-w9: Term.quot antiquotExpr categoryParser declareSyntaxCatQuotParser incQuotDepth mkAntiquot
    mkCategoryAntiquotParser sepByElemParser withAntiquot withAntiquotAcceptLhs
    withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-quot-w9-nested: Term.quot antiquotExpr antiquotNestedExpr categoryParser decQuotDepth
    declareSyntaxCatQuotParser incQuotDepth mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-quot-w9-anti: Term.quot antiquotExpr categoryParser declareSyntaxCatQuotParser incQuotDepth
    mkAntiquot mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-quot-unclosed: Term.quot antiquotExpr categoryParser incQuotDepth mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-cmd-anti: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-cmd-anti-named: antiquotExpr categoryParser mkAntiquot mkAntiquot.named mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-cmd-two: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-cmd-check: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-cmd-def: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-cmd-def-binders: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-cmd-attr: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser sepByElemParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-cmd-open-in: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-tac-anti: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-tac-seq: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-tac-exact: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-tac-simp: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser sepByElemParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-tac-simp-at: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-tac-paren: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-tac-first: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-anti: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-named: antiquotExpr categoryParser mkAntiquot mkAntiquot.named mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-w9-named-term: antiquotExpr categoryParser mkAntiquot mkAntiquot.named mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-w9-dollar-num: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-dollar-num-space: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-list: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser sepByElemParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-w9-list-elems: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-list-splice: antiquotExpr categoryParser mkAntiquot mkAntiquotSplice mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-w9-many: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-w9-many-splice: antiquotExpr categoryParser mkAntiquot mkAntiquotSplice mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-w9-opt: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-w9-opt-splice: antiquotExpr categoryParser mkAntiquot mkAntiquotSplice mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-w9-trailing-lhs: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-trailing-rhs: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-trailing-both: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-term: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-alone: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-w9-colon-end: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser withAntiquot
    withAntiquotAcceptLhs
q-many-suffix: antiquotExpr mkAntiquot withAntiquot withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-many-splice: antiquotExpr mkAntiquot mkAntiquotSplice withAntiquot withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-many-splice-bad: antiquotExpr mkAntiquot mkAntiquotSplice withAntiquot
    withAntiquotSpliceAndSuffix
q-opt-suffix: antiquotExpr mkAntiquot withAntiquot withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-opt-splice: antiquotExpr mkAntiquot mkAntiquotSplice withAntiquot withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-sepby-splice: antiquotExpr mkAntiquot mkAntiquotSplice sepByElemParser withAntiquot
    withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-sepby-elems: antiquotExpr mkAntiquot withAntiquot
q-sepby1-suffix: antiquotExpr mkAntiquot sepByElemParser withAntiquot withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-node-anti: antiquotExpr mkAntiquot nodeWithAntiquot withAntiquot
q-node-anti-named: antiquotExpr mkAntiquot mkAntiquot.named nodeWithAntiquot withAntiquot
q-node-anti-anonymous: antiquotExpr mkAntiquot nodeWithAntiquot withAntiquot
q-splice-suffix: antiquotExpr mkAntiquot withAntiquot withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-splice-suffix-splice: antiquotExpr mkAntiquot mkAntiquotSplice withAntiquot
    withAntiquotSpliceAndSuffix withAntiquotSuffixSplice
q-sepby-elem: antiquotExpr mkAntiquot sepByElemParser withAntiquot withAntiquotSpliceAndSuffix
    withAntiquotSuffixSplice
q-tokanti-sym: antiquotExpr tokenWithAntiquot
q-tokanti-ws: antiquotExpr tokenWithAntiquot
q-eiq-stage1: evalInsideQuot evalParserConst
q-eiq-depth1-no-option: evalInsideQuot
q-eiq-stage0: evalInsideQuot
q-eiq-suppressed: evalInsideQuot incQuotDepth suppressInsideQuot
q-eiq-unknown-decl: evalInsideQuot evalParserConst
q-eiq-term: antiquotExpr categoryParser evalInsideQuot evalParserConst mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-eiq-quot: Term.quot antiquotExpr categoryParser evalInsideQuot evalParserConst incQuotDepth
    mkAntiquot mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-depth0-anti: antiquotExpr categoryParser decQuotDepth incQuotDepth mkAntiquot
    mkCategoryAntiquotParser withAntiquot withAntiquotAcceptLhs
q-cache-key-depth: evalInsideQuot evalParserConst incQuotDepth withCache
q-cache-key-forbidden: withCache
q-cache-recovered: withCache
q-cache-category-twice: antiquotExpr categoryParser mkAntiquot mkCategoryAntiquotParser
    withAntiquot withAntiquotAcceptLhs
q-cache-reset-token: categoryParser withCache withResetCache
q-cache-reset-token-alone: categoryParser withResetCache
q-cache-reset-same-table: categoryParser withCache withResetCache
";

/// The table as (case id, functions), in its order.
pub fn entries() -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in TABLE.lines().filter(|l| !l.trim().is_empty()) {
        if line.starts_with(' ') {
            if let Some((_, functions)) = out.last_mut() {
                functions.extend(line.split_whitespace().map(str::to_owned));
            }
        } else if let Some((id, rest)) = line.split_once(':') {
            out.push((
                id.to_owned(),
                rest.split_whitespace().map(str::to_owned).collect(),
            ));
        }
    }
    out
}

/// The number of lines of each function of the table.
pub fn lines_per_function() -> BTreeMap<String, usize> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for (_, functions) in entries() {
        for f in functions {
            *counts.entry(f).or_default() += 1;
        }
    }
    counts
}
