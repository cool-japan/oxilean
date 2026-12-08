// Part of `normalize.rs` (the module `normalize`), included with `include!` to keep each file under
// the 2,000-line limit; the items are those of the module itself.
/// Rename keyword field accesses like `.then` to `.then_` to avoid parser keyword clashes.
/// Only renames when preceded by `.` (field access context).
fn rename_keyword_fields(src: &str) -> String {
    // Keywords that might appear as Lean4 method/field names
    let keywords = [".then", ".end", ".from", ".Type", ".Func"];
    let mut s = rename_keyword_field(src, "structure");
    for kw in &keywords {
        s = rename_keyword_field(&s, &kw[1..]);
    }
    s
}

/// Normalize Lean 4 subtype set notation `{ ident : T // P }` or `{ ident // P }`.
///
/// Lean 4: `{ x : α // P x }` is a subtype (Sigma-type). OxiLean has no `//` operator.
/// This converts the `{ ... // ... }` braces to `(Subtype T (fun ident -> P))`.
///
/// Must run BEFORE the `//` → `Subtype` replacement so the full `{... // ...}` is intact.
/// Normalize `n‼` (U+203C double exclamation, double factorial) to `(DoubleFactorial n)`.
#[allow(dead_code)]
fn normalize_double_factorial(src: &str) -> String {
    if !src.contains('‼') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < len {
        if chars[i] == '‼' {
            let res_trimmed = result.trim_end().to_string();
            let last_space = res_trimmed
                .rfind([' ', '(', ','])
                .map(|p| p + 1)
                .unwrap_or(0);
            let last_tok = res_trimmed[last_space..].to_string();
            let prefix = res_trimmed[..last_space].to_string();
            result = format!("{prefix}(DoubleFactorial {last_tok})");
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize guillemet-quoted names `«forall»` → `reserved_forall`.
fn normalize_guillemet_names(src: &str) -> String {
    let mut result = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '\u{AB}' {
            let mut name = String::new();
            i += 1;
            while i < len && chars[i] != '\u{BB}' {
                name.push(chars[i]);
                i += 1;
            }
            if i < len {
                i += 1;
            }
            match name.as_str() {
                "forall" => result.push_str("reserved_forall"),
                "exists" => result.push_str("reserved_exists"),
                "fun" => result.push_str("reserved_fun"),
                "let" => result.push_str("reserved_let"),
                "in" => result.push_str("reserved_in"),
                "do" => result.push_str("reserved_do"),
                kw if is_lexer_keyword(kw) => result.push_str(&format!("reserved_{kw}")),
                _ => result.push_str(&name.replace(' ', "_")),
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize `𝔼 i ∈ s, f i` and `𝔼 i, f i` expectation notation.
/// Treats 𝔼 (expectation) like ∑ (sum) so normalize_big_prod_sum handles the quantifier.
fn normalize_expect_notation(src: &str) -> String {
    src.replace('𝔼', " BigSum ")
}
/// Normalize `β*` Ultrafilter coercion type notation: `word*` → `word_Star`.
/// Only replaces `*` that immediately follows an alphanumeric/underscore character
/// with no space, and where the next character is whitespace, `)`, `,`, `-`, or EOL.
/// Excludes `Sort*` and `Type*` which are handled separately by the universe pipeline.
fn normalize_star_type_suffix(src: &str) -> String {
    let mut result = String::with_capacity(src.len() + 8);
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        let ch = chars[i];
        if ch == '*' && i > 0 {
            let prev = chars[i - 1];
            if prev.is_alphanumeric() || prev == '_' || prev == '\'' {
                let next = if i + 1 < len { chars[i + 1] } else { '\0' };
                if next.is_whitespace()
                    || next == ')'
                    || next == '}'
                    || next == ']'
                    || next == ','
                    || next == '-'
                    || next == '\0'
                {
                    let word_end = i;
                    let word_start = {
                        let mut s = i;
                        while s > 0 {
                            let c = chars[s - 1];
                            if c.is_alphanumeric() || c == '_' || c == '\'' {
                                s -= 1;
                            } else {
                                break;
                            }
                        }
                        s
                    };
                    let word: String = chars[word_start..word_end].iter().collect();
                    if word == "Sort" || word == "Type" {
                        result.push(ch);
                        i += 1;
                        continue;
                    }
                    result.push_str("_Star");
                    i += 1;
                    continue;
                }
            }
        }
        result.push(ch);
        i += 1;
    }
    result
}
/// Normalize `(· OP ·)` anonymous function notation (Lean 4 dot notation).
/// `(· < ·)` → `(fun x y -> x < y)`, `(· + ·)` → `(fun x y -> x + y)`, etc.
/// Also handles general `(· EXPR ·)` patterns with complex operators.
fn normalize_dot_anonymous_fn(src: &str) -> String {
    let ops = ["<", "≤", ">", "≥", "+", "-", "*", "=", "≠", "∧", "∨", "/"];
    let mut s = src.to_string();
    for op in &ops {
        let pattern = format!("(· {} ·)", op);
        let replacement = format!("(fun x y -> x {} y)", op);
        s = s.replace(&pattern, &replacement);
    }
    // General handler: (· COMPLEX_OP ·) where COMPLEX_OP contains brackets etc.
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(s.len() + 32);
    let mut i = 0;
    while i < len {
        if chars[i] == '(' && i + 3 < len && chars[i + 1] == '\u{00B7}' && chars[i + 2] == ' ' {
            // Find matching closing paren
            let mut depth = 1usize;
            let mut j = i + 3;
            let mut close = None;
            while j < len {
                match chars[j] {
                    '(' | '[' | '{' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(j);
                            break;
                        }
                    }
                    ']' | '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                j += 1;
            }
            if let Some(cp) = close {
                let inner: String = chars[i + 3..cp].iter().collect();
                let inner = inner.trim();
                if inner.ends_with('\u{00B7}') || inner.ends_with("dot") {
                    // (· OP ·) binary
                    let op_part = inner
                        .trim_end_matches('\u{00B7}')
                        .trim_end_matches("dot")
                        .trim();
                    result.push_str(&format!("(fun x y -> x {} y)", op_part));
                } else {
                    // (· OP) unary postfix
                    result.push_str(&format!("(fun x -> x {})", inner));
                }
                i = cp + 1;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}
/// Convert a filter quantifier variable part to forall binders.
/// `"a"` → `"(a : _)"`, `"(x) (y)"` → `"(x : _) (y : _)"`, `"(x : T)"` → `"(x : T)"`.
pub(super) fn normalize_filter_var_part(vars: &str) -> String {
    let trimmed = vars.trim();
    // If the whole var_part is a typed binder like `c : K`, wrap it directly
    if !trimmed.starts_with('(') && trimmed.contains(" : ") {
        return format!("({})", trimmed);
    }
    let mut result = String::new();
    let mut rest = trimmed;
    while !rest.is_empty() {
        if rest.starts_with('(') {
            let mut depth = 0usize;
            let mut end = 0;
            for (i, c) in rest.char_indices() {
                match c {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = i + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if end == 0 {
                // Unmatched paren — just push remaining as-is and break
                if !result.is_empty() {
                    result.push(' ');
                }
                result.push_str(rest);
                break;
            }
            let inner = &rest[1..end - 1];
            if !result.is_empty() {
                result.push(' ');
            }
            if inner.contains(':') {
                result.push('(');
                result.push_str(inner);
                result.push(')');
            } else {
                result.push('(');
                result.push_str(inner.trim());
                result.push_str(" : _)");
            }
            rest = rest[end..].trim_start();
        } else {
            let end = rest
                .find(|c: char| c.is_whitespace() || c == '(')
                .unwrap_or(rest.len());
            let ident = &rest[..end];
            if !ident.is_empty() {
                if !result.is_empty() {
                    result.push(' ');
                }
                result.push('(');
                result.push_str(ident);
                result.push_str(" : _)");
            }
            rest = rest[end..].trim_start();
        }
    }
    if result.is_empty() {
        "(_ : _)".to_string()
    } else {
        result
    }
}
fn normalize_finsum_finprod(src: &str) -> String {
    let s = src.replace("\u{2211}\u{1DA0}", " BigSum ");
    let s = s.replace("\u{220F}\u{1DA0}", " BigProd ");
    let s = s.replace("\u{2211}\u{1D1F}", " BigSum ");
    s.replace("\u{220F}\u{1D1F}", " BigProd ")
}
/// Normalize bare BigProd/BigSum/ISup/IInf quantifiers without Mem bound.
/// `BigProd var, body` → `(fun var -> body)` (drop the operator, extract lambda)
/// Handles: `∏ j, removeNth i f j` → `(fun j -> removeNth i f j)`
fn normalize_bare_big_quantifiers(src: &str) -> String {
    let mut result = src.to_string();
    for op in &[
        "BigProd",
        "BigSum",
        "Tsum",
        "TProd",
        "Integral",
        "IntegralInv",
        "AvgIntegral",
        "AvgIntegralInv",
        "ContourIntegral",
        "CurveIntegral",
        "BigDirectSum",
        "DFinsupp",
    ] {
        result = normalize_bare_q_op(&result, op);
    }
    result
}
#[allow(clippy::too_many_arguments)]
fn normalize_bare_q_op(src: &str, op: &str) -> String {
    if !src.contains(op) {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len() + 32);
    let mut rest = src;
    let pat = format!("{op} ");
    while let Some(pos) = rest.find(pat.as_str()) {
        let before = &rest[..pos];
        let after = &rest[pos + pat.len()..];
        let after_trim = after.trim_start();
        if after_trim.starts_with("(fun ") {
            let mut depth = 0usize;
            let mut end = 0;
            for (idx, ch) in after_trim.char_indices() {
                match ch {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = idx + 1;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if end > 0 {
                result.push_str(before);
                result.push_str(pat.as_str());
                result.push_str(&after_trim[..end]);
                let skip = after.len() - after_trim.len();
                rest = &after[skip + end..];
                continue;
            }
        }
        // Handle bare `fun` (without outer parens) after big operator:
        // `BigDirectSum fun (i : T) -> body` → `BigDirectSum (fun (i : T) -> body)`
        if after_trim.starts_with("fun ") {
            // Use char_indices to get correct byte offsets for multi-byte chars
            let mut depth = 0usize;
            let mut end_byte = 0usize;
            let mut found = false;
            for (byte_idx, ch) in after_trim.char_indices() {
                match ch {
                    '(' | '[' | '{' => {
                        depth += 1;
                    }
                    ')' | ']' | '}' if depth == 0 => {
                        found = true;
                        break;
                    }
                    ')' | ']' | '}' => {
                        depth = depth.saturating_sub(1);
                    }
                    ':' if depth == 0 => {
                        // Check next char for '='
                        let rest_after = &after_trim[byte_idx + ch.len_utf8()..];
                        if rest_after.starts_with('=') {
                            found = true;
                            break;
                        }
                    }
                    _ => {}
                }
                end_byte = byte_idx + ch.len_utf8();
            }
            if found || end_byte > 0 {
                let fun_expr = after_trim[..end_byte].trim_end();
                if !fun_expr.is_empty() {
                    result.push_str(before);
                    result.push_str(pat.as_str());
                    result.push('(');
                    result.push_str(fun_expr);
                    result.push(')');
                    let skip = after.len() - after_trim.len();
                    rest = &after[skip + end_byte..];
                    continue;
                }
            }
        }
        if after_trim.starts_with('(') {
            result.push_str(before);
            result.push_str(pat.as_str());
            rest = after;
            continue;
        }
        let mut depth = 0usize;
        let mut comma_pos = None;
        let mut has_mem = false;
        for (i, ch) in after.char_indices() {
            match ch {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                ',' if depth == 0 => {
                    comma_pos = Some(i);
                    break;
                }
                _ => {
                    if depth == 0 && after[i..].starts_with("Mem ") {
                        has_mem = true;
                    }
                }
            }
        }
        if let Some(cp) = comma_pos {
            if !has_mem {
                let var_part = after[..cp].trim();
                let body = &after[cp + 1..];
                let var_name = if let Some(colon_pos) = var_part.find(':') {
                    var_part[..colon_pos].trim()
                } else {
                    var_part
                };
                let var_name = if var_name.is_empty() || var_name == "_" {
                    "x"
                } else {
                    var_name
                };
                if var_part.contains(' ') || var_part.contains('(') || var_part.contains(')') {
                    result.push_str(before);
                    result.push_str(pat.as_str());
                    rest = after;
                    continue;
                }
                result.push_str(before);
                result.push_str("fun ");
                result.push_str(var_name);
                result.push_str(" ->");
                result.push_str(body);
                rest = "";
                break;
            }
        }
        result.push_str(before);
        result.push_str(pat.as_str());
        rest = after;
    }
    result.push_str(rest);
    result
}
/// Normalize `‖expr‖` norm notation (U+2016 double vertical line) to `(Norm expr)`.
/// If there's an odd number of ‖, unpaired ones become ` Fuzzy ` (game theory).
fn normalize_norm_notation(src: &str) -> String {
    let count = src.chars().filter(|&c| c == '\u{2016}').count();
    if count == 0 {
        return src.to_string();
    }
    // If odd count, replace ALL ‖ with Fuzzy (game theory context dominates)
    if count % 2 != 0 {
        return src.replace('\u{2016}', " Fuzzy ");
    }
    // Depth-based approach to handle nested norms like ‖fderiv ℝ (fun x => ‖f x‖ ^ p) x‖
    // Each ‖ is open if at even depth, close if at odd depth (depth tracks open norms).
    let mut result = String::with_capacity(src.len() + 16);
    let mut norm_depth: usize = 0;
    for ch in src.chars() {
        if ch == '\u{2016}' {
            if norm_depth == 0 {
                // Always open at depth 0
                result.push_str("(Norm ");
                norm_depth += 1;
            } else {
                // At depth > 0, check context: if preceded by operator/open-paren/space-arrow,
                // this is a nested open; otherwise it's a close.
                // Heuristic: look at what's before this ‖ in the result.
                // If last non-space char is an operator or open-bracket, it's an inner open.
                let trimmed = result.trim_end();
                let last_ch = trimmed.chars().last().unwrap_or(' ');
                if matches!(
                    last_ch,
                    '(' | '['
                        | ','
                        | '>'
                        | '='
                        | '+'
                        | '-'
                        | '*'
                        | '/'
                        | '<'
                        | '≤'
                        | '≥'
                        | '{'
                        | '|'
                        | '∧'
                        | '∨'
                ) || trimmed.ends_with("->")
                    || trimmed.ends_with("=>")
                    || trimmed.ends_with("Norm")
                {
                    // Nested open
                    result.push_str("(Norm ");
                    norm_depth += 1;
                } else {
                    // Close
                    result.push(')');
                    norm_depth -= 1;
                }
            }
        } else {
            result.push(ch);
        }
    }
    result
}
/// Normalize anonymous dot-constructor syntax (`.foo x`) by stripping the leading dot.
/// In Lean 4, `.foo x` means "constructor foo from the inferred namespace."
/// We strip the `.` when it follows whitespace/punctuation before a word character.
fn normalize_anon_dot_constructors(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        if chars[i] == '.'
            && i > 0
            && matches!(chars[i - 1], ' ' | '(' | '[' | ',' | '=' | '-')
            && i + 1 < len
            && chars[i + 1].is_alphabetic()
        {
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
fn normalize_subtype_sets(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < len {
        if chars[i] == '{' {
            let brace_start = i;
            let mut j = i + 1;
            let mut depth = 0usize;
            let mut slash_slash_pos: Option<usize> = None;
            let mut brace_end_pos: Option<usize> = None;
            while j < len {
                match chars[j] {
                    '{' | '(' | '[' => {
                        depth += 1;
                        j += 1;
                    }
                    ')' | ']' => {
                        depth = depth.saturating_sub(1);
                        j += 1;
                    }
                    '}' if depth == 0 => {
                        brace_end_pos = Some(j);
                        break;
                    }
                    '}' => {
                        depth = depth.saturating_sub(1);
                        j += 1;
                    }
                    '/' if depth == 0 && j + 1 < len && chars[j + 1] == '/' => {
                        slash_slash_pos = Some(j);
                        j += 2;
                    }
                    _ => {
                        j += 1;
                    }
                }
            }
            if let (Some(slash_pos), Some(end_pos)) = (slash_slash_pos, brace_end_pos) {
                let inner: String = chars[i + 1..slash_pos].iter().collect();
                let inner = inner.trim();
                let pred: String = chars[slash_pos + 2..end_pos].iter().collect();
                let pred = pred.trim().to_string();
                let (var_name, type_part) = if let Some(colon_pos) = inner.find(" : ") {
                    let var = inner[..colon_pos].trim().to_string();
                    let ty = inner[colon_pos + 3..].trim().to_string();
                    (var, Some(ty))
                } else {
                    (inner.trim().to_string(), None)
                };
                if !var_name.is_empty() && !var_name.contains('{') {
                    if let Some(ty) = type_part {
                        result
                            .push_str(&format!("(Subtype {} (fun {} -> {}))", ty, var_name, pred));
                    } else {
                        result.push_str(&format!("(Subtype (fun {} -> {}))", var_name, pred));
                    }
                    i = end_pos + 1;
                    continue;
                }
            }
            let _ = brace_start;
            result.push(chars[i]);
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize `|expr|` absolute value bars in type positions → `(AbsVal expr)`.
///
/// Lean 4: `|a|` means absolute value. OxiLean has no `|x|` syntax.
/// By the time this runs, proof bodies have been replaced with `sorry`,
/// so remaining `|` chars are almost exclusively in type positions.
fn normalize_abs_val_notation(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(s.len() + 16);
    let mut i = 0;
    while i < len {
        if chars[i] == '|' {
            let mut j = i + 1;
            let mut depth: usize = 0;
            let mut found_close = None;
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
                    '|' if depth == 0 => {
                        found_close = Some(j);
                        break;
                    }
                    '\n' | ';' => break,
                    ':' if depth == 0 && j + 1 < len && chars[j + 1] == '=' => break,
                    _ => {
                        j += 1;
                    }
                }
            }
            if let Some(close) = found_close {
                let inner: String = chars[i + 1..close].iter().collect();
                let inner_trimmed = inner.trim();
                if !inner_trimmed.is_empty() && !inner_trimmed.starts_with(' ') {
                    result.push_str(&format!("(AbsVal {})", inner_trimmed));
                    i = close + 1;
                    continue;
                }
            }
            result.push('|');
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize `|expr|ₘ` monoid absolute value → `(mabs expr)`.
/// Must run BEFORE `ₘ → m` replacement.
fn normalize_mabs_notation(src: &str) -> String {
    if !src.contains('\u{2098}') || !src.contains('|') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        if chars[i] == '|' {
            let mut j = i + 1;
            let mut depth: usize = 0;
            let mut found_close = None;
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
                    '|' if depth == 0 => {
                        // Check if followed by ₘ
                        if j + 1 < len && chars[j + 1] == '\u{2098}' {
                            found_close = Some(j);
                        }
                        break;
                    }
                    '\n' | ';' => break,
                    ',' if depth == 0 => break,
                    ':' if depth == 0
                        && j + 1 < len
                        && chars[j + 1] == '='
                        && (j < 2 || chars[j - 1] != '!') =>
                    {
                        break;
                    }
                    _ => {
                        j += 1;
                    }
                }
            }
            if let Some(close) = found_close {
                let inner: String = chars[i + 1..close].iter().collect();
                let inner_trimmed = inner.trim();
                if !inner_trimmed.is_empty() {
                    result.push_str(&format!("(mabs {})", inner_trimmed));
                    i = close + 2; // skip |close| + ₘ
                    continue;
                }
            }
            result.push('|');
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize `{ x | P x }` set-builder notation → `(SetOf (fun x -> P x))`.
///
/// Lean 4: `{ x : T | P x }` is set comprehension (OxiLean uses `SetOf`).
/// Distinguishes set-builder (`{ x | P }`) from set-literals (`{a, b, c}`).
fn normalize_set_builder_notation(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(s.len() + 32);
    let mut i = 0;
    while i < len {
        if chars[i] == '{' {
            let mut depth: usize = 0;
            let mut pipe_pos: Option<usize> = None;
            let mut brace_end: Option<usize> = None;
            let mut has_comma = false;
            let mut quantifier_depth: usize = 0;
            let mut k = i + 1;
            loop {
                if k >= len {
                    break;
                }
                if depth == 0 {
                    let is_forall_char = chars[k] == '\u{2200}';
                    let is_exists_char = chars[k] == '\u{2203}';
                    let is_forall_kw = k + 6 <= len
                        && chars[k..k + 6].iter().collect::<String>() == "forall"
                        && (k + 6 >= len
                            || (!chars[k + 6].is_alphanumeric() && chars[k + 6] != '_'));
                    let is_exists_kw = k + 6 <= len
                        && chars[k..k + 6].iter().collect::<String>() == "exists"
                        && (k + 6 >= len
                            || (!chars[k + 6].is_alphanumeric() && chars[k + 6] != '_'));
                    if is_forall_char || is_exists_char {
                        quantifier_depth += 1;
                        k += 1;
                        continue;
                    }
                    if is_forall_kw || is_exists_kw {
                        quantifier_depth += 1;
                        k += 6;
                        continue;
                    }
                }
                match chars[k] {
                    '{' | '(' | '[' => {
                        depth += 1;
                        k += 1;
                    }
                    ')' | ']' => {
                        depth = depth.saturating_sub(1);
                        k += 1;
                    }
                    '}' if depth == 0 => {
                        brace_end = Some(k);
                        break;
                    }
                    '}' => {
                        depth = depth.saturating_sub(1);
                        k += 1;
                    }
                    '|' if depth == 0 && pipe_pos.is_none() => {
                        pipe_pos = Some(k);
                        quantifier_depth = 0;
                        k += 1;
                    }
                    ',' if depth == 0 && pipe_pos.is_none() => {
                        if quantifier_depth > 0 {
                            quantifier_depth -= 1;
                            k += 1;
                        } else {
                            has_comma = true;
                            break;
                        }
                    }
                    ',' if depth == 0 => {
                        quantifier_depth = quantifier_depth.saturating_sub(1);
                        k += 1;
                    }
                    _ => {
                        k += 1;
                    }
                }
            }
            if !has_comma {
                if let (Some(pipe), Some(end)) = (pipe_pos, brace_end) {
                    let binder: String = chars[i + 1..pipe].iter().collect();
                    let binder = binder.trim().to_string();
                    let body: String = chars[pipe + 1..end].iter().collect();
                    let body = normalize_set_builder_notation(body.trim());
                    if !binder.is_empty() && !body.is_empty() {
                        if let Some(mem_pos) = binder.find(" Mem ") {
                            let var = binder[..mem_pos].trim();
                            let collection = binder[mem_pos + 5..].trim();
                            result.push_str(&format!(
                                "(SetOf (fun {} -> {} Mem {} && {}))",
                                var, var, collection, body
                            ));
                        } else if binder.contains(':') {
                            // Strip outer parens to avoid double-wrapping: (B : Set α) → B : Set α
                            let binder_inner = if binder.starts_with('(') && binder.ends_with(')') {
                                &binder[1..binder.len() - 1]
                            } else {
                                &binder
                            };
                            result
                                .push_str(&format!("(SetOf (fun ({}) -> {}))", binder_inner, body));
                        } else {
                            result.push_str(&format!("(SetOf (fun {} -> {}))", binder, body));
                        }
                        i = end + 1;
                        continue;
                    }
                }
            }
            result.push('{');
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize `#{...}` and `#[...]` cardinality notation by stripping the `#` prefix.
///
/// Lean 4: `#{a ∈ s | p}` is finset builder+cardinality. We strip `#` to leave `{...}`.
/// The braced expression will then be handled by `normalize_set_literals` or `normalize_singleton_sets`.
fn normalize_finset_card_notation(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '#' && i + 1 < len && (chars[i + 1] == '{' || chars[i + 1] == '[') {
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize `with` filter notation in BigSum/BigProd.
///
/// Lean 4: `∑ m ∈ range n with m ∣ n, body` becomes after earlier normalizations:
/// `BigSum m Mem range n with m Dvd n, body`
/// We strip the ` with <condition>` part (up to the next `,` at depth 0)
/// as an approximation to make the expression parseable.
fn normalize_with_filter(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if i + 6 <= len {
            let word: String = chars[i..i + 6].iter().collect();
            if word == " with " {
                let mut j = i + 6;
                let mut depth: usize = 0;
                while j < len {
                    match chars[j] {
                        '(' | '{' | '[' => {
                            depth += 1;
                            j += 1;
                        }
                        ')' | '}' | ']' if depth > 0 => {
                            depth -= 1;
                            j += 1;
                        }
                        ',' if depth == 0 => {
                            break;
                        }
                        _ => {
                            j += 1;
                        }
                    }
                }
                result.push(' ');
                i = j;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}
/// Normalize postfix factorial `n !` → `(Factorial n)`.
///
/// Lean 4 uses postfix `!` for factorial: `n!` or `n !`.
/// OxiLean parser treats `!` as prefix negation, so convert:
/// `emultiplicity 2 n ! < n` → `emultiplicity 2 (Factorial n) < n`
fn normalize_postfix_factorial(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(s.len() + 16);
    let mut i = 0;
    while i < len {
        if chars[i] == '!' {
            let next = if i + 1 < len { chars[i + 1] } else { '\0' };
            if next == '=' {
                result.push('!');
                i += 1;
                continue;
            }
            if next.is_alphanumeric() || next == '_' || next == '(' || next == '[' {
                result.push('!');
                i += 1;
                continue;
            }
            let result_chars: Vec<char> = result.chars().collect();
            let mut j = result_chars.len();
            while j > 0 && result_chars[j - 1] == ' ' {
                j -= 1;
            }
            let word_end = j;
            if j > 0 && result_chars[j - 1] == ')' {
                let mut depth = 0usize;
                let mut k = j;
                let mut found_open = false;
                while k > 0 {
                    k -= 1;
                    match result_chars[k] {
                        ')' => depth += 1,
                        '(' => {
                            if depth == 1 {
                                found_open = true;
                                break;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    }
                }
                if found_open {
                    let inner: String = result_chars[k..j].iter().collect();
                    let prefix: String = result_chars[..k].iter().collect();
                    result = prefix;
                    result.push_str(&format!("(Factorial {})", inner));
                    i += 1;
                    continue;
                }
            }
            let is_word_char = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
            loop {
                while j > 0 && is_word_char(result_chars[j - 1]) {
                    j -= 1;
                }
                // Dotted name `H.index !`: continue over `.` between identifier parts.
                if j > 1
                    && j < word_end
                    && result_chars[j - 1] == '.'
                    && is_word_char(result_chars[j - 2])
                {
                    j -= 1;
                } else {
                    break;
                }
            }
            let word_start = j;
            if word_start < word_end {
                let word: String = result_chars[word_start..word_end].iter().collect();
                let prefix: String = result_chars[..word_start].iter().collect();
                result = prefix;
                result.push_str(&format!("(Factorial {})", word));
            } else {
                result.push('!');
            }
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize postfix `#` (primorial): `n#` → `(Primorial n)`.
#[allow(dead_code)]
fn normalize_postfix_primorial(src: &str) -> String {
    if !src.contains('#') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        if chars[i] == '#'
            && i > 0
            && (chars[i - 1].is_alphanumeric()
                || chars[i - 1] == '_'
                || chars[i - 1] == ')'
                || chars[i - 1] == '\'')
            && (i + 1 >= len || chars[i + 1] == ' ' || chars[i + 1] == ')' || chars[i + 1] == ',')
        {
            // Find the preceding word or parenthesized expression
            let result_chars: Vec<char> = result.chars().collect();
            let mut j = result_chars.len();
            while j > 0 && result_chars[j - 1] == ' ' {
                j -= 1;
            }
            let word_end = j;
            if j > 0 && result_chars[j - 1] == ')' {
                // Parenthesized: (expr)# → (Primorial (expr))
                let mut depth = 0usize;
                let mut k = j;
                let mut found_open = false;
                while k > 0 {
                    k -= 1;
                    match result_chars[k] {
                        ')' => depth += 1,
                        '(' => {
                            if depth == 1 {
                                found_open = true;
                                break;
                            }
                            depth -= 1;
                        }
                        _ => {}
                    }
                }
                if found_open {
                    let inner: String = result_chars[k..j].iter().collect();
                    let prefix: String = result_chars[..k].iter().collect();
                    result = prefix;
                    result.push_str(&format!("(Primorial {})", inner));
                } else {
                    result.push('#');
                }
            } else {
                while j > 0
                    && (result_chars[j - 1].is_alphanumeric()
                        || result_chars[j - 1] == '_'
                        || result_chars[j - 1] == '\'')
                {
                    j -= 1;
                }
                let word_start = j;
                if word_start < word_end {
                    let word: String = result_chars[word_start..word_end].iter().collect();
                    let prefix: String = result_chars[..word_start].iter().collect();
                    result = prefix;
                    result.push_str(&format!("(Primorial {})", word));
                } else {
                    result.push('#');
                }
            }
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize `{{expr}}` double braces → `(singleton (singleton expr))`.
fn normalize_double_braces(src: &str) -> String {
    if !src.contains("{{") {
        return src.to_string();
    }
    let mut s = src.to_string();
    // Repeatedly replace innermost {{ ... }} with (singleton_inner ...)
    while let Some(pos) = s.find("{{") {
        let after = &s[pos + 2..];
        // Find matching }}
        let mut depth = 0usize;
        let mut close = None;
        for (i, ch) in after.char_indices() {
            match ch {
                '{' => depth += 1,
                '}' if depth == 0 => {
                    if i + 1 < after.len() && after.as_bytes()[i + 1] == b'}' {
                        close = Some(i);
                        break;
                    } else {
                        break;
                    }
                }
                '}' => depth -= 1,
                _ => {}
            }
        }
        if let Some(cp) = close {
            let inner = after[..cp].trim();
            s = format!(
                "{}(singleton (singleton {})){}",
                &s[..pos],
                inner,
                &after[cp + 2..]
            );
        } else {
            break;
        }
    }
    s
}

/// Normalize `∗` (U+2217): postfix Kleene star `l∗` → `l_Star`, otherwise ` * `.
fn normalize_kleene_star(src: &str) -> String {
    if !src.contains('\u{2217}') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        if chars[i] == '\u{2217}' {
            let prev_is_word = i > 0
                && (chars[i - 1].is_alphanumeric()
                    || chars[i - 1] == '_'
                    || chars[i - 1] == '\''
                    || chars[i - 1] == ')'
                    || chars[i - 1] == '}'
                    || chars[i - 1] == ']'
                    || chars[i - 1] == '\u{2217}');
            let next_is_word = i + 1 < len
                && (chars[i + 1].is_alphanumeric() || chars[i + 1] == '_' || chars[i + 1] == '(');
            if prev_is_word {
                result.push_str("_Star");
            } else if next_is_word {
                // Prefix ∗x (nimber notation) → (nimStar x)
                result.push_str("nimStar ");
            } else {
                result.push_str(" * ");
            }
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize numeric field access `.1` `.2` `.3` → `_fst` `_snd` `_trd`.
///
/// Lean 4 `s.1` accesses the first field of a sigma/tuple type.
/// OxiLean does not support `.digit` field access syntax, so we replace:
/// `ident.1` → `ident_fst`, `ident.2` → `ident_snd`, `ident.3` → `ident_trd`
fn normalize_numeric_field_access(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        // Match `.N` after alphanumeric, _, ', ) — direct field access like `p.1`
        let direct_access = chars[i] == '.'
            && i > 0
            && (chars[i - 1].is_alphanumeric()
                || chars[i - 1] == '_'
                || chars[i - 1] == '\''
                || chars[i - 1] == ')')
            && i + 1 < len
            && chars[i + 1].is_ascii_digit();
        // Match ` .N` after a word char — spaced field access like `p Inv .1`
        // (occurs when ⁻¹ is normalized to ` Inv `)
        let spaced_access = chars[i] == '.'
            && i >= 2
            && chars[i - 1] == ' '
            && (chars[i - 2].is_alphanumeric()
                || chars[i - 2] == '_'
                || chars[i - 2] == '\''
                || chars[i - 2] == ')')
            && i + 1 < len
            && chars[i + 1].is_ascii_digit();
        if direct_access || spaced_access {
            if spaced_access {
                // Remove trailing space so `Inv .1` → `Inv_fst` (no space before suffix)
                if result.ends_with(' ') {
                    result.pop();
                }
            }
            i += 1;
            let digit_start = i;
            while i < len && chars[i].is_ascii_digit() {
                i += 1;
            }
            let digit: String = chars[digit_start..i].iter().collect();
            let suffix = match digit.as_str() {
                "1" => "_fst",
                "2" => "_snd",
                "3" => "_trd",
                _ => "_nth",
            };
            result.push_str(suffix);
            // Consume chained field access after _fst/_snd/_trd/_nth: `.field` → `_field`
            while i < len && chars[i] == '.' && i + 1 < len && chars[i + 1].is_alphabetic() {
                i += 1; // skip '.'
                result.push('_');
                while i < len && (chars[i].is_alphanumeric() || chars[i] == '_' || chars[i] == '\'')
                {
                    result.push(chars[i]);
                    i += 1;
                }
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Normalize multi-element set/finset literals `{a, b, c}` to function application form.
///
/// In Lean 4, `{false, true}` is a finite set literal.
/// OxiLean parser interprets `{...}` as implicit binders, causing parse failures.
/// We replace `{a, b}` → `(insert a (singleton b))` etc.
/// Only applies to cases where `{` contains commas at depth 0 (multi-element sets).
fn normalize_set_literals(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 32);
    let mut i = 0;
    while i < len {
        if chars[i] == '{' {
            let brace_start = i;
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut top_level_commas = 0usize;
            let mut has_colon = false;
            let mut has_pipe = false;
            while j < len && depth > 0 {
                match chars[j] {
                    '{' => {
                        depth += 1;
                        j += 1;
                    }
                    '}' => {
                        depth = depth.saturating_sub(1);
                        j += 1;
                    }
                    ':' if depth == 1 => {
                        has_colon = true;
                        j += 1;
                    }
                    '|' if depth == 1 => {
                        has_pipe = true;
                        j += 1;
                    }
                    ',' if depth == 1 => {
                        top_level_commas += 1;
                        j += 1;
                    }
                    _ => {
                        j += 1;
                    }
                }
            }
            let shape = if depth == 0 {
                brace_literal_shape(&chars[brace_start + 1..j - 1].iter().collect::<String>())
            } else {
                BraceShape::Other
            };
            if let BraceShape::Literal(elements) = &shape {
                result.push_str(&build_set_literal(elements));
                i = j;
            } else if matches!(shape, BraceShape::Empty) {
                result.push_str("empty_set");
                i = j;
            } else if depth == 0 && top_level_commas > 0 && !has_colon && !has_pipe {
                let inner: String = chars[brace_start + 1..j - 1].iter().collect();
                let elements = split_top_level_commas(&inner);
                let nested = build_set_expr(&elements);
                result.push_str(&nested);
                i = j;
            } else {
                let raw: String = chars[brace_start..j].iter().collect();
                result.push_str(&raw);
                i = j;
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Split a string by top-level commas (not inside brackets).
fn split_top_level_commas(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < len {
        match chars[i] {
            '(' | '{' | '[' => {
                depth += 1;
                current.push(chars[i]);
                i += 1;
            }
            ')' | '}' | ']' => {
                depth = depth.saturating_sub(1);
                current.push(chars[i]);
                i += 1;
            }
            ',' if depth == 0 => {
                parts.push(current.trim().to_string());
                current = String::new();
                i += 1;
            }
            _ => {
                current.push(chars[i]);
                i += 1;
            }
        }
    }
    if !current.trim().is_empty() {
        parts.push(current.trim().to_string());
    }
    parts
}
/// Build nested insert/singleton expression from a list of elements.
fn build_set_expr(elements: &[String]) -> String {
    match elements.len() {
        0 => "empty_set".to_string(),
        1 => format!("(singleton {})", elements[0]),
        _ => {
            let rest = build_set_expr(&elements[1..]);
            format!("(insert {} {})", elements[0], rest)
        }
    }
}
/// Strip equation-compiler-style match branches from declarations.
///
/// Lean 4 allows defining functions via pattern matching without `:=`:
///   `def f : T → U | pat1 => body1 | pat2 => body2`
///
/// After normalization, these become:
///   `def f : T -> U | pat1 -> body1 | pat2 -> body2`
///
/// or after partial proof replacement:
///   `theorem foo : T := sorry | pat -> body`
///
/// This function strips these branches, replacing with `:= sorry` if needed.
fn strip_equation_branches(src: &str) -> String {
    // If already has `:= sorry` followed by `| ... ->`, strip the trailing branches
    if let Some(sorry_pos) = src.find(":= sorry") {
        let after_sorry = src[sorry_pos + ":= sorry".len()..].trim_start();
        if after_sorry.starts_with('|') || after_sorry.starts_with("| ") {
            return src[..sorry_pos + ":= sorry".len()].to_string();
        }
    }

    // Also look for ` | ` at depth 0 BEFORE `:=` — equation branches in the type
    // e.g., `def factorial : T | (0, _) := sorry` → `def factorial : T := sorry`
    // Find `| ` at depth 0 that could be an equation branch
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut depth = 0usize;
    let mut i = 0;
    // Skip past the declaration keyword and name
    let starts_decl = src.starts_with("theorem ")
        || src.starts_with("lemma ")
        || src.starts_with("def ")
        || src.starts_with("axiom ");
    if !starts_decl {
        return src.to_string();
    }

    while i < len {
        match bytes[i] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                i += 1;
            }
            b'|' if depth == 0 && i > 0 => {
                // Check it's ` | ` (space before and after) — equation branch
                let prev_space = i > 0 && bytes[i - 1] == b' ';
                let next_space = i + 1 < len && (bytes[i + 1] == b' ' || bytes[i + 1] == b'(');
                if prev_space && next_space {
                    // Check that the remaining content has `->` — it's a branch
                    let rest = &src[i..];
                    if rest.contains("->") {
                        let before = src[..i].trim_end();
                        return format!("{before} := sorry");
                    }
                }
                i += 1;
            }
            _ => {
                i += 1;
            }
        }
    }
    src.to_string()
}

/// Strip Lean 4 line comments (`-- ...`) from declarations.
/// These appear when multi-line declarations contain comment lines that get joined.
/// Must be careful not to strip `:= sorry --` at end (but the comment is harmless there).
fn strip_line_comments(src: &str) -> String {
    if !src.contains("--") {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(pos) = rest.find("--") {
        // Check if this is inside a string literal or special operator (like `->`)
        // `--` is only a comment if preceded by whitespace or start-of-line
        if pos > 0 {
            let prev = rest.as_bytes()[pos - 1];
            if prev != b' ' && prev != b'\t' && prev != b'(' && prev != b'\n' {
                // Not a comment start (e.g., inside an identifier or operator)
                result.push_str(&rest[..pos + 2]);
                rest = &rest[pos + 2..];
                continue;
            }
        }
        // This is a line comment. Strip everything from `--` to end-of-line or end-of-string.
        result.push_str(&rest[..pos]);
        // Find the end of the comment (next newline or end of string)
        if let Some(nl) = rest[pos..].find('\n') {
            rest = &rest[pos + nl..];
        } else {
            // Comment goes to end of string
            rest = "";
            break;
        }
    }
    result.push_str(rest);
    result
}

/// Normalize Lean 4 metaprogramming syntax that OxiLean can't parse.
///
/// - Double backticks: `` ``name `` → `name`
/// - Single backtick: `` `name `` → `name`
/// - `Q(T)` quoting macro → `(QExpr (T))`
/// - `$ident` interpolation → `ident`
fn normalize_metaprogramming(src: &str) -> String {
    // Strip double backticks first (``name → name)
    let s = src.replace("``", "");
    // Strip single backtick before identifiers (`name → name)
    let mut result = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '`' && i + 1 < len && (chars[i + 1].is_alphanumeric() || chars[i + 1] == '_')
        {
            // Skip the backtick, keep the identifier
            i += 1;
        } else if chars[i] == '$'
            && i + 1 < len
            && (chars[i + 1].is_alphabetic() || chars[i + 1] == '_' || chars[i + 1] == '(')
        {
            // Skip the $, keep the identifier or expression
            i += 1;
        } else if chars[i] == '$' {
            // Strip standalone $ (metaprogramming antiquotation)
            i += 1;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    normalize_quote_macro(&result)
}

/// Normalize Lie bracket notation `⁅x, y⁆` → `(LieBracket x y)`.
fn normalize_lie_brackets(src: &str) -> String {
    // Process inside-out: keep running until no more ⁅...⁆ pairs
    let mut s = src.to_string();
    loop {
        if !s.contains('\u{2045}') {
            break;
        }
        let chars: Vec<char> = s.chars().collect();
        let len = chars.len();
        let mut result = String::with_capacity(s.len());
        let mut i = 0;
        let mut changed = false;
        while i < len {
            if chars[i] == '\u{2046}' {
                // Found close ⁆ — scan backward for matching open ⁅
                let close_pos = result.len();
                let _ = close_pos;
                if let Some(open_byte) = result.rfind('\u{2045}') {
                    let inner = result[open_byte + '\u{2045}'.len_utf8()..].to_string();
                    result.truncate(open_byte);
                    // Find first comma at depth 0 in inner
                    let mut depth = 0usize;
                    let mut comma_pos = None;
                    for (ci, ch) in inner.char_indices() {
                        match ch {
                            '(' | '[' | '{' => depth += 1,
                            ')' | ']' | '}' => depth = depth.saturating_sub(1),
                            ',' if depth == 0 => {
                                comma_pos = Some(ci);
                                break;
                            }
                            _ => {}
                        }
                    }
                    let inner_fixed = if let Some(cp) = comma_pos {
                        format!("{} {}", inner[..cp].trim(), inner[cp + 1..].trim())
                    } else {
                        inner.trim().to_string()
                    };
                    result.push_str("(LieBracket ");
                    result.push_str(&inner_fixed);
                    result.push(')');
                    changed = true;
                } else {
                    result.push(chars[i]);
                }
                i += 1;
            } else {
                result.push(chars[i]);
                i += 1;
            }
        }
        s = result;
        if !changed {
            break;
        }
    }
    s
}
