//! **Gold's state before each command** (the comparison side of the context gates, L1 a and
//! b; split out of [`super::gates`]).

use super::context::FileRecords;
use super::reader::SetCache;
use super::report::Counts;
use super::table::Gate;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::EnvRef;
use std::collections::BTreeSet;

/// Gold's state before each command (comparison side): the token set (`_tokensets` with
/// `tok_add` / `tok_del`), every category's kinds (`_allkindsets` with `akind_*`, `cat_*`), the
/// `term` kinds (`_kindsets` with `kind_*`), as `tests/gold_state.rs` keeps them; compared
/// with the snapshot the parser receives (L1 a, b).
pub struct GoldSide {
    tokens: BTreeSet<String>,
    all: BTreeSet<String>,
    term: BTreeSet<String>,
    changed: bool,
    previous: Option<(EnvRef, bool, bool)>,
}

impl GoldSide {
    /// Gold's state after the header.
    pub fn new(records: &FileRecords, sets: &mut SetCache) -> GoldSide {
        let h = &records.header;
        let set = |sets: &mut SetCache, dir: &'static str, hash: &str| -> BTreeSet<String> {
            sets.get(dir, hash).iter().cloned().collect()
        };
        GoldSide {
            tokens: set(sets, "_tokensets", &h.tokenset),
            all: set(sets, "_allkindsets", &h.allkindset),
            term: set(sets, "_kindsets", &h.kindset),
            changed: true,
            previous: None,
        }
    }

    /// Applies record `pre`'s deltas.
    pub fn step(&mut self, pre: &super::reader::PreCommand) {
        for t in &pre.tok_del {
            self.changed |= self.tokens.remove(t);
        }
        for t in &pre.tok_add {
            self.changed |= self.tokens.insert(t.clone());
        }
        for e in &pre.akind_del {
            self.changed |= self.all.remove(e);
        }
        for e in &pre.akind_add {
            self.changed |= self.all.insert(e.clone());
        }
        for e in &pre.kind_del {
            self.changed |= self.term.remove(e);
        }
        for e in &pre.kind_add {
            self.changed |= self.term.insert(e.clone());
        }
        // A category removed or added changes which entries are filed where.
        self.changed |= !pre.cat_add.is_empty() || !pre.cat_del.is_empty();
    }

    /// Compares the snapshot `env` with gold's state. When neither side changed since the
    /// command before (gold: no delta; the snapshot: the same token table and the same category
    /// tables, compared by identity while the previous snapshot is held), the result of the
    /// command before stands; otherwise both are compared in full.
    pub fn compare(&mut self, env: &EnvRef, n: &mut Counts, gate: &mut Gate, key: &str, k: usize) {
        let table = env.token_table();
        n.token_table_sizes += table.len() as u64;
        if table.is_empty() {
            n.empty_token_tables += 1;
        }
        let same_env = self.previous.as_ref().is_some_and(|(prev, _, _)| {
            prev.token_table().ptr_eq(&table) && {
                let names = env.category_names();
                names == prev.category_names()
                    && names
                        .iter()
                        .all(|c| match (prev.category(c), env.category(c)) {
                            (Some(a), Some(b)) => std::ptr::eq(a, b),
                            _ => false,
                        })
            }
        });
        let (tokens_equal, kinds_equal) = match &self.previous {
            Some((_, t, kd)) if same_env && !self.changed => (*t, *kd),
            _ => {
                n.snapshot_tokens_recomputed += 1;
                let ours: BTreeSet<String> = table.values().iter().map(|t| t.to_string()).collect();
                let tokens_equal = ours == self.tokens;
                if !tokens_equal {
                    let extra: Vec<&String> = ours.difference(&self.tokens).take(3).collect();
                    let missing: Vec<&String> = self.tokens.difference(&ours).take(3).collect();
                    gate.sample(format!(
                        "{key} cmd {k}: snapshot tokens: extra {extra:?}, missing {missing:?}"
                    ));
                }
                let mut all: BTreeSet<String> = BTreeSet::new();
                let mut term: BTreeSet<String> = BTreeSet::new();
                let term_name = Name::mk_simple("term");
                for c in env.category_names() {
                    if let Some(cat) = env.category(&c) {
                        for kind in cat.kinds.iter() {
                            all.insert(format!("{c}:{kind}"));
                            if c == term_name {
                                term.insert(kind.to_string());
                            }
                        }
                    }
                }
                let kinds_equal = all == self.all && term == self.term;
                if !kinds_equal {
                    gate.sample(format!(
                        "{key} cmd {k}: snapshot kind sets differ from gold's"
                    ));
                }
                (tokens_equal, kinds_equal)
            }
        };
        n.snapshot_tokens_equal += u64::from(tokens_equal);
        n.snapshot_kinds_equal += u64::from(kinds_equal);
        self.changed = false;
        self.previous = Some((env.clone(), tokens_equal, kinds_equal));
    }
}
