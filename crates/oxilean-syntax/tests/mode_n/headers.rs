//! **Gate G-B1** (design W11, M4 / M7; test code): the state after the header of every gold file
//! whose import did not fail, computed in mode N from the file's own header with summaries made
//! from the dump's records ([`super::dump_summaries`]), against gold's `tokenset`, `allkindset`
//! and `categories`.
//!
//! The pass reads the header of each file from its source (the toolchain's header parser,
//! [`HeaderSyntax::read`]), compares the import lines with gold's header (module, `public`,
//! `meta`, `all`) and `module` with gold's `is_module`, builds the state
//! ([`HeaderState::build_cached`] through one shared [`HeaderStateCache`], or
//! [`HeaderState::build_from_with_fault`] for a planted fault) and compares the three sets. The
//! files run on `OXILEAN_MODE_N_THREADS` threads (default 8) of `std::thread::scope`; one row per
//! file goes into `<OXILEAN_SYNTAX_OUT>/w11/g-b1.tsv` as it is compared.

use crate::gold;
use crate::gold::reader::{corpus_files, GoldFile, GoldState, SetCache};
use crate::gold::table::Table;
use oxilean_syntax::api::CommandParser;
use oxilean_syntax::frontend::cache::HeaderStateCache;
use oxilean_syntax::frontend::header::HeaderState;
use oxilean_syntax::frontend::imports::HeaderSyntax;
use oxilean_syntax::frontend::layered::{Layered, ModuleSource};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, ParserEnv};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

/// How the pass builds a state.
pub type Build<'a> = &'a (dyn Fn(&Layered, &HeaderSyntax, Name) -> HeaderState + Sync);

/// The sets of `env` as gold writes them: tokens, `category:kind`, categories.
pub fn sets(env: &dyn ParserEnv) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let mut cats = BTreeSet::new();
    let mut kinds = BTreeSet::new();
    for c in env.category_names() {
        cats.insert(c.to_string());
        if let Some(cat) = env.category(&c) {
            for kind in cat.kinds.iter() {
                kinds.insert(format!("{c}:{kind}"));
            }
        }
    }
    let tokens = env
        .token_table()
        .values()
        .iter()
        .map(|t| t.to_string())
        .collect();
    (tokens, kinds, cats)
}

/// What the pass counted.
#[derive(Debug, Default)]
pub struct HeaderPass {
    /// Gold files whose import did not fail.
    pub files: usize,
    /// Files whose three sets equal gold's.
    pub equal: usize,
    /// Files whose import lines and `module` flag equal gold's header.
    pub imports_equal: usize,
    /// Files whose state has an issue (import failure, a parser not built, declarations).
    pub with_issues: usize,
    /// Files whose header loads a module whose data the source does not have.
    pub data_not_shipped: usize,
    /// One line per file that differs (sets, imports or issues), sorted.
    pub differ: Vec<String>,
}

/// The gold files and the variables the pass reads.
pub struct Inputs {
    /// `OXILEAN_GOLD_ROOT`.
    pub gold_root: PathBuf,
    /// `MATHLIB4_ROOT`.
    pub mathlib: PathBuf,
    /// The gold files, in corpus order.
    pub files: Vec<PathBuf>,
}

impl Inputs {
    /// From the environment (panics when a variable is missing: the gate is run on purpose).
    pub fn from_env() -> Inputs {
        let gold_root = gold::gold_root();
        let mathlib = gold::dir_var(gold::ENV_MATHLIB4_ROOT);
        let files = corpus_files(&gold_root);
        Inputs {
            gold_root,
            mathlib,
            files,
        }
    }
}

fn threads() -> usize {
    std::env::var("OXILEAN_MODE_N_THREADS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|n| *n > 0)
        .unwrap_or(8)
}

/// The import lines of gold's header as `HeaderSyntax` lines.
fn gold_lines(h: &gold::reader::GoldHeader) -> Vec<(String, bool, bool, bool)> {
    h.imports
        .iter()
        .map(|i| (i.module.clone(), i.public, i.meta, i.all))
        .collect()
}

/// Our import lines in gold's terms: gold's `public` field is `isExported` (`public` written,
/// or any import of a file that is not a `module`: the three non-`module` gold files,
/// `aesop/Aesop/Builder.lean` and two more, write `public: true` for every plain `import`).
fn our_lines(s: &HeaderSyntax) -> Vec<(String, bool, bool, bool)> {
    s.lines
        .iter()
        .map(|l| {
            (
                l.module.to_string(),
                l.public || !s.is_module,
                l.meta,
                l.all,
            )
        })
        .collect()
}

/// One file: (row cells, sets equal, imports equal, has issues, data not shipped).
fn one_file(
    source: &Layered,
    build: Build<'_>,
    inputs: &Inputs,
    path: &Path,
    sets_cache: &mut SetCache,
) -> Option<(Vec<String>, bool, bool, bool, bool)> {
    let file = GoldFile::open(&inputs.gold_root, path);
    let h = &file.header;
    if h.import_failed {
        return None;
    }
    let text = gold::sources::read_source(&inputs.mathlib, &file.key).text;
    let input = InputContext::new(&text, &file.key);
    let header = source.toolchain().frontend().parse_header(&input);
    let syntax = HeaderSyntax::read(&header.syntax);
    let imports_equal = our_lines(&syntax) == gold_lines(h) && syntax.is_module == h.is_module;
    let main_module = Name::from_display(&h.module).unwrap_or_else(|_| Name::anonymous());
    let state = build(source, &syntax, main_module);
    let (tokens, kinds, cats) = sets(&state.env);
    let want = GoldState::after_header(h, sets_cache);
    let mut what = Vec::new();
    if tokens != want.tokens {
        what.push(format!(
            "tokens (+{} -{})",
            tokens.difference(&want.tokens).count(),
            want.tokens.difference(&tokens).count()
        ));
    }
    if kinds != want.kinds {
        what.push(format!(
            "kinds (+{} -{})",
            kinds.difference(&want.kinds).count(),
            want.kinds.difference(&kinds).count()
        ));
    }
    if cats != want.categories {
        what.push("categories".to_owned());
    }
    let equal = what.is_empty();
    if !imports_equal {
        what.push("imports".to_owned());
    }
    let issues = !state.issues.is_empty();
    if issues {
        what.push(format!(
            "issues {:?}",
            state.issues.iter().map(|i| i.message()).collect::<Vec<_>>()
        ));
    }
    let not_shipped = !state.data_not_shipped.is_empty();
    let row = vec![
        file.key.clone(),
        if equal { "equal" } else { "different" }.to_owned(),
        what.join("; "),
        state
            .data_not_shipped
            .iter()
            .map(|m| m.to_string())
            .collect::<Vec<_>>()
            .join(" "),
    ];
    Some((row, equal, imports_equal, issues, not_shipped))
}

/// The pass over every gold file (see the [module documentation](self)); rows into `table`.
pub fn header_pass(
    source: &Layered,
    build: Build<'_>,
    inputs: &Inputs,
    table: &Mutex<Table>,
) -> HeaderPass {
    let next = AtomicUsize::new(0);
    let out = Mutex::new(HeaderPass::default());
    std::thread::scope(|scope| {
        for _ in 0..threads() {
            scope.spawn(|| {
                let mut sets_cache = SetCache::new(&inputs.gold_root, 16);
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = inputs.files.get(i) else {
                        break;
                    };
                    let Some((row, equal, imports_equal, issues, not_shipped)) =
                        one_file(source, build, inputs, path, &mut sets_cache)
                    else {
                        continue;
                    };
                    table.lock().unwrap_or_else(|p| p.into_inner()).row(&row);
                    let mut o = out.lock().unwrap_or_else(|p| p.into_inner());
                    o.files += 1;
                    o.equal += usize::from(equal);
                    o.imports_equal += usize::from(imports_equal);
                    o.with_issues += usize::from(issues);
                    o.data_not_shipped += usize::from(not_shipped);
                    if !equal || !imports_equal || issues {
                        o.differ.push(format!("{}: {}", row[0], row[2]));
                    }
                }
            });
        }
    });
    let mut pass = out.into_inner().unwrap_or_else(|p| p.into_inner());
    pass.differ.sort();
    pass
}

/// The build of the gate: the cached build over `cache`.
pub fn cached(
    cache: &HeaderStateCache,
) -> impl Fn(&Layered, &HeaderSyntax, Name) -> HeaderState + Sync + '_ {
    move |source, syntax, main| HeaderState::build_cached(source, syntax, main, cache)
}
