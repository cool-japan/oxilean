// Part of `normalize.rs` (the module `normalize`), included with `include!` to keep each file under
// the 2,000-line limit; the items are those of the module itself.
/// Normalize the arrow+subscript operators that are left without a bracket:
/// `L₁ →ₗ⁅R⁆ L₂` (a Lie algebra hom) → `L₁  LinearMap ⁅R⁆ L₂`, `A →ₐ B` → `A  AlgHom  B`.
///
/// The forms with a bracket (`→ₗ[R]`, `→ₐ[R]`, `→ₛₗ.[σ]`) are rewritten earlier, with their
/// operands, by normalize_operands.rs.
fn normalize_arrow_subscript_brackets(src: &str) -> String {
    let patterns: &[(&str, &str)] = &[
        ("\u{2192}\u{209B}\u{2097}", " SemilinearMap "), // →ₛₗ
        ("\u{2192}\u{2097}.", " LinearPMap "),           // →ₗ.
        ("\u{2192}\u{2097}", " LinearMap "),             // →ₗ
        ("\u{2192}\u{2091}+*", " MulSemiringActionHom "), // →ₑ+*
        ("\u{2192}\u{2091}+", " DistribMulActionHom "),  // →ₑ+
        ("\u{2192}\u{2091}", " MulActionHom "),          // →ₑ
        ("\u{2192}\u{2090}", " AlgHom "),                // →ₐ
        ("\u{2192}\u{2098}", " AEEqFun "),               // →ₘ
    ];
    let mut s = src.to_string();
    for &(pat, replacement) in patterns {
        if s.contains(pat) {
            s = s.replace(pat, replacement);
        }
    }
    s
}

/// Replace bare singleton set/multiset `{x}` in type expressions with `(singleton x)`.
///
/// In Lean 4, `{a}` in type position is a singleton multiset/finset.
/// OxiLean parser interprets `{...}` as an implicit binder or block, causing failures.
/// We detect `{ident}` patterns (no `:` inside, single identifier) and replace them.
fn normalize_singleton_sets(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        if chars[i] == '{' {
            let preceded_by_quantifier = {
                let trimmed = result.trim_end();
                trimmed.ends_with('\u{2200}')
                    || trimmed.ends_with('\u{2203}')
                    || trimmed.ends_with("forall")
                    || trimmed.ends_with("exists")
            };
            let brace_start = i;
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut paren_depth = 0usize;
            let mut found_colon_direct = false;
            let mut found_space = false;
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
                    '(' => {
                        paren_depth += 1;
                        j += 1;
                    }
                    ')' => {
                        paren_depth = paren_depth.saturating_sub(1);
                        j += 1;
                    }
                    ':' if paren_depth == 0 && depth == 1 => {
                        found_colon_direct = true;
                        j += 1;
                    }
                    ' ' | '\t' | '\n' => {
                        found_space = true;
                        j += 1;
                    }
                    _ => {
                        j += 1;
                    }
                }
            }
            if depth == 0 {
                let inner: String = chars[brace_start + 1..j - 1].iter().collect();
                let inner_trimmed = inner.trim();
                let has_pipe = has_depth0_char(inner_trimmed, '|');
                let has_comma = has_depth0_char(inner_trimmed, ',');
                let is_singleton =
                    !found_colon_direct && !has_pipe && !has_comma && !inner_trimmed.is_empty();
                let is_simple_ident = is_singleton
                    && !found_space
                    && inner_trimmed.chars().all(|c| {
                        c.is_alphanumeric()
                            || c == '_'
                            || c == '\''
                            || c == '!'
                            || c == '.'
                            || c == '-'
                    });
                let is_func_app = is_singleton && found_space;
                if preceded_by_quantifier && is_func_app {
                    result.push('(');
                    result.push_str(inner_trimmed);
                    result.push(')');
                } else if preceded_by_quantifier && is_simple_ident {
                    // Implicit binder: ∀ {n} → keep as (n : _)
                    result.push('(');
                    result.push_str(inner_trimmed);
                    result.push_str(" : _)");
                } else if is_simple_ident {
                    let singleton_content = if let Some(rest) = inner_trimmed.strip_prefix('!') {
                        format!("(not {rest})")
                    } else {
                        inner_trimmed.to_string()
                    };
                    result.push_str("(singleton ");
                    result.push_str(&singleton_content);
                    result.push(')');
                } else if is_func_app {
                    result.push_str("(singleton (");
                    result.push_str(inner_trimmed);
                    result.push_str("))");
                } else if is_singleton && !is_simple_ident && !is_func_app {
                    // Bracket-containing singletons: {[]} → (singleton ListNil),
                    // {()} → (singleton Unit_mk), {(expr)} → (singleton (expr))
                    if inner_trimmed == "[]" {
                        result.push_str("(singleton ListNil)");
                    } else if inner_trimmed == "()" {
                        result.push_str("(singleton Unit_mk)");
                    } else {
                        result.push_str("(singleton ");
                        result.push_str(inner_trimmed);
                        result.push(')');
                    }
                } else if preceded_by_quantifier && found_colon_direct {
                    // Implicit typed binder in forall: {α β : T} → (α β : T)
                    result.push('(');
                    result.push_str(inner_trimmed);
                    result.push(')');
                } else {
                    let raw: String = chars[brace_start..j].iter().collect();
                    result.push_str(&raw);
                }
                i = j;
            } else {
                result.push(chars[i]);
                i += 1;
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize `::` (cons) without surrounding spaces: `a::l` → `a Cons l`.
fn normalize_cons_without_spaces(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 16);
    let mut i = 0;
    while i < len {
        if chars[i] == ':'
            && i + 1 < len
            && chars[i + 1] == ':'
            && i > 0
            && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_' || chars[i - 1] == '\'')
            && i + 2 < len
            && (chars[i + 2].is_alphanumeric() || chars[i + 2] == '_' || chars[i + 2] == '(')
        {
            result.push_str(" Cons ");
            i += 2;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize `Integral x in S, body` → `Integral S (fun x -> body)`.
/// Also handles `IntegralInv x in S, body`.
fn normalize_integral_in(src: &str) -> String {
    let mut result = src.to_string();
    for op in &[
        "Integral",
        "IntegralInv",
        "AvgIntegral",
        "AvgIntegralInv",
        "ContourIntegral",
        "CurveIntegral",
        "SurfaceIntegral",
    ] {
        result = normalize_integral_in_op(&result, op);
    }
    result
}

#[allow(dead_code)]
fn normalize_integral_in_op(src: &str, op: &str) -> String {
    if !src.contains(op) {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len() + 32);
    let mut rest = src;
    let pat = format!("{} ", op);
    while let Some(pos) = rest.find(&pat) {
        // Word boundary check: don't match if preceded by alphanumeric/underscore
        if pos > 0 {
            let prev_byte = rest.as_bytes()[pos - 1];
            if prev_byte.is_ascii_alphanumeric() || prev_byte == b'_' {
                result.push_str(&rest[..pos + pat.len()]);
                rest = &rest[pos + pat.len()..];
                continue;
            }
        }
        result.push_str(&rest[..pos]);
        let after = &rest[pos + pat.len()..];
        // Look for " in " at depth 0
        let mut depth = 0usize;
        let mut in_pos = None;
        let chars: Vec<char> = after.chars().collect();
        let mut ci = 0;
        let mut byte_i = 0;
        while ci < chars.len() {
            match chars[ci] {
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 && ci + 3 < chars.len() {
                let word: String = chars[ci..ci + 4].iter().collect();
                if word == " in " {
                    in_pos = Some(byte_i);
                    break;
                }
            }
            byte_i += chars[ci].len_utf8();
            ci += 1;
        }
        if let Some(ip) = in_pos {
            let var_part = after[..ip].trim();
            let after_in = &after[ip + 4..];
            // Find comma at depth 0 for body separator
            let mut depth2 = 0usize;
            let mut comma_pos = None;
            for (ci2, ch) in after_in.char_indices() {
                match ch {
                    '(' | '[' | '{' => depth2 += 1,
                    ')' | ']' | '}' => depth2 = depth2.saturating_sub(1),
                    ',' if depth2 == 0 => {
                        comma_pos = Some(ci2);
                        break;
                    }
                    _ => {}
                }
            }
            if let Some(cp) = comma_pos {
                let set_expr = after_in[..cp].trim();
                let body = &after_in[cp + 1..];
                let var_name = if let Some(colon) = var_part.find(':') {
                    var_part[..colon].trim()
                } else {
                    var_part
                };
                // Strip parens from var_name: `(x` → `x`, `(x)` → `x`
                let var_name = var_name
                    .trim_start_matches('(')
                    .trim_end_matches(')')
                    .trim();
                let var_name = if var_name.is_empty() || var_name == "_" {
                    "x"
                } else {
                    var_name
                };
                // Find body end: stop at `:=` at depth 0 OR `)` when depth goes negative
                let mut bd = 0i32;
                let mut body_end = body.len();
                for (bi, bch) in body.char_indices() {
                    match bch {
                        '(' | '[' | '{' => bd += 1,
                        ')' | ']' | '}' => {
                            bd -= 1;
                            if bd < 0 {
                                body_end = bi;
                                break;
                            }
                        }
                        ':' if bd == 0
                            && bi + 1 < body.len()
                            && body.as_bytes()[bi + 1] == b'=' =>
                        {
                            body_end = bi;
                            break;
                        }
                        _ => {}
                    }
                }
                let (body_part, tail) = body.split_at(body_end);
                // Nested `∫ x in s, f x + ∫ y in t, g y`: rewrite the body as well.
                let body_part = normalize_integral_in(body_part);
                result.push_str(&format!(
                    "{} {} (fun {} ->{})",
                    op, set_expr, var_name, body_part
                ));
                rest = tail;
                continue;
            }
        }
        // No `in` found or no comma, pass through
        result.push_str(&pat);
        rest = after;
    }
    result.push_str(rest);
    result
}

/// Normalize `..` spread syntax: ` .. ` → ` sorry `.
fn normalize_spread_syntax(src: &str) -> String {
    if !src.contains("..") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        if chars[i] == '.'
            && i + 1 < len
            && chars[i + 1] == '.'
            && (i + 2 >= len || chars[i + 2] != '.')
        {
            // Check if preceded by alphanumeric/paren (range syntax: 0..1)
            let prev_is_expr = i > 0
                && (chars[i - 1].is_alphanumeric()
                    || chars[i - 1] == '_'
                    || chars[i - 1] == '\''
                    || chars[i - 1] == ')');
            if prev_is_expr {
                // Range syntax: keep as-is but replace with RangeCC
                result.push_str(" RangeCC ");
                i += 2;
            } else {
                // Spread syntax: .. → sorry
                result.push_str(" sorry");
                i += 2;
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize semicolons inside parenthesized expressions to spaces, except the `;`
/// ending the value of a `have` term (`(have h : T := v; body)`), which the parser needs.
fn normalize_semicolons_in_parens(src: &str) -> String {
    if !src.contains(';') {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let mut result = String::with_capacity(src.len());
    let mut paren_depth = 0usize;
    // Paren depths of `have` keywords whose `;` has not been seen yet.
    let mut pending_have: Vec<usize> = Vec::new();
    for (i, &ch) in chars.iter().enumerate() {
        if binder_keyword_at(&chars, i) == Some("have") {
            pending_have.push(paren_depth);
        }
        match ch {
            '(' => {
                paren_depth += 1;
                result.push('(');
            }
            ')' => {
                paren_depth = paren_depth.saturating_sub(1);
                pending_have.retain(|&d| d <= paren_depth);
                result.push(')');
            }
            ';' if pending_have.last() == Some(&paren_depth) => {
                pending_have.pop();
                result.push(';');
            }
            ';' if paren_depth > 0 => {
                result.push(' ');
            }
            _ => {
                result.push(ch);
            }
        }
    }
    result
}

/// Normalize `if COND then EXPR1 else EXPR2` → `(ite COND EXPR1 EXPR2)`.
///
/// This prevents `then`/`else` keywords from confusing later normalization passes
/// (e.g., exists quantifier normalization swallowing `then` into a lambda body).
/// Handles nested if-then-else by processing innermost first.
#[allow(dead_code)]
fn normalize_if_then_else(src: &str) -> String {
    if !src.contains(" if ") && !src.contains("(if ") {
        return src.to_string();
    }
    let mut s = src.to_string();
    // Iterate up to a fixed number of passes (for nested if-then-else)
    for _ in 0..10 {
        match normalize_if_then_else_once(&s) {
            Some(new) => s = new,
            None => break,
        }
    }
    s
}

/// Single pass: find the innermost `if ... then ... else ...` and convert it.
/// Returns `None` if no `if-then-else` was found.
#[allow(dead_code)]
fn normalize_if_then_else_once(src: &str) -> Option<String> {
    // Find all `if ` positions at various depths, pick the last one that has a matching then/else
    let bytes = src.as_bytes();
    let len = bytes.len();
    // Scan for `if ` keyword (word boundary checked)
    let mut best_if_pos: Option<usize> = None;
    let mut i = 0;
    while i + 3 <= len {
        if (bytes[i] == b'i' && bytes[i + 1] == b'f' && bytes[i + 2] == b' ')
            || (i + 3 < len && bytes[i] == b'i' && bytes[i + 1] == b'f' && bytes[i + 2] == b'\t')
        {
            // Check word boundary
            let at_boundary = i == 0
                || (!bytes[i - 1].is_ascii_alphanumeric()
                    && bytes[i - 1] != b'_'
                    && bytes[i - 1] != b'\'');
            if at_boundary {
                // Check this if has a matching then/else at proper depth
                if has_matching_then_else(src, i) {
                    best_if_pos = Some(i);
                }
            }
        }
        i += 1;
    }

    let if_pos = best_if_pos?;

    // Now extract: find `then` and `else` at the same bracket depth as the `if`
    let if_depth = bracket_depth_at(src, if_pos);
    let after_if = if_pos + 3; // skip "if "

    // Find matching `then ` at same depth
    let then_pos = find_keyword_at_depth(src, after_if, "then", if_depth)?;
    let after_then = then_pos + 5; // skip "then " (4 + 1 space)

    // Find matching `else ` at same depth
    let else_pos = find_keyword_at_depth(src, after_then, "else", if_depth)?;
    let after_else = else_pos + 5; // skip "else " (4 + 1 space)

    // Extract the condition (between if and then)
    let cond = src[after_if..then_pos].trim();

    // Extract then-branch (between then and else)
    let then_branch = src[after_then..else_pos].trim();

    // Extract else-branch: scan until we hit a closing bracket at depth < if_depth,
    // or a comma at if_depth, or end of string, or `:=`
    let else_end = find_else_end(src, after_else, if_depth);
    let else_branch = src[after_else..else_end].trim();

    let mut result = String::with_capacity(src.len() + 10);
    result.push_str(&src[..if_pos]);
    result.push_str("(ite ");
    result.push_str(&ite_operand(cond));
    result.push(' ');
    result.push_str(&ite_operand(then_branch));
    result.push(' ');
    result.push_str(&ite_operand(else_branch));
    result.push(')');
    result.push_str(&src[else_end..]);
    Some(result)
}

/// Check if the `if` at position `pos` has matching `then` and `else` at proper depth.
#[allow(dead_code)]
fn has_matching_then_else(src: &str, pos: usize) -> bool {
    let depth = bracket_depth_at(src, pos);
    let after_if = pos + 3;
    if let Some(then_pos) = find_keyword_at_depth(src, after_if, "then", depth) {
        let after_then = then_pos + 5;
        find_keyword_at_depth(src, after_then, "else", depth).is_some()
    } else {
        false
    }
}

/// Calculate bracket depth at a given byte position.
#[allow(dead_code)]
fn bracket_depth_at(src: &str, pos: usize) -> usize {
    let mut depth = 0usize;
    for &b in &src.as_bytes()[..pos] {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    depth
}

/// Find keyword (like "then" or "else") at a given bracket depth, starting from `start`.
/// The keyword must be at a word boundary and followed by a space or bracket.
#[allow(dead_code)]
fn find_keyword_at_depth(
    src: &str,
    start: usize,
    keyword: &str,
    target_depth: usize,
) -> Option<usize> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let kw_bytes = keyword.as_bytes();
    let kw_len = kw_bytes.len();
    let mut depth = bracket_depth_at(src, start);
    let mut i = start;
    while i + kw_len <= len {
        match bytes[i] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                if depth <= target_depth {
                    return None; // Went above our level
                }
                depth = depth.saturating_sub(1);
                i += 1;
            }
            _ => {
                if depth == target_depth && bytes[i..].starts_with(kw_bytes) {
                    // Check word boundary before
                    let at_start = i == 0
                        || (!bytes[i - 1].is_ascii_alphanumeric()
                            && bytes[i - 1] != b'_'
                            && bytes[i - 1] != b'\'');
                    // Check word boundary after
                    let at_end = i + kw_len >= len
                        || (!bytes[i + kw_len].is_ascii_alphanumeric()
                            && bytes[i + kw_len] != b'_'
                            && bytes[i + kw_len] != b'\'');
                    if at_start && at_end {
                        return Some(i);
                    }
                }
                i += 1;
            }
        }
    }
    None
}

/// Find the end of the else branch. Scan until we hit:
/// - A closing bracket at depth < starting depth
/// - `:=` at starting depth
/// - End of string
#[allow(dead_code)]
fn find_else_end(src: &str, start: usize, base_depth: usize) -> usize {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut depth = bracket_depth_at(src, start);
    let mut i = start;
    while i < len {
        match bytes[i] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                if depth <= base_depth {
                    return i;
                }
                depth -= 1;
                i += 1;
            }
            b':' if depth == base_depth && i + 1 < len && bytes[i + 1] == b'=' => {
                return i;
            }
            b',' | b';' if depth == base_depth => {
                return i;
            }
            b':' | b'i' if depth == base_depth => {
                match super::normalize_chains::else_branch_end(src, start, i, base_depth) {
                    Some(end) => return end,
                    None => i += 1,
                }
            }
            // An `else` left at this depth belongs to an enclosing `if`
            // (inner `if`s are converted first): `if a then if b then 1 else 0 else 2`.
            b'e' if depth == base_depth
                && src[i..].starts_with("else")
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
                && !bytes
                    .get(i + 4)
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'_') =>
            {
                return i;
            }
            _ => {
                i += 1;
            }
        }
    }
    len
}

/// Insert space before ≥/≤/≠ when immediately preceded by an identifier char (letter, digit, ').
/// Normalize conditional expectation `P⁻[X|mΩ]` → `condExp X mΩ`.
fn normalize_cond_exp(src: &str) -> String {
    let pat = "\u{207B}[";
    if !src.contains(pat) {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(pos) = rest.find(pat) {
        // Check that char before ⁻ is alphanumeric (it's P⁻[...])
        let before = &rest[..pos];
        let last_char = before.chars().last();
        if last_char.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '\'') {
            let after_bracket = &rest[pos + pat.len()..];
            if let Some(close) = after_bracket.find(']') {
                let inner = &after_bracket[..close];
                // Split on | if present
                let parts: Vec<&str> = inner.splitn(2, '|').collect();
                result.push_str(before);
                result.push_str(" condExp");
                for p in &parts {
                    result.push(' ');
                    result.push_str(p.trim());
                }
                rest = &after_bracket[close + 1..];
                continue;
            }
        }
        result.push_str(&rest[..pos + pat.len()]);
        rest = &rest[pos + pat.len()..];
    }
    result.push_str(rest);
    result
}
/// Normalize Jacobi symbol notation: `J(a | b)` → `(JacobiSym a b)`.
fn normalize_jacobi_symbol(src: &str) -> String {
    if !src.contains("J(") {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == 'J'
            && i + 1 < len
            && chars[i + 1] == '('
            && (i == 0 || !chars[i - 1].is_alphanumeric())
        {
            // Find matching ) with depth tracking
            let mut j = i + 2;
            let mut depth = 1;
            while j < len && depth > 0 {
                if chars[j] == '(' {
                    depth += 1;
                } else if chars[j] == ')' {
                    depth -= 1;
                }
                j += 1;
            }
            if depth == 0 {
                let inner: String = chars[i + 2..j - 1].iter().collect();
                // Replace `|` separator with space
                let normalized = inner.replace('|', " ");
                result.push_str("(JacobiSym ");
                result.push_str(normalized.trim());
                result.push(')');
                i = j;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}
/// Strip shift-prime notation: `f⟦a⟧'` → `f` (CategoryTheory shift functor).
fn normalize_shift_prime(src: &str) -> String {
    if !src.contains('\u{27E6}') {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '\u{27E6}' {
            // Look for matching ⟧ with optional trailing '
            let start = i;
            let mut j = i + 1;
            let mut depth = 1;
            while j < len && depth > 0 {
                if chars[j] == '\u{27E6}' {
                    depth += 1;
                } else if chars[j] == '\u{27E7}' {
                    depth -= 1;
                }
                j += 1;
            }
            if depth == 0 {
                // Skip trailing ' if present
                if j < len && chars[j] == '\'' {
                    j += 1;
                }
                // Check if preceded by identifier (like subscript indexing)
                let preceded_by_ident = start > 0
                    && (chars[start - 1].is_alphanumeric()
                        || chars[start - 1] == '_'
                        || chars[start - 1] == '\''
                        || chars[start - 1] == ')');
                if preceded_by_ident {
                    i = j;
                    continue;
                }
            }
            // Not preceded by ident — keep as-is for general ⟦→( replacement
            let chunk: String = chars[start..j].iter().collect();
            result.push_str(&chunk);
            i = j;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
/// Strip combining diacritical marks (U+0300-U+036F).
fn strip_combining_marks(src: &str) -> String {
    src.chars()
        .filter(|&c| !('\u{0300}'..='\u{036F}').contains(&c))
        .collect()
}
/// Strip `⟮...⟯` (math flat parens) — used for intermediate field notation like `K⟮S,n⟯`.
fn normalize_math_flat_parens(src: &str) -> String {
    if !src.contains('\u{27EE}') {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '\u{27EE}' {
            // Skip everything until matching ⟯
            let mut depth = 1;
            i += 1;
            while i < len && depth > 0 {
                if chars[i] == '\u{27EE}' {
                    depth += 1;
                } else if chars[i] == '\u{27EF}' {
                    depth -= 1;
                }
                i += 1;
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize `R<x>` angle bracket adjoin notation → `(Adjoin R x)`.
fn normalize_angle_adjoin(src: &str) -> String {
    if !src.contains('<') {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '<'
            && i > 0
            && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_' || chars[i - 1] == '\'')
        {
            // Check if prev word is an identifier (not an operator)
            // Find matching >
            let mut j = i + 1;
            let mut depth = 1usize;
            let mut found_close = false;
            while j < len && depth > 0 {
                match chars[j] {
                    '<' => depth += 1,
                    '>' => {
                        depth -= 1;
                        if depth == 0 {
                            found_close = true;
                        }
                    }
                    ' ' | '\n' | '\t' if depth == 1 => {
                        // Check for spaces — if multi-word, not adjoin
                        break;
                    }
                    _ => {}
                }
                j += 1;
            }
            if found_close && depth == 0 {
                let inner: String = chars[i + 1..j - 1].iter().collect();
                result.push_str(&format!("_adj_{}", inner.trim()));
                i = j;
            } else {
                result.push(chars[i]);
                i += 1;
            }
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}
fn space_before_comparison_ops(src: &str) -> String {
    let mut result = String::with_capacity(src.len() + 16);
    let mut prev = '\0';
    for ch in src.chars() {
        if (ch == '\u{2265}' || ch == '\u{2264}' || ch == '\u{2260}')
            && (prev.is_alphanumeric() || prev == '_' || prev == '\'')
        {
            result.push(' ');
        }
        result.push(ch);
        prev = ch;
    }
    result
}

/// Normalize the bare tilde relation `~r` → ` TildeRel r ` (`x ~[r] y` is
/// normalize_operands.rs's).
fn normalize_tilde_relation(src: &str) -> String {
    if !src.contains('~') {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        if chars[i] == '~' && i + 1 < len && (chars[i + 1].is_alphabetic() || chars[i + 1] == '_') {
            // ~ident → TildeRel ident (bare tilde relation like ~r)
            let j_start = i + 1;
            let mut j = j_start;
            while j < len && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '\'') {
                j += 1;
            }
            let ident: String = chars[j_start..j].iter().collect();
            result.push_str(&format!(" TildeRel {} ", ident));
            i = j;
        } else {
            result.push(chars[i]);
            i += 1;
        }
    }
    result
}

/// Normalize struct literal bodies: `{ field := val, ... }` to `sorry`.
///
/// Replaces any `{ ... := ... }` struct literal with `sorry`.
/// This handles struct literals both in body position (after `:=`) and in type position.
fn normalize_struct_literal_body(src: &str) -> String {
    if !src.contains(":=") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len());
    let mut i = 0;
    while i < len {
        if chars[i] == '{' {
            // Scan for matching `}` and check for `:=` inside at depth 1
            let mut depth = 1usize;
            let mut j = i + 1;
            let mut has_field_assign = false;
            while j < len && depth > 0 {
                match chars[j] {
                    '{' | '(' | '[' => depth += 1,
                    '}' => {
                        depth -= 1;
                    }
                    ')' | ']' => depth = depth.saturating_sub(1),
                    ':' if j + 1 < len && chars[j + 1] == '=' && depth == 1 => {
                        has_field_assign = true;
                    }
                    _ => {}
                }
                j += 1;
            }
            if depth == 0 && has_field_assign {
                // Check if the previous non-space char is `=` (part of `:= {`)
                let before_trimmed = result.trim_end();
                if before_trimmed.ends_with(":=") {
                    // Remove the `:=` from result and add `:= sorry`
                    let prefix_end = result.rfind(":=").unwrap_or(result.len());
                    result.truncate(prefix_end);
                    result.push_str(":= sorry");
                } else {
                    // Struct literal in type position -- replace with `sorry`
                    result.push_str("sorry");
                }
                i = j;
                continue;
            }
        }
        result.push(chars[i]);
        i += 1;
    }
    result
}

/// Normalize anonymous dot method calls: `(.method args)` to `(fun x_ -> x_method args)`.
///
/// Lean 4's `(.method arg)` means `fun x -> x.method arg`. We normalize to
/// `(fun x_ -> x_method args)` to make it parseable.
fn normalize_anon_dot_method(src: &str) -> String {
    if !src.contains("(.") && !src.contains("( .") {
        return src.to_string();
    }
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut result = String::with_capacity(src.len() + 64);
    let mut i = 0;
    while i < len {
        // Match `(.method` or `( .method` (with optional space)
        let dot_start = if chars[i] == '('
            && i + 2 < len
            && chars[i + 1] == '.'
            && chars[i + 2].is_alphabetic()
        {
            i + 2
        } else if chars[i] == '('
            && i + 3 < len
            && chars[i + 1] == ' '
            && chars[i + 2] == '.'
            && chars[i + 3].is_alphabetic()
        {
            i + 3
        } else {
            result.push(chars[i]);
            i += 1;
            continue;
        };
        {
            // Read the method name
            let mut j = dot_start;
            while j < len && (chars[j].is_alphanumeric() || chars[j] == '_' || chars[j] == '\'') {
                j += 1;
            }
            let method: String = chars[dot_start..j].iter().collect();
            // Read the rest until matching close paren
            let mut depth = 1usize;
            let mut k = j;
            let mut close = None;
            while k < len {
                match chars[k] {
                    '(' | '[' | '{' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            close = Some(k);
                            break;
                        }
                    }
                    ']' | '}' => depth = depth.saturating_sub(1),
                    _ => {}
                }
                k += 1;
            }
            if let Some(cp) = close {
                let args: String = chars[j..cp].iter().collect();
                let args = args.trim();
                if args.is_empty() {
                    result.push_str(&format!("(fun x_ -> x_{method})"));
                } else {
                    result.push_str(&format!("(fun x_ -> x_{method} {args})"));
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

/// Strip orphaned `]` brackets that have no matching `[` at the same bracket depth.
/// These are artifacts from subscript/arrow notation stripping (e.g., `→ₗ[R]` → `LinearMap ]`).
fn strip_orphan_close_brackets(src: &str) -> String {
    if !src.contains(']') {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let mut bracket_depth: i32 = 0;
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        match chars[i] {
            '[' => {
                bracket_depth += 1;
                result.push(chars[i]);
                i += 1;
            }
            ']' => {
                if bracket_depth > 0 {
                    bracket_depth -= 1;
                    result.push(chars[i]);
                } else {
                    // Orphaned `]` — skip it (and collapse trailing spaces)
                    let trimmed_len = result.trim_end().len();
                    let trailing_spaces = result.len() - trimmed_len;
                    if trailing_spaces > 0 {
                        result.truncate(trimmed_len);
                        result.push(' ');
                    }
                }
                i += 1;
            }
            _ => {
                result.push(chars[i]);
                i += 1;
            }
        }
    }
    result
}

/// Strip orphaned `)` that have no matching `(`.
/// Similar to `strip_orphan_close_brackets` but for round parens.
/// Only strips `)` that would make paren depth go negative (no matching open).
fn strip_orphan_close_parens(src: &str) -> String {
    if !src.contains(')') {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let mut paren_depth: i32 = 0;
    let chars: Vec<char> = src.chars().collect();
    let len = chars.len();
    let mut i = 0;
    while i < len {
        match chars[i] {
            '(' => {
                paren_depth += 1;
                result.push(chars[i]);
                i += 1;
            }
            ')' => {
                if paren_depth > 0 {
                    paren_depth -= 1;
                    result.push(chars[i]);
                } else {
                    // Orphaned `)` — skip it (and collapse trailing spaces)
                    let trimmed_len = result.trim_end().len();
                    let trailing_spaces = result.len() - trimmed_len;
                    if trailing_spaces > 0 {
                        result.truncate(trimmed_len);
                        result.push(' ');
                    }
                }
                i += 1;
            }
            _ => {
                result.push(chars[i]);
                i += 1;
            }
        }
    }
    result
}

/// Strip ` <- ` (monadic bind arrow) and `do` blocks from the type portion of declarations.
/// These are artifacts from `← ` conversion that survived proof replacement.
fn strip_bind_arrow_in_type(src: &str) -> String {
    // Only modify the type portion (before `:= sorry`)
    if let Some(assign_pos) = src.find(":= sorry") {
        let type_part = &src[..assign_pos];
        let mut fixed = type_part.to_string();
        let mut changed = false;
        if fixed.contains(" <- ") {
            fixed = fixed.replace(" <- ", " ");
            changed = true;
        }
        // Also strip `= do ` followed by a block — replace with `= sorry`
        if fixed.contains("= do ") {
            if let Some(do_pos) = fixed.find("= do ") {
                fixed = fixed[..do_pos].to_string();
                changed = true;
            }
        }
        if changed {
            return format!("{} := sorry", fixed.trim_end());
        }
    }
    src.to_string()
}

/// Strip remaining `partial_d EXPR` artifacts from the normalized output.
/// After ae-quantifier normalization, any leftover `partial_d` tokens are artifacts
/// from `∂` (partial derivative) in non-quantifier contexts (e.g., integral notation).
/// We strip ` partial_d EXPR` where EXPR is either:
/// - A parenthesized expression `(...)` (balanced parens)
/// - A bare identifier (sequence of alphanumeric/underscore/dot/prime chars)
fn strip_remaining_partial_d(src: &str) -> String {
    if !src.contains(" partial_d ") {
        return src.to_string();
    }
    let mut result = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(pos) = rest.find(" partial_d ") {
        result.push_str(&rest[..pos]);
        let after = &rest[pos + 11..]; // skip " partial_d "
        let after_trimmed = after.trim_start();
        let skipped_ws = after.len() - after_trimmed.len();
        if after_trimmed.starts_with('(') {
            // Skip balanced parenthesized expression
            let mut depth = 0usize;
            let mut end = 0;
            for (ci, ch) in after_trimmed.char_indices() {
                match ch {
                    '(' | '[' | '{' => depth += 1,
                    ')' | ']' | '}' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            end = ci + ch.len_utf8();
                            break;
                        }
                    }
                    _ => {}
                }
            }
            if end > 0 {
                rest = &after_trimmed[end..];
            } else {
                // Unbalanced — just skip the word
                result.push(' ');
                rest = after;
            }
        } else {
            // Skip bare identifier: alphanumeric, underscore, dot, prime, Unicode letters
            let end = after_trimmed
                .char_indices()
                .find(|(_, c)| !c.is_alphanumeric() && *c != '_' && *c != '.' && *c != '\'')
                .map(|(i, _)| i)
                .unwrap_or(after_trimmed.len());
            if end > 0 {
                rest = &after_trimmed[end..];
            } else {
                result.push(' ');
                rest = &after[skipped_ws..];
            }
        }
    }
    result.push_str(rest);
    result
}

/// Normalize `PSigma BINDER, BODY` into `PSigma (fun BINDER -> BODY)`.
/// Only handles `PSigma` (from `Sigma'` normalization), not bare `Sigma`.
fn normalize_psigma_binder(src: &str) -> String {
    let mut result = String::with_capacity(src.len() + 64);
    let mut rest = src;
    let keyword = "PSigma";
    let keyword_len = keyword.len();
    while let Some(pos) = rest.find("PSigma ") {
        // Check word boundary before keyword
        if pos > 0 {
            let prev = rest.as_bytes()[pos - 1];
            if prev.is_ascii_alphanumeric() || prev == b'_' || prev == b'\'' {
                result.push_str(&rest[..pos + keyword_len]);
                rest = &rest[pos + keyword_len..];
                continue;
            }
        }
        result.push_str(&rest[..pos]);
        let after_keyword_raw = &rest[pos + keyword_len + 1..]; // skip keyword + space
        let after_keyword = after_keyword_raw.trim_start();
        let chars: Vec<char> = after_keyword.chars().collect();
        let clen = chars.len();
        if clen == 0 {
            result.push_str(keyword);
            rest = "";
            break;
        }
        // Case 1: Parenthesized binder — `PSigma (x : T), body`
        if chars[0] == '(' || chars[0] == '{' {
            let mut depth = 0i32;
            let mut ci = 0;
            let mut has_colon = false;
            while ci < clen {
                match chars[ci] {
                    '(' | '{' | '[' => {
                        depth += 1;
                        ci += 1;
                    }
                    ')' | '}' | ']' => {
                        depth -= 1;
                        ci += 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    ':' if depth == 1 && ci + 1 < clen && chars[ci + 1] != '=' => {
                        has_colon = true;
                        ci += 1;
                    }
                    _ => {
                        ci += 1;
                    }
                }
            }
            let binder_end = ci;
            let mut after_binder = binder_end;
            while after_binder < clen && chars[after_binder] == ' ' {
                after_binder += 1;
            }
            if has_colon && after_binder < clen && chars[after_binder] == ',' {
                after_binder += 1;
                while after_binder < clen && chars[after_binder] == ' ' {
                    after_binder += 1;
                }
                let binder: String = chars[..binder_end].iter().collect();
                result.push_str(keyword);
                result.push_str(" (fun ");
                result.push_str(&binder);
                result.push_str(" -> ");
                // The body continues — process rest for nested PSigma/Sigma
                let body_byte_offset: usize =
                    chars[..after_binder].iter().map(|c| c.len_utf8()).sum();
                let body = &after_keyword[body_byte_offset..];
                let normalized_body = normalize_psigma_binder(body);
                result.push_str(&normalized_body);
                result.push(')');
                rest = "";
                break;
            }
            result.push_str(keyword);
            result.push(' ');
            rest = after_keyword;
            continue;
        }
        // Case 2: Bare binder — `PSigma x : T, body`
        let mut ci = 0;
        while ci < clen && (chars[ci].is_alphanumeric() || chars[ci] == '_' || chars[ci] == '\'') {
            ci += 1;
        }
        let ident_end = ci;
        if ident_end == 0 {
            result.push_str(keyword);
            result.push(' ');
            rest = after_keyword;
            continue;
        }
        let mut ci2 = ci;
        while ci2 < clen && chars[ci2] == ' ' {
            ci2 += 1;
        }
        if ci2 >= clen || chars[ci2] != ':' || (ci2 + 1 < clen && chars[ci2 + 1] == '=') {
            result.push_str(keyword);
            result.push(' ');
            rest = after_keyword;
            continue;
        }
        ci2 += 1;
        while ci2 < clen && chars[ci2] == ' ' {
            ci2 += 1;
        }
        let type_start = ci2;
        let mut depth = 0i32;
        while ci2 < clen {
            match chars[ci2] {
                '(' | '{' | '[' => {
                    depth += 1;
                    ci2 += 1;
                }
                ')' | '}' | ']' => {
                    if depth == 0 {
                        break;
                    }
                    depth -= 1;
                    ci2 += 1;
                }
                ',' if depth == 0 => break,
                _ => {
                    ci2 += 1;
                }
            }
        }
        if ci2 >= clen || chars[ci2] != ',' {
            result.push_str(keyword);
            result.push(' ');
            rest = after_keyword;
            continue;
        }
        let type_str: String = chars[type_start..ci2].iter().collect();
        ci2 += 1;
        while ci2 < clen && chars[ci2] == ' ' {
            ci2 += 1;
        }
        let ident: String = chars[..ident_end].iter().collect();
        let body_byte_offset: usize = chars[..ci2].iter().map(|c| c.len_utf8()).sum();
        let body = &after_keyword[body_byte_offset..];
        let normalized_body = normalize_psigma_binder(body);
        result.push_str(keyword);
        result.push_str(" (fun (");
        result.push_str(&ident);
        result.push_str(" : ");
        result.push_str(type_str.trim_end());
        result.push_str(") -> ");
        result.push_str(&normalized_body);
        result.push(')');
        rest = "";
        break;
    }
    result.push_str(rest);
    result
}
