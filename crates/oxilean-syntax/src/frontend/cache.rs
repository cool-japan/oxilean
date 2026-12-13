//! **The header-state cache** (design W11, M4; the rule of the mode-G instrument's I5 cache,
//! `tests/gold/headers.rs`, with mode N's own inputs).
//!
//! The costly part of the state after a header is the parser extension's state
//! ([`OrderedState`]): some three thousand registrations filed one by one, their tokens into the
//! token table, their kinds into the kind sets, each into the tables of its category. What it
//! holds is decided by the **filing sequence** alone: the categories and the registrations in the
//! order [`super::header::HeaderState::build_from`] files them, each registration with its key,
//! leading flag, priority and registering module (with one [`super::layered::ModuleSource`],
//! whose parsers are compiled once each, the parser of a registration is fixed by these). The
//! times of the registrations ([`EntryTier`]: the position of the registering module in the
//! file's module order) differ between import sets that file the same sequence; a state served
//! from the cache is therefore **re-stamped** with the file's own times
//! ([`OrderedState::retier`]), and a re-stamping that would change the order of two entries is
//! refused (the state is then filed afresh). The rest of the state after a header (scoped index,
//! constants, namespaces, declarations) is built for every file; it is cheap.
//!
//! The cache never changes a result: `tests/frontend_header_cache.rs` compares the state it
//! serves with the state filed afresh on the header probes (default run) and on the toolchain-only
//! gold files (ignored), and its planted fault (a hit served with the times it was filed with)
//! must be caught there.
//!
//! The cache is `Send + Sync` (a [`Mutex`] around a map of shared states), so one cache serves
//! the threads of a corpus run; it keeps at most [`HeaderStateCache::capacity`] states, the
//! least recently used leaving first.

use crate::env::{CategoryDecl, EntrySpec, EntryTier, OrderedState};
use crate::name::Name;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

/// One step of filing the state after a header.
#[derive(Clone, Debug)]
pub enum FilingStep {
    /// A category is declared.
    Category(Name, CategoryDecl),
    /// A registration is filed at its time.
    Entry(EntryTier, Arc<EntrySpec>),
}

/// A filed state with the registrations whose parser could not be built while filing it.
#[derive(Clone, Debug)]
pub struct FiledState {
    /// The parser extension's state.
    pub state: OrderedState,
    /// The registrations whose parser could not be built (why, one line each).
    pub failures: Vec<String>,
}

/// What the cache did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CacheStats {
    /// States filed afresh.
    pub filed: u64,
    /// States served with the times they were filed with (the same times).
    pub served_same_times: u64,
    /// States served re-stamped with the file's times.
    pub served_retiered: u64,
    /// Hits whose re-stamping would change the order (filed afresh).
    pub retier_refused: u64,
}

/// A planted defect of the cache (the feature `instrument-faults` only).
#[cfg(feature = "instrument-faults")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CacheFault {
    /// A hit is served with the times it was filed with (the re-stamping lost).
    NoRetier,
}

/// The key of a filing sequence: the steps without their times.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum KeyStep {
    Category(Name, Name, String),
    Entry(Name, Name, bool, u32, Name),
}

fn key_of(steps: &[FilingStep]) -> Vec<KeyStep> {
    steps
        .iter()
        .map(|s| match s {
            FilingStep::Category(name, decl) => KeyStep::Category(
                name.clone(),
                decl.decl_name.clone(),
                format!("{:?}", decl.behavior),
            ),
            FilingStep::Entry(_, spec) => KeyStep::Entry(
                spec.cat.clone(),
                spec.decl.clone(),
                spec.leading,
                spec.prio,
                spec.reg_module.clone(),
            ),
        })
        .collect()
}

fn hash_of<T: Hash>(t: &T) -> u64 {
    let mut h = DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

/// The states filed for one hash of a key, each with its key.
type Bucket = Vec<(Arc<Vec<KeyStep>>, FiledState)>;

struct Inner {
    by_hash: HashMap<u64, Bucket>,
    recent: VecDeque<u64>,
    stats: CacheStats,
}

/// **The cache of header states** (see the [module documentation](self)).
pub struct HeaderStateCache {
    capacity: usize,
    inner: Mutex<Inner>,
    #[cfg(feature = "instrument-faults")]
    fault: Option<CacheFault>,
}

impl std::fmt::Debug for HeaderStateCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeaderStateCache")
            .field("capacity", &self.capacity)
            .field("stats", &self.stats())
            .finish()
    }
}

/// The default number of states a cache keeps (a state shares its parsers with the others; its
/// own maps are a few megabytes).
pub const DEFAULT_CAPACITY: usize = 64;

impl Default for HeaderStateCache {
    fn default() -> Self {
        HeaderStateCache::new(DEFAULT_CAPACITY)
    }
}

impl HeaderStateCache {
    /// An empty cache that keeps at most `capacity` states (0: it keeps none and files every
    /// state afresh).
    ///
    /// ```
    /// use oxilean_syntax::frontend::cache::HeaderStateCache;
    /// let cache = HeaderStateCache::new(8);
    /// assert_eq!(cache.capacity(), 8);
    /// assert_eq!(cache.stats().filed, 0);
    /// ```
    pub fn new(capacity: usize) -> HeaderStateCache {
        HeaderStateCache {
            capacity,
            inner: Mutex::new(Inner {
                by_hash: HashMap::new(),
                recent: VecDeque::new(),
                stats: CacheStats::default(),
            }),
            #[cfg(feature = "instrument-faults")]
            fault: None,
        }
    }

    /// The cache with a planted defect ([`CacheFault`]).
    #[cfg(feature = "instrument-faults")]
    pub fn with_fault(mut self, fault: CacheFault) -> HeaderStateCache {
        self.fault = Some(fault);
        self
    }

    /// The number of states it keeps at most.
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// What it did so far.
    pub fn stats(&self) -> CacheStats {
        self.lock().stats
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// The state of the filing sequence `steps`, from the cache (re-stamped with the times of
    /// `steps`) or from `file` (which files exactly these steps).
    pub fn serve(&self, steps: &[FilingStep], file: &dyn Fn() -> FiledState) -> FiledState {
        if self.capacity == 0 {
            self.lock().stats.filed += 1;
            return file();
        }
        let key = key_of(steps);
        let h = hash_of(&key);
        let hit = {
            let mut inner = self.lock();
            let found = inner
                .by_hash
                .get(&h)
                .and_then(|list| list.iter().find(|(k, _)| **k == key))
                .map(|(_, filed)| filed.clone());
            if found.is_some() {
                touch(&mut inner.recent, h);
            }
            found
        };
        if let Some(hit) = hit {
            if let Some(served) = self.restamp(&hit, steps) {
                return served;
            }
        }
        let filed = file();
        let mut inner = self.lock();
        inner.stats.filed += 1;
        let list = inner.by_hash.entry(h).or_default();
        list.retain(|(k, _)| **k != key);
        list.push((Arc::new(key), filed.clone()));
        touch(&mut inner.recent, h);
        while inner.recent.len() > self.capacity {
            if let Some(old) = inner.recent.pop_back() {
                inner.by_hash.remove(&old);
            }
        }
        filed
    }

    /// `hit` with the times of `steps`, or `None` when the re-stamping is refused.
    fn restamp(&self, hit: &FiledState, steps: &[FilingStep]) -> Option<FiledState> {
        #[cfg(feature = "instrument-faults")]
        if self.fault == Some(CacheFault::NoRetier) {
            self.lock().stats.served_same_times += 1;
            return Some(hit.clone());
        }
        // A key filed twice keeps its first filing (the state model): its first time counts.
        let mut times: HashMap<(&Name, &Name), EntryTier> = HashMap::new();
        for s in steps {
            if let FilingStep::Entry(tier, spec) = s {
                times.entry((&spec.cat, &spec.decl)).or_insert(*tier);
            }
        }
        let same = hit
            .state
            .entries()
            .all(|(t, a)| times.get(&(&a.cat, &a.decl)) == Some(&t));
        if same {
            self.lock().stats.served_same_times += 1;
            return Some(hit.clone());
        }
        match hit
            .state
            .retier(&|a| times.get(&(&a.cat, &a.decl)).copied())
        {
            Ok(state) => {
                self.lock().stats.served_retiered += 1;
                Some(FiledState {
                    state,
                    failures: hit.failures.clone(),
                })
            }
            Err(_) => {
                self.lock().stats.retier_refused += 1;
                None
            }
        }
    }
}

fn touch(recent: &mut VecDeque<u64>, h: u64) {
    if let Some(at) = recent.iter().position(|x| *x == h) {
        recent.remove(at);
    }
    recent.push_front(h);
}
