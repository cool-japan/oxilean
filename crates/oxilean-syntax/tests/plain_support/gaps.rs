//! The helpers of the tests that hold a named gap at a command or at the header, over modules
//! made by the port, against the errors of real Lean (`tests/frontend_macro_code_lean.rs`,
//! `tests/frontend_rule_attributes_lean.rs`).

use super::{check_status, dir, read, Expected};
use oxilean_syntax::api::Severity;
use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::{FileConfig, FileOutput, Frontend};
use oxilean_syntax::name::Name;

/// Where the first gap of a file stands.
#[derive(Clone, Copy)]
pub enum At {
    /// At the command whose source starts with the text: the attribute.
    Command(&'static str),
    /// At the header: the module whose attribute it is.
    Header(&'static str),
}

pub fn parse(frontend: &Frontend, name: &str, text: &str) -> FileOutput {
    let mut config = FileConfig::plain(&format!("{name}.lean"));
    config.main_module = Name::dotted(name);
    frontend.parse_file(text, &config)
}

/// The first gap of `run` against `at`, its cause naming every word.
pub fn check_gap(
    id: &str,
    run: &FileOutput,
    text: &str,
    at: At,
    words: &'static [&str],
) -> Vec<String> {
    let mut out = Vec::new();
    match at {
        At::Command(prefix) => {
            check_status(id, run, text, Expected::GapAt(prefix, words), &mut out);
        }
        At::Header(module) => {
            let gap = run.header.after.unknown.as_ref();
            let module = format!("module: `{module} ");
            let ok = gap.is_some_and(|g| {
                let cause = format!("{:?}", g.cause);
                g.command_index.is_none()
                    && cause.contains(&module)
                    && words.iter().all(|w| cause.contains(w))
            });
            if !ok {
                out.push(format!(
                    "{id}: expected the header's gap of {module}, ours {gap:?}"
                ));
            }
        }
    }
    out
}

/// The summaries of the modules, each made over the earlier ones, by the shipped driver (with
/// the fault of `frontend_of`).
pub fn summaries_of(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
    modules: &[(&str, String)],
) -> Vec<ModuleSummary> {
    let mut summaries: Vec<ModuleSummary> = Vec::new();
    for (name, text) in modules {
        let run = parse(&frontend_of(summaries.clone()), name, text);
        summaries.push(ModuleSummary::of_run(&run));
    }
    summaries
}

pub fn sources(modules: &[&'static str]) -> Vec<(&'static str, String)> {
    modules
        .iter()
        .map(|m| (*m, read(&dir().join("src").join(format!("{m}.lean")))))
        .collect()
}

/// Lean's error lines of `lean/{id}.txt`: place and text.
pub fn lean_errors(id: &str) -> Vec<(String, String)> {
    let file = format!("{id}.lean:");
    read(&dir().join("lean").join(format!("{id}.txt")))
        .lines()
        .filter_map(|l| {
            let (at, text) = l.strip_prefix(&file)?.split_once(": error: ")?;
            Some((at.to_owned(), text.to_owned()))
        })
        .collect()
}

/// [`lean_errors`] with those Lean gives an error code (`error(lean.unknownIdentifier): ..`).
pub fn lean_errors_and_coded(id: &str) -> Vec<(String, String)> {
    let file = format!("{id}.lean:");
    read(&dir().join("lean").join(format!("{id}.txt")))
        .lines()
        .filter_map(|l| {
            let (at, rest) = l.strip_prefix(&file)?.split_once(": error")?;
            let (code, text) = rest.split_once(": ")?;
            let coded = code.starts_with('(') && code.ends_with(')');
            (code.is_empty() || coded).then(|| (at.to_owned(), text.to_owned()))
        })
        .collect()
}

/// The errors of a run of the port: place and text.
pub fn port_errors(run: &FileOutput) -> Vec<(String, String)> {
    run.commands
        .iter()
        .flat_map(|c| c.output.messages.iter().chain(&c.effect_messages))
        .filter(|m| m.severity == Severity::Error)
        .map(|m| {
            let at = format!("{}:{}", m.position.line, m.position.column);
            (at, m.data.to_string())
        })
        .collect()
}
