//! The inline diff of Lean's hint suggestions (`Lean/Meta/Hint.lean`: `readableDiff` with the
//! granularity `.auto`, `mkDiffString`; `Lean/Util/Diff.lean`: `diff`, the histogram `lcs`): the
//! text a hint shows for replacing what the user wrote (`nope`) by a suggestion (`left`), deleted
//! characters followed by U+0335, inserted ones by U+0332 (`n̵o̵p̵e̵l̲e̲f̲t̲`).
//!
//! One stated difference: where two elements of the histogram have the same smallest count,
//! Lean takes the first in the iteration order of its `HashMap` (an order of hashes); OxiLean
//! takes the first in the left sequence. The edit script is minimal either way; only the choice
//! between equally short scripts may differ.

/// An action of an edit script (`Lean.Diff.Action`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Insert,
    Delete,
    Skip,
}

/// Lean's `Diff.lcs`: a longest common subsequence, by the histogram method.
fn lcs<T: Clone + PartialEq>(left: &[T], right: &[T]) -> Vec<T> {
    let mut pre = 0;
    while pre < left.len() && pre < right.len() && left[pre] == right[pre] {
        pre += 1;
    }
    let (l, r) = (&left[pre..], &right[pre..]);
    let mut suf = 0;
    while suf < l.len() && suf < r.len() && l[l.len() - suf - 1] == r[r.len() - suf - 1] {
        suf += 1;
    }
    let (l, r) = (&l[..l.len() - suf], &r[..r.len() - suf]);
    let prefix = &left[..pre];
    let suffix = &left[left.len() - suf..];
    // The histogram: per distinct element of the left side, its counts and its last indices.
    let mut entries: Vec<(T, usize, usize, usize, Option<usize>)> = Vec::new();
    for (i, x) in l.iter().enumerate() {
        match entries.iter_mut().find(|e| &e.0 == x) {
            Some(e) => {
                e.1 += 1;
                e.2 = i;
            }
            None => entries.push((x.clone(), 1, i, 0, None)),
        }
    }
    for (j, x) in r.iter().enumerate() {
        if let Some(e) = entries.iter_mut().find(|e| &e.0 == x) {
            // Lean's `addRight` on an entry the left side made counts `leftCount + 1`.
            e.3 = e.1 + 1;
            e.4 = Some(j);
        }
    }
    let mut best: Option<(usize, T, usize, usize)> = None;
    for (k, lc, li, rc, ri) in &entries {
        if let Some(ri) = ri {
            let count = lc + rc;
            if best.as_ref().is_none_or(|b| count < b.0) {
                best = Some((count, k.clone(), *li, *ri));
            }
        }
    }
    let mut out: Vec<T> = prefix.to_vec();
    if let Some((_, v, li, ri)) = best {
        out.extend(lcs(&l[..li], &r[..ri]));
        out.push(v);
        out.extend(lcs(&l[li + 1..], &r[ri + 1..]));
    }
    out.extend_from_slice(suffix);
    out
}

/// Lean's `Diff.diff`: the edit script from `original` to `edited`.
fn diff<T: Clone + PartialEq>(original: &[T], edited: &[T]) -> Vec<(Action, T)> {
    if original.is_empty() {
        return edited.iter().map(|x| (Action::Insert, x.clone())).collect();
    }
    if edited.is_empty() {
        return original
            .iter()
            .map(|x| (Action::Delete, x.clone()))
            .collect();
    }
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    for d in lcs(original, edited) {
        while i < original.len() && original[i] != d {
            out.push((Action::Delete, original[i].clone()));
            i += 1;
        }
        while j < edited.len() && edited[j] != d {
            out.push((Action::Insert, edited[j].clone()));
            j += 1;
        }
        out.push((Action::Skip, d));
        i += 1;
        j += 1;
    }
    out.extend(
        original[i.min(original.len())..]
            .iter()
            .map(|x| (Action::Delete, x.clone())),
    );
    out.extend(
        edited[j.min(edited.len())..]
            .iter()
            .map(|x| (Action::Insert, x.clone())),
    );
    out
}

/// Lean's `joinEdits`: consecutive actions of the same kind joined.
fn join_edits(ds: Vec<(Action, String)>) -> Vec<(Action, String)> {
    let mut out: Vec<(Action, String)> = Vec::new();
    for (act, s) in ds {
        match out.last_mut() {
            Some((last, text)) if *last == act => text.push_str(&s),
            _ => out.push((act, s)),
        }
    }
    out
}

fn char_diff(a: &str, b: &str) -> Vec<(Action, String)> {
    let x: Vec<char> = a.chars().collect();
    let y: Vec<char> = b.chars().collect();
    join_edits(
        diff(&x, &y)
            .into_iter()
            .map(|(act, c)| (act, c.to_string()))
            .collect(),
    )
}

/// Lean's `splitWords`: the words of `s` and the runs of whitespace between them.
fn split_words(s: &str) -> (Vec<String>, Vec<String>) {
    let mut words = Vec::new();
    let mut spaces = Vec::new();
    let mut word = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_whitespace() {
            let mut ws = c.to_string();
            while let Some(&n) = chars.peek() {
                if !n.is_whitespace() {
                    break;
                }
                ws.push(n);
                chars.next();
            }
            words.push(std::mem::take(&mut word));
            spaces.push(ws);
        } else {
            word.push(c);
        }
    }
    words.push(word);
    (words, spaces)
}

fn whitespace_diff(old: &str, new: &str) -> Vec<(Action, String)> {
    if !old.contains('\n') {
        char_diff(old, new)
    } else {
        vec![(Action::Skip, new.to_string())]
    }
}

/// Lean's `wordDiff` (see the note on whitespace in `Lean/Meta/Hint.lean`).
fn word_diff(s: &str, t: &str) -> Vec<(Action, String)> {
    let (words, wss) = split_words(s);
    let (words2, wss2) = split_words(t);
    let d = diff(&words, &words2);
    let mut with_ws: Vec<(Action, String)> = Vec::new();
    let (mut wi, mut wj) = (0usize, 0usize);
    let mut in_subst = false;
    let get = |v: &Vec<String>, i: usize| v.get(i).cloned().unwrap_or_default();
    for (k, (a1, s1)) in d.iter().enumerate() {
        with_ws.push((*a1, s1.clone()));
        let Some((a2, _)) = d.get(k + 1) else {
            continue;
        };
        match (a1, a2) {
            (Action::Skip, Action::Delete) => {
                let ws = get(&wss, wi);
                match wss2.get(wj) {
                    Some(ws2) => with_ws.extend(whitespace_diff(&ws, ws2)),
                    None => with_ws.push((Action::Delete, ws)),
                }
                wi += 1;
                wj += 1;
            }
            (Action::Skip, Action::Skip) | (Action::Skip, Action::Insert) => {
                let ws2 = get(&wss2, wj);
                match wss.get(wi) {
                    Some(ws) => with_ws.extend(whitespace_diff(ws, &ws2)),
                    None => with_ws.push((Action::Insert, ws2)),
                }
                wi += 1;
                wj += 1;
            }
            (Action::Insert, Action::Insert) => {
                with_ws.push((Action::Insert, get(&wss2, wj)));
                wj += 1;
            }
            (Action::Insert, Action::Skip) => {
                let ws2 = get(&wss2, wj);
                if in_subst {
                    with_ws.extend(whitespace_diff(&get(&wss, wi), &ws2));
                } else {
                    with_ws.push((Action::Insert, ws2));
                }
                wj += 1;
                if in_subst {
                    wi += 1;
                }
                in_subst = false;
            }
            (Action::Delete, Action::Delete) => {
                with_ws.push((Action::Delete, get(&wss, wi)));
                wi += 1;
            }
            (Action::Delete, Action::Skip) => {
                let ws = get(&wss, wi);
                if !(in_subst || ws.contains('\n')) {
                    with_ws.push((Action::Delete, ws));
                    wi += 1;
                }
                if in_subst {
                    wj += 1;
                }
                in_subst = false;
            }
            (Action::Insert, Action::Delete) | (Action::Delete, Action::Insert) => {
                in_subst = true;
            }
        }
    }
    join_edits(with_ws)
}

/// Lean's `readableDiff s s' .auto`.
pub(crate) fn readable_diff(s: &str, t: &str) -> Vec<(Action, String)> {
    let (n, m) = (s.chars().count(), t.chars().count());
    let min_length = n.min(m);
    let max_char = min_length / 5;
    let max_word = min_length / 2 + n.max(m) / 2;
    let x: Vec<char> = s.chars().collect();
    let y: Vec<char> = t.chars().collect();
    let raw = diff(&x, &y);
    let edits = raw.iter().filter(|(a, _)| *a != Action::Skip).count();
    let joined = join_edits(raw.into_iter().map(|(a, c)| (a, c.to_string())).collect());
    if joined.len() <= 3 || edits <= max_char {
        joined
    } else if edits <= max_word {
        word_diff(s, t)
    } else {
        vec![
            (Action::Delete, s.to_string()),
            (Action::Insert, t.to_string()),
        ]
    }
}

/// Lean's `mkDiffString`.
pub(crate) fn diff_string(ds: &[(Action, String)]) -> String {
    let mut out = String::new();
    for (act, s) in ds {
        for c in s.chars() {
            out.push(c);
            match act {
                Action::Insert => out.push('\u{0332}'),
                Action::Delete => out.push('\u{0335}'),
                Action::Skip => {}
            }
        }
    }
    out
}

/// The diff a hint shows for replacing `written` by `suggestion`.
pub(crate) fn suggestion_diff(written: &str, suggestion: &str) -> String {
    diff_string(&readable_diff(written, suggestion))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hints_of_case_tags_as_lean_shows_them() {
        // Recorded with Lean 4.37 (tests/fixtures/steps/r3e_tactic_sites.lean).
        assert_eq!(suggestion_diff("nope", "left"), "n̵o̵p̵e̵l̲e̲f̲t̲");
        assert_eq!(suggestion_diff("nope", "right"), "n̵o̵p̵e̵r̲i̲g̲h̲t̲");
    }

    #[test]
    fn small_edits_are_shown_by_character() {
        assert_eq!(suggestion_diff("inl", "inr"), "inl̵r̲");
        assert_eq!(suggestion_diff("succ", "succ"), "succ");
    }

    #[test]
    fn the_edit_script_is_minimal() {
        let d = diff(&['a', 'b', 'c'], &['a', 'c']);
        assert_eq!(
            d,
            vec![
                (Action::Skip, 'a'),
                (Action::Delete, 'b'),
                (Action::Skip, 'c')
            ]
        );
    }
}
