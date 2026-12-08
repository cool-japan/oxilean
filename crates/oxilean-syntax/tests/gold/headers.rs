//! **Header states cached by what determines them** (W9 instrument, I5).
//!
//! The state before a file's first command is built from its header: the categories gold names
//! (each with its declaration record) and the entries of its header set, each filed with the
//! parser of its record at the time its registration gives it (`EntryTier::Builtin` by the
//! toolchain module, `EntryTier::Imported` by the module's position in the **file's** module
//! order). Building it files some three thousand entries (their collected tokens and kinds, and
//! the category tables) for every file and for every prefix re-drive.
//!
//! [`HeaderCache`] keys a built state by what determines it, and nothing less:
//!
//! * the categories in gold's order, each with its declaration;
//! * the entries in the order of their times (time, category, declaration), each with its
//!   leading flag, priority and the layer its record comes from (toolchain or Mathlib; an entry
//!   whose record comes from the file's own dump makes the state uncacheable, its parser is the
//!   file's).
//!
//! Two files with the same key get the same tables, token table, kinds and categories: these
//! depend on the order of the entries only ([`OrderedState::retier`]). The absolute times differ
//! between import sets (1,177 header pairs of the corpus come from more than one import set), so
//! a hit is re-stamped with the file's own times; a re-stamping that would change the order is
//! refused and the state is built afresh. What a build counts (filing failures) is cached with
//! the state. The proof that a served state is the state a scratch build gives is a gate of its
//! own (`header_cache_proof` in `tests/gold_context.rs`): for every file, a digest over the
//! entries in order (time, category, declaration, leading, priority, information), the token
//! table and counts, the kinds, the categories with their tables, the scoped index and the
//! constants, of the served state and of a scratch build.

use super::builder::RecordOrigin;
use oxilean_syntax::env::{CategoryDecl, EntryTier, OrderedState};
use oxilean_syntax::name::Name;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

/// One entry of a header, resolved: its time, key, filing and record's layer.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct HeaderEntry {
    /// The time of its registration in the file's order.
    pub tier: EntryTier,
    /// The category.
    pub cat: Name,
    /// The declaration.
    pub decl: Name,
    /// Leading or trailing.
    pub leading: bool,
    /// The priority.
    pub prio: u32,
    /// The layer of its record (`None`: no record gives a parser; the build counts it).
    pub origin: Option<RecordOrigin>,
}

/// How the cache serves (the planted fault keys by the header pair alone).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeaderMode {
    /// Keyed by what determines the state, re-stamped with the file's times.
    Keyed,
    /// Every state built from scratch (the reference of the proof gate).
    Off,
    /// FAULT (I5): keyed by gold's header pair (kind set, token set) alone and served as built,
    /// without the file's times.
    ByPair,
}

/// The key of a cached state.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum HeaderKey {
    /// Categories with their declarations; entries in time order without their times.
    Determined {
        categories: Vec<(Name, String)>,
        entries: Vec<(Name, Name, bool, u32, Option<RecordOrigin>)>,
    },
    /// The planted fault's key.
    Pair(String, String),
}

/// A built header state with what its build counted.
#[derive(Clone)]
pub struct BuiltHeader {
    /// The state.
    pub state: OrderedState,
    /// Entries whose parser could not be built.
    pub filing_failures: u64,
}

/// The counts of the cache over a pass.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeaderStats {
    /// States built from scratch.
    pub built: u64,
    /// States served from the cache with the same times.
    pub served_same_times: u64,
    /// States served from the cache, re-stamped with the file's times.
    pub served_retiered: u64,
    /// Hits whose re-stamping would change the order (built afresh).
    pub retier_refused: u64,
    /// Headers with an entry of the file's own dump (never cached).
    pub uncacheable: u64,
}

/// The cache of header states of one pass (least recently used first out).
pub struct HeaderCache {
    mode: HeaderMode,
    capacity: usize,
    by_hash: HashMap<u64, Vec<(HeaderKey, BuiltHeader)>>,
    order: VecDeque<u64>,
    /// What the cache did.
    pub stats: HeaderStats,
}

/// The default number of cached header states (one state shares its parsers with every other;
/// its own maps are a few megabytes).
pub const HEADER_CACHE_CAPACITY: usize = 64;

fn hash_of<T: Hash>(t: &T) -> u64 {
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

impl HeaderCache {
    /// An empty cache serving as `mode` says, keeping at most `capacity` keys.
    pub fn new(mode: HeaderMode, capacity: usize) -> HeaderCache {
        HeaderCache {
            mode,
            capacity,
            by_hash: HashMap::new(),
            order: VecDeque::new(),
            stats: HeaderStats::default(),
        }
    }

    /// How the cache serves.
    pub fn mode(&self) -> HeaderMode {
        self.mode
    }

    /// Changes how the cache serves; drops what it holds.
    pub fn set_mode(&mut self, mode: HeaderMode) {
        self.mode = mode;
        self.by_hash.clear();
        self.order.clear();
    }

    /// The state of the header with the categories `categories` (with their declarations) and
    /// the entries `entries`, from the cache or from `build` (which files exactly these).
    /// `pair` is gold's header pair (only the planted fault reads it).
    pub fn serve(
        &mut self,
        categories: &[(Name, CategoryDecl)],
        entries: &[HeaderEntry],
        pair: (&str, &str),
        build: &mut dyn FnMut() -> BuiltHeader,
    ) -> BuiltHeader {
        if self.mode == HeaderMode::Off {
            self.stats.built += 1;
            return build();
        }
        if entries.iter().any(|e| e.origin == Some(RecordOrigin::File)) {
            self.stats.uncacheable += 1;
            self.stats.built += 1;
            return build();
        }
        let key = match self.mode {
            HeaderMode::ByPair => HeaderKey::Pair(pair.0.to_owned(), pair.1.to_owned()),
            _ => {
                let mut sorted: Vec<&HeaderEntry> = entries.iter().collect();
                sorted.sort_by(|a, b| (a.tier, &a.cat, &a.decl).cmp(&(b.tier, &b.cat, &b.decl)));
                HeaderKey::Determined {
                    categories: categories
                        .iter()
                        .map(|(n, d)| (n.clone(), format!("{d:?}")))
                        .collect(),
                    entries: sorted
                        .iter()
                        .map(|e| (e.cat.clone(), e.decl.clone(), e.leading, e.prio, e.origin))
                        .collect(),
                }
            }
        };
        let h = hash_of(&key);
        let cached = self
            .by_hash
            .get(&h)
            .and_then(|l| l.iter().find(|(k, _)| *k == key))
            .map(|(_, b)| b.clone());
        if let Some(hit) = cached {
            self.touch(h);
            if self.mode == HeaderMode::ByPair {
                self.stats.served_same_times += 1;
                return hit;
            }
            let times: HashMap<(&Name, &Name), EntryTier> = entries
                .iter()
                .map(|e| ((&e.cat, &e.decl), e.tier))
                .collect();
            let same = hit
                .state
                .entries()
                .all(|(t, a)| times.get(&(&a.cat, &a.decl)) == Some(&t));
            if same {
                self.stats.served_same_times += 1;
                return hit;
            }
            match hit
                .state
                .retier(&|a| times.get(&(&a.cat, &a.decl)).copied())
            {
                Ok(state) => {
                    self.stats.served_retiered += 1;
                    return BuiltHeader {
                        state,
                        filing_failures: hit.filing_failures,
                    };
                }
                Err(_) => self.stats.retier_refused += 1,
            }
        }
        self.stats.built += 1;
        let built = build();
        let list = self.by_hash.entry(h).or_default();
        list.retain(|(k, _)| *k != key);
        list.push((key, built.clone()));
        self.touch(h);
        while self.order.len() > self.capacity {
            if let Some(old) = self.order.pop_back() {
                self.by_hash.remove(&old);
            }
        }
        built
    }

    fn touch(&mut self, h: u64) {
        if let Some(at) = self.order.iter().position(|x| *x == h) {
            self.order.remove(at);
        }
        self.order.push_front(h);
    }
}

/// The names and pins of the proof gate.
pub mod proof {
    /// Files whose served header state differs from the scratch build.
    pub const DIFFERENT: &str =
        "files whose served header state differs from a scratch build (digest over entries in order, token table and counts, kinds, categories and tables, scoped index, constants)";
    /// Files compared.
    pub const FILES: &str = "files compared (every file whose header did not fail)";
    /// Pinned: files compared.
    pub const FILES_PIN: u64 = 9_308;
    /// Pinned (first run): header states the cache built.
    pub const BUILT_PIN: u64 = 5_858;
    /// Pinned (first run): served with the same times.
    pub const SAME_TIMES_PIN: u64 = 2_585;
    /// Pinned (first run): served re-stamped.
    pub const RETIERED_PIN: u64 = 865;
}

/// The cache's counts as pinned reports of `gate` (deterministic: the corpus order and the
/// capacity fix them).
pub fn report_stats(gate: &mut super::table::Gate, stats: &HeaderStats) {
    gate.pin("header states built", proof::BUILT_PIN, stats.built);
    gate.pin(
        "header states served with the same times",
        proof::SAME_TIMES_PIN,
        stats.served_same_times,
    );
    gate.pin(
        "header states served re-stamped with the file's times",
        proof::RETIERED_PIN,
        stats.served_retiered,
    );
    gate.pin(
        "header states whose re-stamping would change the order (built afresh)",
        0,
        stats.retier_refused,
    );
    gate.pin(
        "headers with an entry of the file's own dump (never cached)",
        0,
        stats.uncacheable,
    );
}

/// The proof gate of the cache (its own pass): for every file, the state the cache serves in
/// `mode` against a scratch build, by [`super::source::StateSource::header_digest`].
pub fn proof_pass(s: &super::gates::Setup, name: &str, mode: HeaderMode) -> super::table::Gate {
    use super::context::FileRecords;
    use super::gates::{driver_state, Plant};
    use super::reader::{corpus_files, GoldFile, SetCache};
    let started = std::time::Instant::now();
    let mut gate = super::table::Gate::start(&s.out, name);
    let mut served = SetCache::new(&s.gold_root, 16);
    served.headers.set_mode(mode);
    let mut scratch = SetCache::new(&s.gold_root, 16);
    scratch.headers.set_mode(HeaderMode::Off);
    let (mut files, mut different) = (0u64, 0u64);
    let (mut served_micros, mut scratch_micros) = (0u128, 0u128);
    for path in corpus_files(&s.gold_root) {
        let records = FileRecords::load(GoldFile::open(&s.gold_root, &path));
        if records.header.import_failed {
            continue;
        }
        files += 1;
        let order = s.data.order(&records.header);
        let t = std::time::Instant::now();
        let a = driver_state(
            &s.data,
            &s.dump,
            &records,
            &order,
            &mut served,
            &Plant::NONE,
        );
        served_micros += t.elapsed().as_micros();
        let t = std::time::Instant::now();
        let b = driver_state(
            &s.data,
            &s.dump,
            &records,
            &order,
            &mut scratch,
            &Plant::NONE,
        );
        scratch_micros += t.elapsed().as_micros();
        if a.source.header_digest(&s.data.consts) != b.source.header_digest(&s.data.consts) {
            different += 1;
            gate.sample(format!("{}: served header state differs", records.key));
        }
    }
    gate.pin(proof::FILES, proof::FILES_PIN, files);
    gate.expect(proof::DIFFERENT, 0, different);
    report_stats(&mut gate, &served.headers.stats);
    let per_file = |m: u128| u64::try_from(m / u128::from(files.max(1))).unwrap_or(u64::MAX);
    gate.report(
        "microseconds per file, driver_state with the cache",
        per_file(served_micros),
    );
    gate.report(
        "microseconds per file, driver_state built from scratch",
        per_file(scratch_micros),
    );
    gate.report("seconds (whole pass)", started.elapsed().as_secs());
    gate
}
