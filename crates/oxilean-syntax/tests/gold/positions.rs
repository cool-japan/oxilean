//! **The positions of the engine's trees** (the W9 gatekeeper's fix GK-8). Gold's trees are
//! printed without positions (`canon`), so the engine pass's outcome `identical` says nothing
//! about the `SourceInfo` of the leaves. This module reads every leaf's information back
//! against the source text the command was parsed from and against gold's range of the command
//! (`_FORMAT.txt`: `range` = `[start, end)`, UTF-8 byte offsets, start = first token, end = end
//! of the last token, trailing whitespace excluded).
//!
//! The rules, each a reading of Lean's token functions (`Lean/Parser/Basic.lean`; the port's
//! [`oxilean_syntax::token`]), checked on the first alternative of every choice node (the order
//! of `Syntax.topDown` with `firstChoiceOnly`) and on the leaves with original information:
//!
//! * `text`: the source between `pos` and `endPos` is the leaf's text (the atom's `val`, the
//!   identifier's `rawVal`): every token function builds its leaf from the source it read
//!   (`mkAtom`/`mkIdResult` take `input.extract startPos stopPos`).
//! * `leading`: the leading substring is empty and sits at `pos` (the token functions make it
//!   with `input.toSubstring startPos startPos`; Lean infers the leading whitespace only after
//!   parsing).
//! * `trailing start`: the trailing substring starts at `endPos` (`whitespace` runs from the
//!   end of the token).
//! * `contiguous`: the trailing substring of a leaf ends where the next leaf starts (the next
//!   token function starts where `whitespace` stopped; `hygieneInfoFn` takes over the trailing
//!   of the token before it). Commands with a parse message are not checked by this rule (the
//!   recovery skips input that belongs to no leaf). **One exception, by a rule on the data**
//!   ([`exceptions::TRAILING_TAKEN`]): a leaf whose trailing is empty at its `endPos` while
//!   the next leaf starts exactly where Lean's `whitespace` from that `endPos` stops. This is
//!   `hygieneInfoFn` (`Lean/Parser/Basic.lean`) run in an alternative that was dropped
//!   afterwards: it replaces the token below it on the stack by a copy with an empty trailing,
//!   and the backtracking (`ParserState.restore`) truncates the stack to its old size, so the
//!   token keeps the empty trailing and the whitespace belongs to no leaf. Real Lean does the
//!   same (the engine oracle `hyg-discarded`; and a probe of `leading_parser (ppSpace >>
//!   binderIdent) <|> withResetCache hygieneInfo` under `$n:…`, the shape of Mathlib's
//!   `optBinderIdent`: the token before `$` keeps an empty trailing). Counted and pinned.
//! * `last trailing`: the trailing substring of the last leaf ends where the parse ended (the
//!   start of gold's next command, compared by the pass's own end check). Not for commands with
//!   a parse message.
//! * `range`: the first leaf's `pos` is gold's `range[0]` and the last leaf's `endPos` gold's
//!   `range[1]` (`Syntax.getPos?`, `Syntax.getTailPos?`). Not for commands with a parse
//!   message (gold's range of such a command is the range Lean's recovery assigns).
//!
//! **A second exception, by a rule on the data** ([`exceptions::SCRIPT_MAPPED`], decision N3.3
//! of the W10 native design; the merge of the family `script`): an **atom** under a node of a
//! scriptParser kind whose source text, mapped character by character through that
//! application's `toNormal` (other characters, spaces among them, kept), is its `val`. Lean's
//! `alignSyntax` keeps the atom's un-superscripted value while its positions are those of the
//! special characters (`Mathlib/Util/Superscript.lean:168-171`: "We have to preserve the
//! unsubscripted `val` even though it breaks `Syntax.reprint`"). The kinds and their mappings
//! are read from the grammar data ([`script_kinds`]): every `def` record whose body applies a
//! registry native with a `Mapping` parameter and a `kind` parameter (`Mathlib.Tactic.superscript`
//! and `Mathlib.Tactic.subscript`: `scriptParser .superscript … `Mathlib.Tactic.superscript`).
//! The nearest enclosing node of such a kind decides the mapping. Counted once per atom, and
//! pinned to the count written from gold before the pass. Any other `text` violation under a
//! script node (an identifier, an atom whose mapped source is not its `val`) stays a violation.
//!
//! A command breaking any rule is counted once per rule it breaks and its first violation is
//! written to `<name>-engine-positions.tsv`; the number of commands with a violation is an
//! expectation of the gate (0).

use oxilean_syntax::syntax::{SourceInfo, Syntax};

/// The rules (the names of the counts).
pub mod rules {
    /// The source between `pos` and `endPos` is not the leaf's text.
    pub const TEXT: &str = "text";
    /// The leading substring is not empty at `pos`.
    pub const LEADING: &str = "leading";
    /// The trailing substring does not start at `endPos`.
    pub const TRAILING_START: &str = "trailing start";
    /// The trailing substring does not end where the next leaf starts.
    pub const CONTIGUOUS: &str = "contiguous";
    /// The last trailing substring does not end where the parse ended.
    pub const LAST_TRAILING: &str = "last trailing";
    /// The first `pos` / last `endPos` is not gold's range.
    pub const RANGE: &str = "range";
}

/// The exception classes (the names of the counts).
pub mod exceptions {
    /// An empty trailing at `endPos`, the next leaf where `whitespace` from `endPos` stops.
    pub const TRAILING_TAKEN: &str = "trailing taken by a dropped hygieneInfo";
    /// An atom under a scriptParser node whose mapped source text is its value (counted per
    /// atom, not per command).
    pub const SCRIPT_MAPPED: &str = "atom of a superscript or subscript (SCRIPT_MAPPED)";
}

/// The scriptParser kinds of the grammar data with their `toNormal` pairs (special, normal),
/// by the kind's `Name.toString`.
pub type ScriptKinds = std::collections::HashMap<String, Vec<[char; 2]>>;

/// The scriptParser kinds of the dump at `grammar_root` (`core.jsonl`, `mathlib.jsonl` and the
/// `mapping` records of `<env>.mappings.jsonl`): every `def` record whose body is an `opaque`
/// application of a registry native whose parameters include a `Mapping` one and a `Name` one
/// called `kind`; the record's arguments at those places name the mapping and the kind.
pub fn script_kinds(grammar_root: &std::path::Path) -> ScriptKinds {
    use oxilean_syntax::grammar::{MappingRecord, ParamKind};
    use oxilean_syntax::native::registry;
    let read = |file: &str| -> String {
        let path = grammar_root.join(file);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    };
    let mut mappings = std::collections::HashMap::new();
    for env in ["core", "mathlib"] {
        for line in read(&format!("{env}.mappings.jsonl")).lines() {
            if line.trim().is_empty() {
                continue;
            }
            let m: MappingRecord =
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{env}.mappings.jsonl: {e}"));
            mappings.insert(m.name.to_string(), m.to_normal);
        }
    }
    let mut out = ScriptKinds::new();
    for env in ["core", "mathlib"] {
        for line in read(&format!("{env}.jsonl")).lines() {
            if !line.contains("\"opaque\"") || !line.contains("\"def\"") {
                continue;
            }
            let Ok(rec) = serde_json::from_str::<serde_json::Value>(line) else {
                continue;
            };
            if rec["type"] != "def" || rec["body"]["t"] != "opaque" {
                continue;
            }
            let Some(native) = rec["body"]["name"].as_str().and_then(registry::native_def) else {
                continue;
            };
            let params = native.spec.params;
            let mapping_at = params.iter().position(|p| p.kind == ParamKind::Mapping);
            let kind_at = params
                .iter()
                .position(|p| p.kind == ParamKind::Name && p.name == "kind");
            let (Some(mi), Some(ki)) = (mapping_at, kind_at) else {
                continue;
            };
            let args = &rec["body"]["args"];
            if args[mi]["t"] != "mapping" || args[ki]["t"] != "name" {
                continue;
            }
            let (Some(m), Some(kind)) = (args[mi]["name"].as_str(), args[ki]["v"].as_str()) else {
                continue;
            };
            let pairs = mappings
                .get(m)
                .unwrap_or_else(|| panic!("{kind}: no mapping record {m}"));
            out.insert(kind.to_owned(), pairs.clone());
        }
    }
    out
}

/// One leaf with original information: text, leading, pos, trailing, end; for an atom under a
/// scriptParser node, the `toNormal` pairs of the nearest one.
struct Leaf<'a> {
    text: &'a str,
    script: Option<&'a [[char; 2]]>,
    leading: (usize, usize),
    pos: usize,
    trailing: (usize, usize),
    end: usize,
}

/// The leaves in the order of `Syntax.topDown` with `firstChoiceOnly` (as
/// [`Syntax::top_down`]), each atom with the mapping of its nearest scriptParser ancestor.
fn leaves<'a>(stx: &'a Syntax, script_kinds: &'a ScriptKinds) -> Vec<Leaf<'a>> {
    let mut out = Vec::new();
    let mut stack: Vec<(&'a Syntax, Option<&'a [[char; 2]]>)> = vec![(stx, None)];
    while let Some((node, script)) = stack.pop() {
        let (info, text, script) = match node {
            Syntax::Atom(atom) => (atom.info, &*atom.val, script),
            Syntax::Ident(ident) => (ident.info, &*ident.raw_val, None),
            Syntax::Node(n) => {
                let inner = script_kinds
                    .get(&n.kind.to_string())
                    .map(Vec::as_slice)
                    .or(script);
                if n.kind == *oxilean_syntax::syntax::kinds::choice() {
                    static MISSING: Syntax = Syntax::Missing;
                    // Lean visits `args[0]!`, `missing` for a choice node without children.
                    stack.push((n.args.first().unwrap_or(&MISSING), inner));
                } else {
                    stack.extend(n.args.iter().rev().map(|a| (a, inner)));
                }
                continue;
            }
            Syntax::Missing => continue,
        };
        if let SourceInfo::Original {
            leading,
            pos,
            trailing,
            end_pos,
        } = info
        {
            out.push(Leaf {
                text,
                script,
                leading: (leading.start.byte_idx(), leading.stop.byte_idx()),
                pos: pos.byte_idx(),
                trailing: (trailing.start.byte_idx(), trailing.stop.byte_idx()),
                end: end_pos.byte_idx(),
            });
        }
    }
    out
}

/// Rules broken or exception classes met, each with its first occurrence.
pub type Found = Vec<(&'static str, String)>;

/// The rules a command's tree breaks, each with its first violation (in rule order); the
/// scriptParser kinds are `script_kinds` ([`script_kinds`]). `source`
/// is the text the command was parsed from, `range` gold's range, `parse_end` the position
/// after the parse, `has_messages` whether the parse reported a message, `after_whitespace`
/// the position where Lean's `whitespace` from a position stops. The second list names the
/// exception classes the command falls under, each with its first occurrence.
pub fn violations(
    stx: &Syntax,
    source: &str,
    range: [usize; 2],
    parse_end: usize,
    has_messages: bool,
    after_whitespace: &dyn Fn(usize) -> usize,
    script_kinds: &ScriptKinds,
) -> (Found, Found) {
    let mut excepted: Found = Vec::new();
    let leaves = leaves(stx, script_kinds);
    let mut found: Vec<(&'static str, String)> = Vec::new();
    let mut note = |rule: &'static str, what: String| {
        if !found.iter().any(|(r, _)| *r == rule) {
            found.push((rule, what));
        }
    };
    for (k, leaf) in leaves.iter().enumerate() {
        let in_source = source.get(leaf.pos..leaf.end);
        let mapped = |text: &str, pairs: &[[char; 2]]| -> String {
            text.chars()
                .map(|c| {
                    pairs
                        .binary_search_by(|[sp, _]| sp.cmp(&c))
                        .ok()
                        .and_then(|i| pairs.get(i))
                        .map_or(c, |[_, nm]| *nm)
                })
                .collect()
        };
        if in_source != Some(leaf.text)
            && leaf
                .script
                .is_some_and(|pairs| in_source.is_some_and(|text| mapped(text, pairs) == leaf.text))
        {
            excepted.push((
                exceptions::SCRIPT_MAPPED,
                format!(
                    "leaf {k} at {}..{}: {:?} in the source, {:?} in the tree",
                    leaf.pos, leaf.end, in_source, leaf.text
                ),
            ));
        } else if in_source != Some(leaf.text) {
            note(
                rules::TEXT,
                format!(
                    "leaf {k} at {}..{}: {:?} in the source, {:?} in the tree",
                    leaf.pos, leaf.end, in_source, leaf.text
                ),
            );
        }
        if leaf.leading != (leaf.pos, leaf.pos) {
            note(
                rules::LEADING,
                format!(
                    "leaf {k} {:?} at {}: leading {}..{}",
                    leaf.text, leaf.pos, leaf.leading.0, leaf.leading.1
                ),
            );
        }
        if leaf.trailing.0 != leaf.end {
            note(
                rules::TRAILING_START,
                format!(
                    "leaf {k} {:?} ends at {}: trailing {}..{}",
                    leaf.text, leaf.end, leaf.trailing.0, leaf.trailing.1
                ),
            );
        }
        if has_messages {
            continue;
        }
        match leaves.get(k + 1) {
            Some(next)
                if next.pos != leaf.trailing.1
                    && leaf.trailing == (leaf.end, leaf.end)
                    && next.pos > leaf.end
                    && after_whitespace(leaf.end) == next.pos
                    && !excepted
                        .iter()
                        .any(|(r, _)| *r == exceptions::TRAILING_TAKEN) =>
            {
                excepted.push((
                    exceptions::TRAILING_TAKEN,
                    format!(
                        "leaf {k} {:?} ends at {} with an empty trailing, leaf {} {:?} at {}",
                        leaf.text,
                        leaf.end,
                        k + 1,
                        next.text,
                        next.pos
                    ),
                ));
            }
            Some(next)
                if next.pos != leaf.trailing.1
                    && leaf.trailing == (leaf.end, leaf.end)
                    && next.pos > leaf.end
                    && after_whitespace(leaf.end) == next.pos => {}
            Some(next) if next.pos != leaf.trailing.1 => note(
                rules::CONTIGUOUS,
                format!(
                    "leaf {k} {:?}: trailing ends at {}, leaf {} {:?} starts at {}",
                    leaf.text,
                    leaf.trailing.1,
                    k + 1,
                    next.text,
                    next.pos
                ),
            ),
            None if leaf.trailing.1 != parse_end => note(
                rules::LAST_TRAILING,
                format!(
                    "last leaf {k} {:?}: trailing ends at {}, the parse at {parse_end}",
                    leaf.text, leaf.trailing.1
                ),
            ),
            _ => {}
        }
    }
    if !has_messages {
        let first = leaves.first().map(|l| l.pos);
        let last = leaves.last().map(|l| l.end);
        if first != Some(range[0]) || last != Some(range[1]) {
            note(
                rules::RANGE,
                format!(
                    "first pos {first:?}, last end {last:?}; gold {}..{}",
                    range[0], range[1]
                ),
            );
        }
    }
    (found, excepted)
}
