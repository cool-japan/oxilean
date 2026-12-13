//! **Robustness of mode N on text being typed** (W10 review): mutated `.lean` inputs through
//! [`Frontend::parse_file`].
//!
//! The corpus measurement (443,238 commands of Mathlib) holds no command with a parse error, while
//! an editor or an infoview calls the parser on half-written, broken and odd text all the time.
//! This test takes the crate's checked-in `.lean` inputs (the study fixtures
//! `tests/fixtures/w9c/study/*`, the Verso study fixtures of `tests/fixtures/study/`, the frontend
//! fixtures `tests/fixtures/frontend/**`) and the seeds written below (doc comments with Verso
//! markup, interpolated strings, quotations with doc comments and antiquotations, comments), and
//! mutates each with a fixed-seed generator (`XorShift`, no dependency): truncation at every N-th
//! character boundary, deletion, duplication and swap of spans, insertion of the characters these
//! parsers treat specially (backticks, brackets, braces, `%%%`, `:::`, `$`, `"`, `\`, `\r`, NUL,
//! tab, a non-ASCII character) and long runs of one opener.
//!
//! Every mutated text runs through `parse_file` on a thread with a 2 MiB stack (the default of a
//! Rust thread, the case decision N3.5 of the native design protects) under `catch_unwind`, with a
//! time bound. Asserted for every input: no panic, no input over the bound, and the driver's
//! invariants that hold for any text:
//!
//! * the last command is terminal and only the last;
//! * every non-terminal command ends after it starts (Lean's command loop always advances);
//! * every position (command ends, ranges, message positions) is inside the text and on a
//!   character boundary;
//! * a file that ends at the end-of-input command is covered to its end;
//! * every command has a tree, a message or a named gap (never a bare `missing` node without
//!   either).
//!
//! A stack overflow aborts the process; the input being parsed is written before each run to
//! `<temp_dir>/oxilean-robust-mutation/current.lean` (or below `OXILEAN_SYNTAX_OUT`), so the
//! culprit of an abort is on disk.
//!
//! The default tests run FIXED sets, the same inputs on every machine and under any load (a set
//! that ends by the clock would reach inputs of the known slow classes H1 / R1 on a fast machine
//! and fewer than documented on a slow one). A wall-clock deadline of ten minutes is only a hard
//! failure ("the fixed set did not finish"), never what ends a set. Debug build, alone:
//!
//! * `mutations_do_not_break_the_driver`: the first 718 inputs of the fixed-seed sequence (per
//!   seed the original, a truncation sweep of at most 6 cut points and 6 stacks of 1 to 3
//!   mutations); positions 426 and 614 are skipped by index (instances of R1, ignored case
//!   `r1_default_driver_inputs_426_614`), so 716 run, in about 43 s.
//! * `scope_commands_in_odd_forms_keep_the_stack_invariant`: the first 664 of 16,092
//!   fixed-seed shuffled line combinations, about 35 s.
//! * `direct_natives_survive_mutations`: all 5,732 inputs (every truncation and 40 stacked
//!   mutations of every seed of the `html` content and `crossref` parsers), about 1 s.
//! * `deep_native_nesting_on_a_small_stack`: 180 of the 185 deep nesting cases, about 18 s; the
//!   five skipped by index (the four `doc-role-*` cases from depth 159 on and
//!   `doc-list-lines-2000`) are the ignored cases `d2_...` and `d1_...`.
//! * `mutations_do_not_break_the_driver_long` and `direct_natives_survive_mutations_long`
//!   (ignored): time-bounded campaigns with the same generator and more stacking
//!   (`OXILEAN_MUTATION_SECONDS` overrides the ten minutes of the first).
//! * Inputs the review reduced from failures are kept below as `#[ignore = "<finding id>"]`
//!   tests of their own, so the default suite stays green and the fix has its test. A default
//!   set skips an input only by its index, with a text its description must contain, and a
//!   comment naming the ignored case.
//!
//! Every default run prints the count, the time and the slowest input (`slowest input: #<position>`),
//! and any input over 2 s (`slow input`): such an input belongs in an ignored case.

use oxilean_syntax::api::{eoi_kind, is_terminal_command};
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::module::crlf_to_lf;
use oxilean_syntax::syntax::BytePos;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// The stack of every parse: the default of a Rust thread.
const STACK: usize = 2 * 1024 * 1024;

/// The time bound per input (a debug build; the largest seed parses in well under a second).
const BOUND: Duration = Duration::from_secs(20);

/// The fixed seed of the generator.
const SEED: u64 = 0x0005_EED0_F0B1_1EA4;

/// Hand-written seeds for the native syntaxes the toolchain frontend reaches.
const SEEDS: &[(&str, &str)] = &[
    (
        "verso_blocks",
        "set_option doc.verso true\n\
         /--\n# Header *b* `c`\n\n* item one\n  * nested _e_\n    1. ordered\n    2. two\n\n\
         > quote **bold**\n> more\n\n: term\n\n  definition body\n\n\
         ```lean\ndef x := 1\n```\n\n:::directive arg (k := v)\nbody\n:::\n\n\
         ::::outer\n:::inner\nx\n:::\n::::\n\n%%%\nkey := 1\n%%%\n\n\
         {command arg}\n\n[link](url) and [ref][r] ![img](u) x[^1]\n\n[r]: http://x\n[^1]: note\n-/\n\
         def a := 1\n",
    ),
    (
        "verso_inline",
        "set_option doc.verso true\n\
         /-- *emph* **bold** ***three*** _u_ __uu__ `code` ``co`de`` $`x^2` $$`y` {role}[arg] \
         {r (k := v) +flag -off \"s\" 4}[x] [a [b] c](u(x)) line\\\nbreak -/\n\
         def b := 1\n\
         /-! module doc *x* {name}[y]\n\n```\nraw\n```\n-/\n\
         /-- unterminated *bold and [link( and {role -/ def c := 1\n",
    ),
    (
        "verso_in_quotation",
        "import Lean\nopen Lean\nset_option doc.verso true\n\
         def q (x : TSyntax `term) : MacroM (TSyntax `command) :=\n\
         `(command| /-- *doc* $x -/ def f := $x)\n\
         def r : MacroM (TSyntax `command) := `(/-- a `b` {c}[d] -/ def g := 1)\n",
    ),
    (
        "verso_dynamic_quotation",
        "import Lean.DocString.Syntax\nopen Lean\n\
         def i := `(Lean.Doc.Parser.inline| *x* **y** `c` $z {r a}[b] [l](u) ![i](u) $$`m`)\n\
         def b := `(Lean.Doc.Parser.block| # head)\n\
         def b2 := `(Lean.Doc.Parser.block| * one\n  * two)\n\
         def b3 := `(Lean.Doc.Parser.block| :::d a\nx\n:::)\n\
         def d := `(Lean.Doc.Parser.document| > q\n\n```\ncode\n```)\n\
         def e := `(Lean.Doc.Parser.inline| $x:inline)\n",
    ),
    (
        "interp",
        "def n := 3\n\
         def s1 := s!\"a{n}b{n + 1}c\"\n\
         def s2 := s!\"nested {s!\"in {n}\"} and \\{escaped} \\\" \\n \\u{41} \\x41\"\n\
         def s3 := m!\"msg {n}\"\n\
         def s4 := f!\"fmt {n}\"\n\
         def s5 := s!\"unterminated {n\"\n\
         def s6 := s!\"{\"\n\
         def s7 := r#\"raw \"quoted\" \"#\n",
    ),
    (
        "comments_and_strings",
        "/- block /- nested -/ comment -/\n\
         -- line comment\n\
         /-- plain doc -/ def d := 'a'\n\
         def e := \"str\\t\\\\\" ++ \"€ 𝔸\"\n\
         def f := '\\n'\n\
         /-! module doc -/\n\
         #check (1 : Nat)\n\
         section S\nnamespace N\nopen Nat in\ntheorem t : 1 = 1 := by\n  rfl\nend N\nend S\n",
    ),
    (
        "syntax_commands",
        "syntax \"myterm\" term : term\n\
         notation:65 a \" <+> \" b => a + b\n\
         macro \"mac\" x:term : term => `($x + 1)\n\
         declare_syntax_cat foo\n\
         syntax ident : foo\n\
         syntax \"[foo|\" foo \"]\" : term\n\
         def g := 1 <+> 2\n\
         namespace Sc\nscoped notation \"§\" => 5\nend Sc\nopen Sc in\ndef h := §\n",
    ),
];

/// The characters and strings these parsers treat specially.
const SPECIAL: &[&str] = &[
    "`",
    "``",
    "```",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "%%%",
    ":::",
    "::::",
    "$",
    "$$",
    "\"",
    "\\",
    "\r",
    "\r\n",
    "\u{0}",
    "\t",
    "€",
    "𝔸",
    "ᵃ",
    "/-",
    "-/",
    "/--",
    "/-!",
    "--",
    "*",
    "**",
    "_",
    "#",
    ">",
    ":",
    "s!\"",
    "{",
    "\n",
    "\n\n",
    " ",
    "'",
    "«",
    "»",
    "⟨",
    "⟩",
    "@[",
    "%[",
    "`(",
    "$(",
    "end",
    "namespace X\n",
    "section\n",
    "set_option doc.verso true\n",
];

/// Openers for long runs.
const OPENERS: &[&str] = &[
    "(",
    "[",
    "{",
    "⟨",
    "/-",
    "`(",
    "*",
    "_",
    "> ",
    "* ",
    ":::",
    "s!\"{",
    "#[",
    "fun x => ",
    "{r}[",
    "[",
    "**",
    "$(",
    "%[",
    "‹",
    "/--",
    "  ",
    "section\n",
    "namespace A\n",
    "`(term|",
    "/-- ::::",
    "/-- > ",
];

/// A fixed-seed xorshift generator.
struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            usize::try_from(self.next() % u64::try_from(n).unwrap_or(u64::MAX)).unwrap_or(0)
        }
    }
}

fn floor_boundary(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn random_pos(rng: &mut XorShift, s: &str) -> usize {
    floor_boundary(s, rng.below(s.len() + 1))
}

fn random_span(rng: &mut XorShift, s: &str, max_len: usize) -> (usize, usize) {
    let a = random_pos(rng, s);
    let b = floor_boundary(s, a + rng.below(max_len + 1));
    (a, b.max(a))
}

/// One mutation; the name says which, for the report.
fn mutate(rng: &mut XorShift, s: &str) -> (String, String) {
    match rng.below(7) {
        0 => {
            let p = random_pos(rng, s);
            (format!("truncate@{p}"), s[..p].to_owned())
        }
        1 => {
            let (a, b) = random_span(rng, s, 64);
            (
                format!("delete@{a}..{b}"),
                format!("{}{}", &s[..a], &s[b..]),
            )
        }
        2 => {
            let (a, b) = random_span(rng, s, 64);
            (
                format!("duplicate@{a}..{b}"),
                format!("{}{}", &s[..b], &s[a..]),
            )
        }
        3 | 4 => {
            let p = random_pos(rng, s);
            let ins = SPECIAL[rng.below(SPECIAL.len())];
            (
                format!("insert@{p}:{ins:?}"),
                format!("{}{}{}", &s[..p], ins, &s[p..]),
            )
        }
        5 => {
            let p = random_pos(rng, s);
            let opener = OPENERS[rng.below(OPENERS.len())];
            // finding H1: `$(` repeated is exponential in real Lean as well (n = 10 does not
            // finish there), so its runs stay short; the named case below keeps the long one.
            let n = if opener.starts_with('$') {
                1 + rng.below(6)
            } else {
                50 + rng.below(2_000)
            };
            (
                format!("run@{p}:{opener:?}x{n}"),
                format!("{}{}{}", &s[..p], opener.repeat(n), &s[p..]),
            )
        }
        _ => {
            let (a, b) = random_span(rng, s, 48);
            let rest = &s[b..];
            let c0 = b + floor_boundary(rest, rng.below(rest.len() + 1));
            let d = floor_boundary(s, c0 + rng.below(49)).max(c0);
            (
                format!("swap@{a}..{b},{c0}..{d}"),
                format!(
                    "{}{}{}{}{}",
                    &s[..a],
                    &s[c0..d],
                    &s[b..c0],
                    &s[a..b],
                    &s[d..]
                ),
            )
        }
    }
}

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn lean_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            lean_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "lean") {
            out.push(p);
        }
    }
}

/// The seeds: the checked-in inputs (study fixtures of W9c, the Verso and small study fixtures,
/// the frontend fixtures) and [`SEEDS`].
fn seeds() -> Vec<(String, String)> {
    let base = manifest().join("tests/fixtures");
    let mut files = Vec::new();
    lean_files(&base.join("w9c/study"), &mut files);
    lean_files(&base.join("frontend"), &mut files);
    let mut study = Vec::new();
    lean_files(&base.join("study"), &mut study);
    // The Verso and small study fixtures (the `import Lean` meta programs of W7 are large and
    // test the elaborator side; their syntax is covered by the W9c fixtures).
    files.extend(study.into_iter().filter(|p| {
        let name = p.to_string_lossy();
        (name.contains("/x0") || name.contains("/s0")) && !name.ends_with("frontdump.lean")
    }));
    let mut out: Vec<(String, String)> = files
        .iter()
        .filter_map(|p| {
            let text = std::fs::read_to_string(p).ok()?;
            let rel = p.strip_prefix(&base).unwrap_or(p).display().to_string();
            Some((rel, text))
        })
        .collect();
    out.extend(
        SEEDS
            .iter()
            .map(|(n, t)| (format!("seed:{n}"), (*t).to_owned())),
    );
    out
}

fn out_dir() -> PathBuf {
    let dir = match std::env::var_os("OXILEAN_SYNTAX_OUT") {
        Some(v) if !v.is_empty() => PathBuf::from(v),
        _ => std::env::temp_dir(),
    };
    let dir = dir.join("oxilean-robust-mutation");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn frontend() -> Arc<Frontend> {
    static FRONTEND: OnceLock<Arc<Frontend>> = OnceLock::new();
    FRONTEND
        .get_or_init(|| Arc::new(Frontend::toolchain().expect("the shipped toolchain builds")))
        .clone()
}

/// The message of the last panic (the hook keeps it with its location).
fn last_panic() -> &'static Mutex<Option<String>> {
    static LAST: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(None))
}

fn install_hook() {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let is_worker = std::thread::current()
                .name()
                .is_some_and(|n| n == "robust-mutation");
            if is_worker {
                if let Ok(mut slot) = last_panic().lock() {
                    *slot = Some(info.to_string());
                }
            } else {
                previous(info);
            }
        }));
    });
}

/// What one run gave.
#[derive(Debug)]
enum Run {
    Ok(Vec<String>),
    Panic(String),
    Hang,
}

fn check(text: &str, out: &FileOutput) -> Vec<String> {
    let text = crlf_to_lf(text);
    let len = text.len();
    let mut bad = Vec::new();
    // Lean's own positions: `String.next` at the end of the text adds the size of the default
    // character (one byte), so a command that ends inside an unterminated comment or string
    // literal ends at `len + 1` (finding P1: Lean-faithful, but a consumer must clamp).
    let pos_ok = |p: BytePos| {
        p.byte_idx() <= len + 1 && (p.byte_idx() >= len || text.is_char_boundary(p.byte_idx()))
    };
    let header_end = out.header.output.state.pos;
    if !pos_ok(header_end) {
        bad.push(format!(
            "header ends at {} (len {len})",
            header_end.byte_idx()
        ));
    }
    if out.commands.is_empty() {
        // Lean processes no command after a header with errors (an import that failed;
        // `Lean/Language/Lean.lean`, lines 452-460 and 508-509).
        if out.header.header_messages.is_empty() {
            bad.push("no command".to_owned());
        }
        return bad;
    }
    let mut start = header_end;
    let last = out.commands.len() - 1;
    for (i, c) in out.commands.iter().enumerate() {
        let end = c.output.state.pos;
        let terminal = is_terminal_command(&c.output.syntax);
        if terminal != (i == last) {
            bad.push(format!(
                "command {i}: terminal {terminal}, last {}",
                i == last
            ));
        }
        if !pos_ok(end) {
            bad.push(format!(
                "command {i}: ends at {} (len {len})",
                end.byte_idx()
            ));
        }
        if !terminal && end.byte_idx() <= start.byte_idx() {
            bad.push(format!(
                "command {i}: does not advance ({} -> {})",
                start.byte_idx(),
                end.byte_idx()
            ));
        }
        if let Some((a, b)) = c.range {
            if !pos_ok(a) || !pos_ok(b) || a.byte_idx() > b.byte_idx() {
                bad.push(format!(
                    "command {i}: range {}..{} (len {len})",
                    a.byte_idx(),
                    b.byte_idx()
                ));
            }
        }
        for m in c.output.messages.iter().chain(&c.effect_messages) {
            if !pos_ok(m.pos) || m.end_pos.is_some_and(|e| !pos_ok(e)) {
                bad.push(format!(
                    "command {i}: message at {} (len {len})",
                    m.pos.byte_idx()
                ));
            }
        }
        if c.output.syntax.is_missing() && c.output.messages.is_empty() && c.output.gap.is_none() {
            bad.push(format!("command {i}: missing tree without message or gap"));
        }
        if i == last && c.output.syntax.is_of_kind(eoi_kind()) && end.byte_idx() < len {
            bad.push(format!("end of input at {} (len {len})", end.byte_idx()));
        }
        start = end;
    }
    bad
}

fn run_one(text: &str) -> Run {
    install_hook();
    let current = out_dir().join("current.lean");
    let _ = std::fs::write(&current, text);
    let frontend = frontend();
    let owned = text.to_owned();
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("robust-mutation".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let out = frontend.parse_file(&owned, &FileConfig::plain("Mutated.lean"));
                check(&owned, &out)
            }));
            let _ = tx.send(result);
        });
    let Ok(handle) = spawned else {
        return Run::Panic("could not spawn the worker thread".to_owned());
    };
    match rx.recv_timeout(BOUND) {
        Ok(Ok(problems)) => {
            let _ = handle.join();
            Run::Ok(problems)
        }
        Ok(Err(payload)) => {
            let _ = handle.join();
            let hooked = last_panic().lock().ok().and_then(|mut s| s.take());
            let text = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            Run::Panic(hooked.unwrap_or(text))
        }
        Err(_) => Run::Hang, // the thread is left running; the report names the input
    }
}

/// A failure with its input.
struct Failure {
    seed: String,
    what: String,
    detail: String,
    input: String,
}

struct Report {
    /// Inputs run (the skipped ones are not counted).
    runs: usize,
    failures: Vec<Failure>,
    elapsed: Duration,
    /// The slowest single input: (position in the sequence, time, what it was).
    slowest: Option<(usize, Duration, String)>,
    /// The wall-clock deadline ended the run before the set (or the sequence) was done.
    timed_out: bool,
}

/// How a campaign ends. The sequence of inputs is a pure function of the seed; a limit only says
/// where it stops.
///
/// * `max_inputs`: the sequence stops after this many positions (skipped ones count). The default
///   tests set it, so they run the same inputs on every machine.
/// * `deadline`: wall-clock bound. With `max_inputs` set it is only a generous hard failure
///   (`Report::timed_out`, "the fixed set did not finish"); the ignored long runs leave
///   `max_inputs` at `usize::MAX`, and there the deadline is what ends the campaign.
/// * `skip`: positions of the sequence not run, each with a text that its description must
///   contain (a stale position, after a change of the seeds, panics instead of skipping another
///   input). Every skipped position is named by a comment at the call and an ignored case of its
///   own.
struct Limit {
    max_inputs: usize,
    deadline: Duration,
    skip: &'static [(usize, &'static str)],
}

/// Whether position `pos`, described by `what`, is skipped by `limit`.
fn skipped(limit: &Limit, pos: usize, what: &str) -> bool {
    match limit.skip.iter().find(|(p, _)| *p == pos) {
        Some((_, needle)) => {
            assert!(
                what.contains(needle),
                "the skip list is stale: position {pos} is {what:?}, expected {needle:?}"
            );
            true
        }
        None => false,
    }
}

/// A single input slower than this (a tenth of `BOUND`) is reported by name: it is of the kind of
/// the ignored cases H1 / R1 below, and a default set must not contain it.
const SLOW_INPUT: Duration = Duration::from_secs(2);

/// Keeps the slowest input of a run.
fn note_slowest(
    slowest: &mut Option<(usize, Duration, String)>,
    pos: usize,
    t: Duration,
    what: &str,
) {
    if t > SLOW_INPUT {
        eprintln!("  slow input #{pos}: {:.2} s ({what})", t.as_secs_f64());
    }
    if slowest.as_ref().is_none_or(|(_, best, _)| t > *best) {
        *slowest = Some((pos, t, what.to_owned()));
    }
}

/// Runs mutations of every seed: in the first round the seed itself and the truncation sweep
/// (every N-th character boundary, `sweep_per_seed` at most), then in every round `per_seed`
/// random stacks of 1 to `max_stack` mutations per seed, round after round until `rounds` or
/// `limit`.
fn campaign(
    rounds: usize,
    per_seed: usize,
    sweep_per_seed: usize,
    max_stack: usize,
    limit: Limit,
) -> Report {
    let started = Instant::now();
    let mut rng = XorShift(SEED);
    let mut failures: Vec<Failure> = Vec::new();
    let mut runs = 0usize;
    // the position in the sequence of inputs (an input that is skipped still has its position)
    let mut pos = 0usize;
    let mut slowest: Option<(usize, Duration, String)> = None;
    let mut timed_out = false;
    let hangs = |failures: &[Failure]| {
        failures
            .iter()
            .filter(|f| f.detail.starts_with("over"))
            .count()
    };
    let record = |seed: &str, what: String, input: &str, run: Run, failures: &mut Vec<Failure>| {
        let detail = match run {
            Run::Ok(problems) if problems.is_empty() => return,
            Run::Ok(problems) => format!("invariants: {}", problems.join("; ")),
            Run::Panic(m) => format!("panic: {m}"),
            Run::Hang => format!("over the bound of {BOUND:?}"),
        };
        failures.push(Failure {
            seed: seed.to_owned(),
            what,
            detail,
            input: input.to_owned(),
        });
    };
    // whether the campaign ends before the next input
    let stop = |pos: usize, failures: &[Failure], timed_out: &mut bool| {
        if started.elapsed() > limit.deadline {
            *timed_out = true;
            return true;
        }
        pos >= limit.max_inputs || hangs(failures) > 3
    };
    let seeds = seeds();
    assert!(seeds.len() > 50, "the seeds are found: {}", seeds.len());
    'outer: for round in 0..rounds {
        for (name, text) in &seeds {
            if round == 0 {
                if stop(pos, &failures, &mut timed_out) {
                    break 'outer;
                }
                if !skipped(&limit, pos, &format!("{name} original")) {
                    let t0 = Instant::now();
                    let run = run_one(text);
                    note_slowest(&mut slowest, pos, t0.elapsed(), &format!("{name} original"));
                    runs += 1;
                    record(name, "original".to_owned(), text, run, &mut failures);
                }
                pos += 1;
                let boundaries: Vec<usize> = (0..=text.len())
                    .filter(|&i| text.is_char_boundary(i))
                    .collect();
                let step = (boundaries.len() / sweep_per_seed.max(1)).max(1);
                for &p in boundaries.iter().step_by(step) {
                    if stop(pos, &failures, &mut timed_out) {
                        break 'outer;
                    }
                    if !skipped(&limit, pos, &format!("{name} truncate@{p}")) {
                        let input = &text[..p];
                        let t0 = Instant::now();
                        let run = run_one(input);
                        note_slowest(
                            &mut slowest,
                            pos,
                            t0.elapsed(),
                            &format!("{name} truncate@{p}"),
                        );
                        runs += 1;
                        record(name, format!("truncate@{p}"), input, run, &mut failures);
                    }
                    pos += 1;
                }
            }
            for _ in 0..per_seed {
                if stop(pos, &failures, &mut timed_out) {
                    break 'outer;
                }
                // the mutation is always generated: the generator's state must not depend on `skip`
                let mut input = text.clone();
                let mut what = Vec::new();
                for _ in 0..1 + rng.below(max_stack) {
                    let (w, next) = mutate(&mut rng, &input);
                    what.push(w);
                    input = next;
                }
                if !skipped(&limit, pos, &format!("{name} {}", what.join(" + "))) {
                    let t0 = Instant::now();
                    let run = run_one(&input);
                    note_slowest(
                        &mut slowest,
                        pos,
                        t0.elapsed(),
                        &format!("{name} {}", what.join(" + ")),
                    );
                    runs += 1;
                    record(name, what.join(" + "), &input, run, &mut failures);
                }
                pos += 1;
            }
        }
    }
    Report {
        runs,
        failures,
        elapsed: started.elapsed(),
        slowest,
        timed_out,
    }
}

fn report(label: &str, r: &Report) {
    let dir = out_dir();
    let mut log = String::new();
    for (i, f) in r.failures.iter().enumerate() {
        let file = dir.join(format!("{label}-failure-{i:04}.lean"));
        let _ = std::fs::write(&file, &f.input);
        log.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            f.seed,
            f.what,
            f.detail.replace(['\n', '\t'], " "),
            file.display()
        ));
    }
    let _ = std::fs::write(dir.join(format!("{label}-failures.tsv")), &log);
    let per_second = r.runs as f64 / r.elapsed.as_secs_f64().max(1e-9);
    eprintln!(
        "{label}: {} inputs in {:.1} s ({per_second:.1}/s), {} failures (list: {})",
        r.runs,
        r.elapsed.as_secs_f64(),
        r.failures.len(),
        dir.join(format!("{label}-failures.tsv")).display()
    );
    if let Some((pos, t, what)) = &r.slowest {
        eprintln!("  slowest input: #{pos} {:.2} s ({what})", t.as_secs_f64());
    }
    if r.timed_out {
        eprintln!("  the wall-clock deadline ended the run: the fixed set did not finish");
    }
    for f in r.failures.iter().take(20) {
        let shown: String = f.input.chars().take(200).collect();
        eprintln!("  {} | {} | {} | {shown:?}", f.seed, f.what, f.detail);
    }
}

/// Nesting openers of the native syntaxes, each repeated `n` times inside a Verso doc comment, a
/// quotation of one, or an interpolated string.
const NESTERS: &[(&str, &str, &str)] = &[
    ("quote", "> ", "x"),
    ("ulist", "* ", "x"),
    ("olist", "1. ", "x"),
    ("emph", "*", "x"),
    ("bold", "**", "x"),
    ("link", "[", "x"),
    ("role", "{r}[", "x"),
    ("image", "![", "x"),
    ("code", "`", "x"),
    ("brace", "{", "x"),
    ("paren_arg", "{r (k := ", "x"),
];

/// The texts of the deep nesting cases: (name, text).
fn deep_cases(depths: &[usize]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for &n in depths {
        for (name, opener, inner) in NESTERS {
            let body = format!("{}{}", opener.repeat(n), inner);
            out.push((
                format!("doc-{name}-{n}"),
                format!("set_option doc.verso true\n/-- {body} -/\ndef a := 1\n"),
            ));
            out.push((
                format!("quot-{name}-{n}"),
                format!(
                    "set_option doc.verso true\ndef q := `(command| /-- {body} -/ def a := 1)\n"
                ),
            ));
        }
        out.push((
            format!("dynquot-inline-{n}"),
            format!(
                "import Lean.DocString.Syntax\ndef q := `(Lean.Doc.Parser.inline| {}x)\n",
                NESTERS[n % NESTERS.len()].1.repeat(n)
            ),
        ));
        for (name, opener, inner) in NESTERS {
            out.push((
                format!("dynquot-block-{name}-{n}"),
                format!(
                    "import Lean.DocString.Syntax\ndef q := `(Lean.Doc.Parser.block| {}{inner})\n",
                    opener.repeat(n)
                ),
            ));
        }
        out.push((
            format!("interp-{n}"),
            format!("def s := {}x{}\n", "s!\"{".repeat(n), "}\"".repeat(n)),
        ));
        out.push((
            format!("doc-quote-lines-{n}"),
            format!(
                "set_option doc.verso true\n/--\n{}x\n-/\ndef a := 1\n",
                (0..n)
                    .map(|i| format!("{}> \n", "  ".repeat(i.min(40))))
                    .collect::<String>()
            ),
        ));
        out.push((
            format!("doc-list-lines-{n}"),
            format!(
                "set_option doc.verso true\n/--\n{}-/\ndef a := 1\n",
                (0..n)
                    .map(|i| format!("{}* x\n", "  ".repeat(i)))
                    .collect::<String>()
            ),
        ));
    }
    out
}

fn run_cases(label: &str, cases: &[(String, String)], skip: &[(usize, &str)]) -> Report {
    let started = Instant::now();
    let mut failures = Vec::new();
    let mut slowest: Option<(usize, Duration, String)> = None;
    let mut runs = 0usize;
    for (pos, (name, text)) in cases.iter().enumerate() {
        if let Some((_, needle)) = skip.iter().find(|(p, _)| *p == pos) {
            assert!(
                name == needle,
                "the skip list is stale: case {pos} is {name:?}, expected {needle:?}"
            );
            continue;
        }
        runs += 1;
        let t0 = Instant::now();
        let run = run_one(text);
        note_slowest(&mut slowest, pos, t0.elapsed(), name);
        let detail = match run {
            Run::Ok(problems) if problems.is_empty() => continue,
            Run::Ok(problems) => format!("invariants: {}", problems.join("; ")),
            Run::Panic(m) => format!("panic: {m}"),
            Run::Hang => format!("over the bound of {BOUND:?}"),
        };
        failures.push(Failure {
            seed: label.to_owned(),
            what: name.clone(),
            detail,
            input: text.clone(),
        });
    }
    Report {
        runs,
        failures,
        elapsed: started.elapsed(),
        slowest,
        timed_out: false,
    }
}

/// The deep cases the default test does not run (position in `deep_cases`, name): each takes
/// more than 2 s alone in a debug build (a tenth of `BOUND`) and 5 to 11 s with the rest of the
/// suite running beside it.
const DEEP_SKIP: &[(usize, &str)] = &[
    // D2 (`d2_doc_role_nesting_near_and_past_the_limit`): about 2.05 s alone at every depth
    // from 159 on (the depth-40 case is fast)
    (49, "doc-role-159"),
    (86, "doc-role-161"),
    (123, "doc-role-330"),
    (160, "doc-role-2000"),
    // D1 (`d1_two_thousand_nested_list_lines`): 8 s alone for 2,000 nested list lines
    (184, "doc-list-lines-2000"),
];

/// Deep nesting of every native nesting syntax around the depth limit (160) and far past it, on
/// the 2 MiB stack: the named depth gap or a tree, never an overflow (decision N3.5).
#[test]
fn deep_native_nesting_on_a_small_stack() {
    let cases = deep_cases(&[40, 159, 161, 330, 2_000]);
    let r = run_cases("deep", &cases, DEEP_SKIP);
    report("deep", &r);
    assert_eq!(
        r.runs,
        cases.len() - DEEP_SKIP.len(),
        "the whole fixed set ran"
    );
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

/// The first inputs of the default sequence that the default driver test runs (the sequence is a
/// pure function of `SEED`: per seed the original and a truncation sweep of at most 6 cut points,
/// then 6 stacks of 1 to 3 mutations). A constant, so every machine runs the same inputs.
const DEFAULT_DRIVER_INPUTS: usize = 718;

/// Positions of the default sequence that the default driver test does not run: inputs of the
/// kind of R1 (a long run of unclosed `namespace A` lines, 3.8 s and 8.8 s alone in a debug
/// build against a bound of 20 s), kept as the ignored case `r1_default_driver_inputs_426_614`
/// (and `r1_nested_namespace_run_is_slower_than_linear`).
const DEFAULT_DRIVER_SKIP: &[(usize, &str)] = &[
    (426, r#"run@1220:"namespace A\n"x660"#),
    (614, r#"run@942:"namespace A\n"x877"#),
];

/// The hard failure of a default test: a fixed set that takes this long has hung or the machine is
/// unusable. It never ends a set early.
const DEFAULT_HARD_DEADLINE: Duration = Duration::from_secs(600);

/// The default run: the first `DEFAULT_DRIVER_INPUTS` inputs of the fixed-seed sequence.
#[test]
fn mutations_do_not_break_the_driver() {
    let r = campaign(
        1,
        6,
        6,
        3,
        Limit {
            max_inputs: DEFAULT_DRIVER_INPUTS,
            deadline: DEFAULT_HARD_DEADLINE,
            skip: DEFAULT_DRIVER_SKIP,
        },
    );
    report("default", &r);
    assert!(!r.timed_out, "the fixed set did not finish");
    assert_eq!(
        r.runs,
        DEFAULT_DRIVER_INPUTS - DEFAULT_DRIVER_SKIP.len(),
        "the whole fixed set ran"
    );
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

/// The long run: ten minutes (or `OXILEAN_MUTATION_SECONDS`) of mutations.
#[test]
#[ignore = "long: ten minutes of mutations"]
fn mutations_do_not_break_the_driver_long() {
    let seconds = std::env::var("OXILEAN_MUTATION_SECONDS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(600);
    let r = campaign(
        usize::MAX,
        3,
        200,
        6,
        Limit {
            max_inputs: usize::MAX,
            deadline: Duration::from_secs(seconds),
            skip: &[],
        },
    );
    report("long", &r);
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

/// Review tool: parses the file named by `OXILEAN_REPRO` (and, with `OXILEAN_REPRO_PREFIX` /
/// `OXILEAN_REPRO_UNIT`, a prefix followed by `OXILEAN_REPRO_N` copies of the unit) and prints the
/// time. Not a check.
#[test]
#[ignore = "review tool: reads OXILEAN_REPRO*"]
fn repro_timing() {
    let text = if let Ok(p) = std::env::var("OXILEAN_REPRO") {
        std::fs::read_to_string(p).expect("readable repro file")
    } else {
        let prefix = std::env::var("OXILEAN_REPRO_PREFIX").unwrap_or_default();
        let unit = std::env::var("OXILEAN_REPRO_UNIT").unwrap_or_default();
        let n: usize = std::env::var("OXILEAN_REPRO_N")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(1);
        let suffix = std::env::var("OXILEAN_REPRO_SUFFIX").unwrap_or_default();
        format!("{prefix}{}{suffix}", unit.repeat(n))
    };
    if std::env::var_os("OXILEAN_REPRO_SHOW").is_some() {
        let out = frontend().parse_file(&text, &FileConfig::plain("Mutated.lean"));
        for (i, c) in out.commands.iter().enumerate() {
            println!(
                "show: command {i}: ends {} range {:?}",
                c.output.state.pos.byte_idx(),
                c.range.map(|(a, b)| (a.byte_idx(), b.byte_idx()))
            );
            for m in c.output.messages.iter().chain(&c.effect_messages) {
                println!(
                    "show:   message pos {} end {:?}: {}",
                    m.pos.byte_idx(),
                    m.end_pos.map(|e| e.byte_idx()),
                    format!("{m:?}").chars().take(160).collect::<String>()
                );
            }
        }
    }
    let t = Instant::now();
    let run = run_one(&text);
    println!(
        "repro: {} bytes, {:?}, {:?}",
        text.len(),
        t.elapsed(),
        match &run {
            Run::Ok(p) => format!("ok {p:?}"),
            Run::Panic(m) => format!("panic {m}"),
            Run::Hang => "hang".to_owned(),
        }
    );
}

/// Finding H1 (w10-review): a run of `$(` is exponential in the parse (about x1.9 per `$(` in a
/// debug build: 10 of them 10 s, 12 of them over 20 s). Real Lean v4.37.0-rc1 does the same
/// (`$(` x 10 alone in a file did not finish in five CPU minutes; x 5 gives the parse error at
/// once), so this is Lean's behaviour, not a deviation of the port; it stays a case for whoever
/// gives the infoview / LSP a time budget.
#[test]
#[ignore = "H1: `$(` runs are exponential (as in real Lean)"]
fn h1_dollar_paren_run_is_exponential() {
    let text = "def s0".to_owned() + &"$(".repeat(14) + "2 := 1\n";
    assert!(
        matches!(run_one(&text), Run::Ok(ref p) if p.is_empty()),
        "bounded and sound"
    );
}

/// **R1** (found by the long run on the release candidate of 0.1.7, which has the frontend of
/// W11 and the review's tree did not: `w9c_e22_layout_errors` with a run of 1,084 `namespace A`
/// lines inserted, over the bound of 20 s): a run of unclosed `namespace A` lines costs more
/// than linear time. Debug build, machine under load, `repro_timing` with the unit
/// `namespace A\n`: 250 lines 1.4 s, 500 lines 2.8 s, 1,000 lines 14.3 s (12,000 bytes; the
/// failing mutant 18.2 s). Real files nest a few levels. Not of the kind fixed before the
/// release (a time cost on odd text, like M1 of the review: a consumer needs a time budget); it
/// stays a named case.
#[test]
#[ignore = "R1: a run of unclosed `namespace A` lines is slower than linear"]
fn r1_nested_namespace_run_is_slower_than_linear() {
    let text = "namespace A\n".repeat(2000) + "def a := 1\n";
    assert!(
        matches!(run_one(&text), Run::Ok(ref p) if p.is_empty()),
        "bounded and sound"
    );
}

/// **R1, instances in the default sequence**: the two inputs of the default driver sequence that
/// the default test skips (positions 426 and 614: a run of 660 and of 877 unclosed `namespace A`
/// lines inserted into two study fixtures; 3.8 s and 8.8 s alone, debug build). Runs exactly
/// those two inputs of the sequence.
#[test]
#[ignore = "R1: two inputs of the default driver sequence (426, 614) with long `namespace A` runs"]
fn r1_default_driver_inputs_426_614() {
    let keep = [426usize, 614];
    let skip: Vec<(usize, &'static str)> = (0..=614)
        .filter(|p| !keep.contains(p))
        .map(|p| (p, ""))
        .collect();
    let r = campaign(
        1,
        6,
        6,
        3,
        Limit {
            max_inputs: 615,
            deadline: Duration::from_secs(600),
            skip: Box::leak(skip.into_boxed_slice()),
        },
    );
    report("r1-default", &r);
    assert_eq!(r.runs, keep.len());
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

/// **D2** (found while fixing the size of the default tests): a Verso doc comment holding a run
/// of `{r}[` openers (`doc-role-N`) costs about 2.05 s alone in a debug build for N = 159, 161,
/// 330 and 2,000 alike (the depth limit of 160 caps it; N = 40 is well under 2 s), and 5 to 11 s
/// with the crate's other tests running beside it, against the bound of 20 s. The quotation
/// form (`quot-role-N`) takes about a second. Time cost on odd text, not an overflow or a wrong
/// tree; the default `deep_native_nesting_on_a_small_stack` skips the four cases.
#[test]
#[ignore = "D2: `{r}[` runs near and past the depth limit take about 2 s each in a debug build"]
fn d2_doc_role_nesting_near_and_past_the_limit() {
    let cases: Vec<(String, String)> = deep_cases(&[159, 161, 330, 2_000])
        .into_iter()
        .filter(|(name, _)| name.starts_with("doc-role-"))
        .collect();
    assert_eq!(cases.len(), 4);
    let r = run_cases("d2", &cases, &[]);
    report("d2", &r);
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

/// **D1** (found while fixing the size of the default tests): the deepest case of
/// `deep_cases`, 2,000 nested list lines (`doc-list-lines-2000`, 4 MB of indentation), takes
/// 8 s alone in a debug build (the depth 330 case is well under 2 s). Time cost on a case that no
/// editor produces; the default `deep_native_nesting_on_a_small_stack` skips it.
#[test]
#[ignore = "D1: 2,000 nested list lines take 8 s in a debug build"]
fn d1_two_thousand_nested_list_lines() {
    let cases = deep_cases(&[2_000]);
    let case: Vec<(String, String)> = cases
        .into_iter()
        .filter(|(name, _)| name == "doc-list-lines-2000")
        .collect();
    assert_eq!(case.len(), 1);
    let r = run_cases("d1", &case, &[]);
    report("d1", &r);
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

// ---------------------------------------------------------------------------------------------
// The natives the toolchain frontend does not reach (they belong to Mathlib / ProofWidgets
// imports): `html` content and the `crossref` identifier parsers, run directly through
// `run_parser_fn` on mutated text, on a 2 MiB thread, as the driver test above.
// ---------------------------------------------------------------------------------------------

const HTML_SEEDS: &[&str] = &[
    "<a href=\"x\">text</a>",
    "<div class=\"a b\"><p>one <b>two</b> three</p><br/></div>",
    "<!-- a comment --><ul><li>1</li><li>{x}</li></ul>",
    "<a b=\"c\" d={e}>{ f g }</a> trailing",
    "<x-y.z:w>é€𝔸</x-y.z:w>",
    "<a><b><c></c></b></a>",
    "<p>$(x) and {1 + 2} <i/></p>",
];

const ID_SEEDS: &[&str] = &[
    "0A1B", "Q42", "A123456", "1.2.3", "2.11.4", "2.1/E1", "7.1.1", "ABCD", "x", "12345", "Q",
    "A12345", "A1234567", "4.1.2", "0.0", "1/2",
];

/// One run of a parser function on `text`: no panic, no overrun of the position, bounded time.
fn run_direct(f: &oxilean_syntax::parser::ParserFn, text: &str) -> Run {
    use oxilean_syntax::engine::core_env::core_engine;
    use oxilean_syntax::parser::{run_parser_fn, InputContext, ParserModuleContext, ParserState};
    install_hook();
    static ENGINE: OnceLock<Arc<oxilean_syntax::engine::core_env::CoreEngine>> = OnceLock::new();
    let engine = ENGINE
        .get_or_init(|| Arc::new(core_engine().expect("the shipped grammar")))
        .clone();
    let f = f.clone();
    let owned = text.to_owned();
    let (tx, rx) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name("robust-mutation".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            let result = catch_unwind(AssertUnwindSafe(|| {
                let mut s = ParserState::new(&owned, BytePos::new(0));
                run_parser_fn(
                    &f,
                    InputContext::new(&owned, "<input>"),
                    ParserModuleContext::new(Arc::new(engine.env.clone())),
                    engine.env.state.token_table(),
                    &mut s,
                );
                let mut bad = Vec::new();
                let p = s.pos.byte_idx();
                if p > owned.len() + 1 || (p < owned.len() && !owned.is_char_boundary(p)) {
                    bad.push(format!("position {p} (len {})", owned.len()));
                }
                bad
            }));
            let _ = tx.send(result);
        });
    let Ok(handle) = spawned else {
        return Run::Panic("could not spawn the worker thread".to_owned());
    };
    match rx.recv_timeout(BOUND) {
        Ok(Ok(problems)) => {
            let _ = handle.join();
            Run::Ok(problems)
        }
        Ok(Err(payload)) => {
            let _ = handle.join();
            let hooked = last_panic().lock().ok().and_then(|mut s| s.take());
            let text = payload
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                .unwrap_or_default();
            Run::Panic(hooked.unwrap_or(text))
        }
        Err(_) => Run::Hang,
    }
}

/// A `crossref` identifier parser as the module exports it.
type IdFn = fn(
    &oxilean_syntax::name::Name,
    &oxilean_syntax::parser::ParserContext,
    &mut oxilean_syntax::parser::ParserState,
);

/// Mutations of the direct seeds for every parser function, `per_seed` stacked mutations each.
fn direct_campaign(per_seed: usize, deadline: Duration) -> Report {
    use oxilean_syntax::name::Name;
    use oxilean_syntax::native::crossref::{
        dlmf_id_fn, jsx_text_body_fn, lmfdb_id_fn, oeis_id_fn, pibase_id_fn, stacks_tag_fn,
        wikidata_id_fn,
    };
    use oxilean_syntax::native::html::parsers::content_fn;
    let started = Instant::now();
    let mut rng = XorShift(SEED ^ 0xD1EC7);
    let mut failures = Vec::new();
    let mut runs = 0usize;
    let mut slowest: Option<(usize, Duration, String)> = None;
    let mut timed_out = false;
    let mut targets: Vec<(&str, oxilean_syntax::parser::ParserFn, &[&str])> = Vec::new();
    targets.push((
        "html content",
        content_fn().expect("content parser"),
        HTML_SEEDS,
    ));
    let ids: [(&str, IdFn); 7] = [
        ("stacksTag", stacks_tag_fn),
        ("wikidataId", wikidata_id_fn),
        ("lmfdbId", lmfdb_id_fn),
        ("pibaseId", pibase_id_fn),
        ("dlmfId", dlmf_id_fn),
        ("oeisId", oeis_id_fn),
        ("jsxText", jsx_text_body_fn),
    ];
    for (name, f) in ids {
        let kind = Name::dotted(name);
        let wrapped: oxilean_syntax::parser::ParserFn = Arc::new(
            move |c: &oxilean_syntax::parser::ParserContext,
                  s: &mut oxilean_syntax::parser::ParserState| f(&kind, c, s),
        );
        targets.push((name, wrapped, ID_SEEDS));
    }
    'outer: for (name, f, seeds) in &targets {
        for seed in *seeds {
            let mut candidates: Vec<(String, String)> =
                vec![("original".to_owned(), (*seed).to_owned())];
            for p in (0..=seed.len()).filter(|&i| seed.is_char_boundary(i)) {
                candidates.push((format!("truncate@{p}"), seed[..p].to_owned()));
            }
            for _ in 0..per_seed {
                let mut input = (*seed).to_owned();
                let mut what = Vec::new();
                for _ in 0..1 + rng.below(4) {
                    let (w, next) = mutate(&mut rng, &input);
                    what.push(w);
                    input = next;
                }
                candidates.push((what.join(" + "), input));
            }
            for (what, input) in candidates {
                if started.elapsed() > deadline {
                    timed_out = true;
                    break 'outer;
                }
                if failures.len() > 8 {
                    break 'outer;
                }
                let t0 = Instant::now();
                let run = run_direct(f, &input);
                note_slowest(&mut slowest, runs, t0.elapsed(), &format!("{name} {what}"));
                runs += 1;
                let detail = match run {
                    Run::Ok(p) if p.is_empty() => continue,
                    Run::Ok(p) => format!("invariants: {}", p.join("; ")),
                    Run::Panic(m) => format!("panic: {m}"),
                    Run::Hang => format!("over the bound of {BOUND:?}"),
                };
                failures.push(Failure {
                    seed: (*name).to_owned(),
                    what,
                    detail,
                    input,
                });
            }
        }
    }
    Report {
        runs,
        failures,
        elapsed: started.elapsed(),
        slowest,
        timed_out,
    }
}

/// The natives behind the driver's reach, run directly: the default size. The set is fixed by
/// `per_seed` (the truncations and the 40 mutations of every seed); the deadline is only the hard
/// failure `DEFAULT_HARD_DEADLINE`.
#[test]
fn direct_natives_survive_mutations() {
    let r = direct_campaign(40, DEFAULT_HARD_DEADLINE);
    report("direct", &r);
    assert!(!r.timed_out, "the fixed set did not finish");
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

/// The same, with far more mutations per seed.
#[test]
#[ignore = "long: direct natives, many mutations"]
fn direct_natives_survive_mutations_long() {
    let r = direct_campaign(4_000, Duration::from_secs(300));
    report("direct-long", &r);
    assert!(r.failures.is_empty(), "{} failures", r.failures.len());
}

/// The first inputs of the scope battery's fixed-seed shuffled sequence that the test runs (every
/// machine runs the same ones).
const SCOPE_INPUTS: usize = 664;

/// The scope commands in broken and odd forms: the driver's own consistency check
/// (`debug_assert_eq!` in `Frontend::effect`: the parser stack's active namespaces equal the
/// scope tracker's, level by level) is live in a debug build, so any input that breaks it panics
/// here. Every combination of up to three of the lines below is parsed.
#[test]
fn scope_commands_in_odd_forms_keep_the_stack_invariant() {
    let lines: &[&str] = &[
        "namespace A",
        "namespace A.B",
        "namespace",
        "namespace .",
        "namespace A.",
        "namespace _root_.A",
        "namespace «»",
        "namespace 1",
        "section",
        "section S",
        "section S.T",
        "section 1",
        "section _root_",
        "end",
        "end A",
        "end B",
        "end A.B",
        "end S",
        "end _root_",
        "open A",
        "open A B",
        "open A in",
        "open A (x)",
        "open A hiding x",
        "open A renaming x → y",
        "open _root_.A",
        "open",
        "open scoped A",
        "export A (x)",
        "namespace A\nopen B",
        "variable (x : Nat)",
        "variable",
        "universe u",
        "set_option pp.all true in",
        "set_option pp.all true",
        "omit",
        "include x",
        "public section",
        "noncomputable section",
        "@[simp] section",
        "private namespace A",
        "mutual",
        "end mutual",
        "open Nat in\nsection",
        "namespace Nat\nopen Foo (bar)",
        "end Nat",
        "open Lean Elab Term Meta",
        "scoped notation \"§\" => 5",
        "local notation \"¶\" => 6",
        "notation \"∮\" => 7",
        "section\nsection\nsection",
        "end\nend\nend\nend",
        "namespace A.B.C\nend A.B.C",
        "namespace A.B.C\nend C",
    ];
    let mut inputs = Vec::new();
    for a in lines {
        inputs.push(((*a).to_owned(), format!("{a}\n")));
        for b in lines {
            inputs.push(((*a).to_owned() + " ; " + b, format!("{a}\n{b}\n")));
        }
    }
    for a in lines.iter().step_by(3) {
        for b in lines.iter().step_by(2) {
            for c in lines.iter().step_by(2) {
                inputs.push((
                    format!("{a} ; {b} ; {c}"),
                    format!("{a}\n{b}\n{c}\nend\ndef z := 1\n"),
                ));
            }
        }
    }
    // a fixed-seed shuffle, so the fixed prefix samples every kind of line
    let mut rng = XorShift(SEED ^ 0x5C09E);
    for i in (1..inputs.len()).rev() {
        let j = rng.below(i + 1);
        inputs.swap(i, j);
    }
    assert!(
        inputs.len() >= SCOPE_INPUTS,
        "the shuffled sequence has {} inputs, fewer than the fixed set of {SCOPE_INPUTS}",
        inputs.len()
    );
    let started = Instant::now();
    let mut failures: Vec<String> = Vec::new();
    let mut done = 0usize;
    let mut slowest: Option<(usize, Duration, String)> = None;
    for (pos, (what, text)) in inputs.iter().take(SCOPE_INPUTS).enumerate() {
        if started.elapsed() > DEFAULT_HARD_DEADLINE {
            failures.push("the fixed set did not finish".to_owned());
            break;
        }
        done += 1;
        let t0 = Instant::now();
        let run = run_one(text);
        note_slowest(&mut slowest, pos, t0.elapsed(), what);
        match run {
            Run::Ok(p) if p.is_empty() => {}
            Run::Ok(p) => failures.push(format!("{what:?}: invariants {p:?}")),
            Run::Panic(m) => failures.push(format!("{what:?}: panic {m}")),
            Run::Hang => failures.push(format!("{what:?}: over the bound")),
        }
        if failures.len() > 10 {
            break;
        }
    }
    eprintln!(
        "scope battery: {done} of {} inputs in {:.1} s, {} failures",
        inputs.len(),
        started.elapsed().as_secs_f64(),
        failures.len()
    );
    if let Some((pos, t, what)) = &slowest {
        eprintln!(
            "  slowest input: #{pos} {:.2} s ({what:?})",
            t.as_secs_f64()
        );
    }
    for f in &failures {
        eprintln!("  {f}");
    }
    assert!(failures.is_empty(), "{} failures", failures.len());
}
