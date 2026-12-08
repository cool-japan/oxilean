//! **Gate G-A1 of wave W11** (step S1): the state after a header that imports toolchain modules,
//! [`HeaderState::build`], against real Lean on header probes written for it.
//!
//! Fixtures (`tests/fixtures/frontend/header/`):
//! * `src/<probe>.lean`: 16 header shapes (design W11, M3: P01 empty file, P02 `prelude`, P03
//!   `prelude import Init.Prelude`, P04 `import Init`, P05 `import Std.Data.HashMap`, P06 the same
//!   in a `module`, P07 `public import`, P08 `import all`, P09 `meta import Lean.Elab.Command`,
//!   P10 `import Lean`, P11 `import Lake`, P12 `public import Lean.Elab.Command` with `import
//!   Std.Data.TreeMap`, P13 an unknown module, P14 `import Std.Tactic.BVDecide`, P15 `import
//!   Lean.Elab.Command`; and P16 `import Init.Nope`, a module of a known root without an
//!   `.olean`), each as a file that is not a `module` (`_plain`) and as a `module` (`_mod`); `p06_plain` is `p05_plain` and is not repeated. The `_plain` forms of P07 to P09
//!   write the module-system keywords without `module` (Lean's header errors).
//! * `out/<probe>.out`: real Lean's answer, printed by `header_state.lean` (`lean --run
//!   header_state.lean src/<probe>.lean`: `parseHeader` and `processHeader` as the command-line
//!   frontend runs them): the header messages, every module of `env.header.modules` with
//!   `hasData`, `importAll`, `isExported`, `irPhases`, the categories, the token table and every
//!   category's kinds.
//! * `gold/<probe>.jsonl` with `gold/_tokensets`, `_allkindsets`, `_kindsets`: the header record
//!   `goldparse` (gold-tools-v2, as for the gold dump) wrote for the same file; the test checks
//!   that both producers of real Lean agree on the sets and the import failure.
//!
//! The gate compares, per probe: the header messages (severity, position, first line), the
//! module order with its flags, the categories, the token table and the kinds. Expected (written
//! before the first run, `w11-s1.PROGRESS.md`): every probe equal. The regeneration test reruns
//! real Lean on every probe when `OXILEAN_LEAN_BIN` is set (one process per file, a few seconds
//! each) and requires exactly the recorded output.
//!
//! With the feature `instrument-faults` the three planted faults of the gate run
//! ([`HeaderFault`]): each must make the probes it names differ.

mod common;

use common::fixtures_dir;
use oxilean_syntax::api::{CommandParser, Severity};
use oxilean_syntax::engine::core_env::core_engine;
#[cfg(feature = "instrument-faults")]
use oxilean_syntax::frontend::header::HeaderFault;
use oxilean_syntax::frontend::header::HeaderState;
use oxilean_syntax::frontend::imports::HeaderSyntax;
use oxilean_syntax::frontend::toolchain::Toolchain;
use oxilean_syntax::module::IrPhases;
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{InputContext, ParserEnv};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;

fn dir() -> PathBuf {
    fixtures_dir().join("frontend").join("header")
}

/// The probes, sorted.
fn probes() -> Vec<String> {
    let mut out: Vec<String> = std::fs::read_dir(dir().join("src"))
        .expect("the probe sources")
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            name.strip_suffix(".lean").map(str::to_owned)
        })
        .collect();
    out.sort();
    out
}

/// A header state as `header_state.lean` prints it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Printed {
    messages: Vec<String>,
    modules: Vec<String>,
    cats: BTreeSet<String>,
    tokens: BTreeSet<String>,
    kinds: BTreeSet<String>,
}

impl Printed {
    fn parse(text: &str) -> Printed {
        let mut out = Printed::default();
        for line in text.lines() {
            let Some((tag, rest)) = line.split_once('\t') else {
                panic!("line without a tag: {line:?}");
            };
            match tag {
                "MSG" => out.messages.push(rest.to_owned()),
                "MODULE" => out.modules.push(rest.to_owned()),
                "CAT" => {
                    out.cats.insert(rest.to_owned());
                }
                "TOKEN" => {
                    out.tokens.insert(rest.to_owned());
                }
                "KIND" => {
                    out.kinds.insert(rest.to_owned());
                }
                other => panic!("unknown tag {other:?}"),
            }
        }
        out
    }

    /// The parts that differ from `other`, by name, with a sample.
    fn differences(&self, other: &Printed) -> Vec<String> {
        let mut out = Vec::new();
        if self.messages != other.messages {
            out.push(format!(
                "messages: {:?} vs {:?}",
                self.messages, other.messages
            ));
        }
        if self.modules != other.modules {
            let first = self
                .modules
                .iter()
                .zip(&other.modules)
                .position(|(a, b)| a != b)
                .unwrap_or(self.modules.len().min(other.modules.len()));
            out.push(format!(
                "modules ({} vs {}): first difference at {first}: {:?} vs {:?}",
                self.modules.len(),
                other.modules.len(),
                self.modules.get(first),
                other.modules.get(first)
            ));
        }
        let set =
            |what: &str, a: &BTreeSet<String>, b: &BTreeSet<String>, out: &mut Vec<String>| {
                if a != b {
                    let extra: Vec<&String> = a.difference(b).take(3).collect();
                    let missing: Vec<&String> = b.difference(a).take(3).collect();
                    out.push(format!(
                        "{what} ({} vs {}): extra {extra:?}, missing {missing:?}",
                        a.len(),
                        b.len()
                    ));
                }
            };
        set("categories", &self.cats, &other.cats, &mut out);
        set("tokens", &self.tokens, &other.tokens, &mut out);
        set("kinds", &self.kinds, &other.kinds, &mut out);
        out
    }
}

fn recorded(probe: &str) -> Printed {
    let path = dir().join("out").join(format!("{probe}.out"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Printed::parse(&text)
}

fn phases(p: IrPhases) -> &'static str {
    match p {
        IrPhases::All => "all",
        IrPhases::Comptime => "comptime",
        IrPhases::Runtime => "runtime",
    }
}

/// The environment's sets in the printed form.
fn sets_of(env: &dyn ParserEnv, out: &mut Printed) {
    for c in env.category_names() {
        out.cats.insert(c.to_string());
        if let Some(cat) = env.category(&c) {
            for kind in cat.kinds.iter() {
                out.kinds.insert(format!("{c}:{kind}"));
            }
        }
    }
    out.tokens = env
        .token_table()
        .values()
        .iter()
        .map(|t| t.to_string())
        .collect();
}

/// How the state is built (the gate, or one of its planted faults).
#[derive(Clone, Copy)]
enum Build {
    Port,
    #[cfg(feature = "instrument-faults")]
    Fault(HeaderFault),
}

/// Our answer for `probe`, in the printed form.
fn ours(toolchain: &Toolchain, probe: &str, how: Build) -> Printed {
    let path = dir().join("src").join(format!("{probe}.lean"));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let input = InputContext::new(&text, &format!("src/{probe}.lean"));
    let header = toolchain.frontend().parse_header(&input);
    let syntax = HeaderSyntax::read(&header.syntax);
    let main_module = Name::mk_simple("Probe");
    let state = match how {
        Build::Port => HeaderState::build(toolchain, &syntax, main_module),
        #[cfg(feature = "instrument-faults")]
        Build::Fault(fault) => {
            HeaderState::build_with_fault(toolchain, &syntax, main_module, fault)
        }
    };
    let mut out = Printed::default();
    for m in &header.messages {
        let first = m.data.lines().next().unwrap_or("");
        out.messages.push(format!(
            "{}\t{}:{}\t{first}",
            m.severity == Severity::Error,
            m.position.line,
            m.position.column
        ));
    }
    // `processHeaderCore`: the import error at the header's start position.
    let start = header.syntax.get_pos(false).unwrap_or_default();
    let position = input.file_map().to_position(start);
    for issue in &state.issues {
        out.messages.push(format!(
            "true\t{}:{}\t{}",
            position.line,
            position.column,
            issue.message()
        ));
    }
    for m in state.order.modules() {
        out.modules.push(format!(
            "{}\t{}\t{}\t{}\t{}",
            m.module,
            m.has_data,
            m.import_all,
            m.is_exported,
            phases(m.ir_phases)
        ));
    }
    sets_of(&state.env, &mut out);
    out
}

#[test]
fn every_probe_has_its_answers() {
    let probes = probes();
    assert_eq!(
        probes.len(),
        31,
        "16 shapes x 2 forms, p06_plain = p05_plain"
    );
    for probe in &probes {
        for path in [
            dir().join("out").join(format!("{probe}.out")),
            dir().join("gold").join(format!("{probe}.jsonl")),
        ] {
            assert!(path.exists(), "{} is missing", path.display());
        }
    }
}

/// A set file of the goldparse output, as a set.
fn gold_set(sub: &str, hash: &str) -> BTreeSet<String> {
    let path = dir().join("gold").join(sub).join(format!("{hash}.txt"));
    std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_two_producers_of_real_lean_agree() {
    for probe in probes() {
        let path = dir().join("gold").join(format!("{probe}.jsonl"));
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let header: serde_json::Value = serde_json::from_str(&text).expect("a JSON header record");
        let field = |k: &str| {
            header[k]
                .as_str()
                .unwrap_or_else(|| panic!("{probe}: {k}"))
                .to_owned()
        };
        let printed = recorded(&probe);
        assert_eq!(
            printed.tokens,
            gold_set("_tokensets", &field("tokenset")),
            "{probe}: tokens"
        );
        assert_eq!(
            printed.kinds,
            gold_set("_allkindsets", &field("allkindset")),
            "{probe}: kinds"
        );
        let cats: BTreeSet<String> = header["categories"]
            .as_array()
            .expect("categories")
            .iter()
            .filter_map(|c| c.as_str().map(str::to_owned))
            .collect();
        assert_eq!(printed.cats, cats, "{probe}: categories");
        let failed = header["import_failed"].as_bool().expect("import_failed");
        let errors = printed.messages.iter().any(|m| m.starts_with("true\t"));
        assert_eq!(failed, errors, "{probe}: import_failed");
    }
}

/// G-A1: every probe equal to real Lean.
#[test]
fn g_a1_every_probe_equals_real_lean() {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let mut differ = Vec::new();
    let probes = probes();
    for probe in &probes {
        let d = ours(&toolchain, probe, Build::Port).differences(&recorded(probe));
        if !d.is_empty() {
            differ.push(format!("{probe}: {}", d.join("; ")));
        }
    }
    eprintln!(
        "G-A1: {} of {} probes equal to real Lean",
        probes.len() - differ.len(),
        probes.len()
    );
    assert!(
        differ.is_empty(),
        "probes that differ:\n{}",
        differ.join("\n")
    );
}

/// The state after `import Lean, Lake` equals [`core_engine`]'s (whose table order was checked
/// against Lean's real tables by the W8 order check): token table, categories, kinds, and the
/// order of the entries (the order of the candidates).
fn lean_lake_equals_core_engine(how: Build) -> Vec<String> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    let input = InputContext::new("import Lean\nimport Lake\n", "<input>");
    let header = toolchain.frontend().parse_header(&input);
    let syntax = HeaderSyntax::read(&header.syntax);
    let state = match how {
        Build::Port => HeaderState::build(&toolchain, &syntax, Name::anonymous()),
        #[cfg(feature = "instrument-faults")]
        Build::Fault(fault) => {
            HeaderState::build_with_fault(&toolchain, &syntax, Name::anonymous(), fault)
        }
    };
    let core = core_engine().expect("the shipped grammar builds");
    let mut a = Printed::default();
    let mut b = Printed::default();
    sets_of(&state.env, &mut a);
    sets_of(&core.env, &mut b);
    let mut out = a.differences(&b);
    let order = |env: &oxilean_syntax::env::StateEnv| -> Vec<(Name, Name)> {
        env.state
            .entries()
            .map(|(_, e)| (e.cat.clone(), e.decl.clone()))
            .collect()
    };
    if order(&state.env) != order(&core.env) {
        out.push("entry order".to_owned());
    }
    out
}

#[test]
fn import_lean_lake_equals_core_engine() {
    let d = lean_lake_equals_core_engine(Build::Port);
    assert!(d.is_empty(), "{d:?}");
}

/// The regeneration: real Lean (`OXILEAN_LEAN_BIN`) on every probe prints the recorded answer.
#[test]
fn answers_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    for probe in probes() {
        let output = Command::new(&lean)
            .arg("--run")
            .arg("header_state.lean")
            .arg(format!("src/{probe}.lean"))
            .current_dir(dir())
            .output()
            .expect("the Lean binary named by OXILEAN_LEAN_BIN can be started");
        assert!(
            output.status.success(),
            "{probe}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let text = String::from_utf8(output.stdout).expect("Lean prints UTF-8");
        let path = dir().join("out").join(format!("{probe}.out"));
        let on_disk =
            std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        assert!(text == on_disk, "{probe}: real Lean's answer changed");
    }
}

/// The probes a planted fault makes differ.
#[cfg(feature = "instrument-faults")]
fn caught(fault: HeaderFault) -> Vec<String> {
    let toolchain = Toolchain::shipped().expect("the shipped toolchain builds");
    probes()
        .into_iter()
        .filter(|p| {
            !ours(&toolchain, p, Build::Fault(fault))
                .differences(&recorded(p))
                .is_empty()
        })
        .collect()
}

/// Fault (i): loading the data of every module of the order makes exactly the `module` probes
/// differ whose order holds modules without data (visited for their IR only): P14 (76 kinds of
/// modules below private imports of `Std.Tactic.BVDecide`) and P09 (`meta import`). In P15's
/// `module` form the two `Std.Time` kinds come from modules the order does not visit at all
/// (`needsData` and `needsIR` both false), which the fault cannot load.
#[cfg(feature = "instrument-faults")]
#[test]
fn fault_ignore_has_data_is_caught() {
    let differ = caught(HeaderFault::IgnoreHasData);
    eprintln!("IgnoreHasData: {differ:?}");
    assert_eq!(differ, ["p09_mod", "p14_mod"]);
}

/// Fault (ii): the builtin part only with imports makes the `prelude` probes without imports
/// differ.
#[cfg(feature = "instrument-faults")]
#[test]
fn fault_builtin_only_with_imports_is_caught() {
    let differ = caught(HeaderFault::BuiltinOnlyWithImports);
    eprintln!("BuiltinOnlyWithImports: {differ:?}");
    assert_eq!(differ, ["p02_mod", "p02_plain"]);
}

/// Fault (iii): the builtin registrations in another order (the sets are unchanged, so the probes
/// cannot see it) make the entry order after `import Lean, Lake` differ from `core_engine`'s.
#[cfg(feature = "instrument-faults")]
#[test]
fn fault_builtin_order_is_caught() {
    let d = lean_lake_equals_core_engine(Build::Fault(HeaderFault::BuiltinByFileOrder));
    assert_eq!(d, ["entry order"]);
}

#[test]
fn the_toolchain_is_shared() {
    let a = Toolchain::shipped().expect("builds");
    let b = Toolchain::shipped().expect("builds");
    assert!(Arc::ptr_eq(&a, &b));
}
