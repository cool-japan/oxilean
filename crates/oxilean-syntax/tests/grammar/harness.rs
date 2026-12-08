//! **The measuring harness** of gate 1: (stripper, computation) → table.
//!
//! The text of the measured layer goes through the stripper before the loader sees it; the
//! stored values are read from the original text. The harness checks the text given to the
//! loader: if a parser line still carries one of the computed fields, the run is reported as
//! **BYPASSED** (gate 4: a computation could have copied them).

use oxilean_syntax::engine::EngineAlgebra;
use oxilean_syntax::grammar::{
    Compiler, FirstTokensRecord, Grammar, GrammarLayer, InfoAlgebra, LayerKind, ParserEntry,
    ParserSummary,
};
use oxilean_syntax::name::Name;
use oxilean_syntax::parser::{FirstTokens, ParserInfo};
use serde_json::Value;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

/// The fields of a parser record that the compiler computes.
pub const COMPUTED_FIELDS: [&str; 4] = ["first_tokens", "filed", "tokens", "first_tokens_eval"];

/// The compiler the gate measures with.
pub type InfoCompiler = Compiler<InfoAlgebra, Arc<Grammar>>;

/// A computation: the values of one parser record. It is given the compiler, the loaded entry
/// and the line of JSON the loader was given for it.
pub type Compute<'a> = &'a dyn Fn(&InfoCompiler, &ParserEntry, &Value) -> Result<Values, String>;

/// The values compared for one record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Values {
    /// First tokens, Lean's list.
    pub first_tokens: FirstTokens,
    /// `tokens` or `any`.
    pub filed: String,
    /// Collected tokens, in Lean's `collectTokens []` order, duplicates kept.
    pub tokens: Vec<String>,
}

impl Values {
    /// The values of a computed parser information.
    pub fn of(info: &ParserInfo) -> Values {
        Values {
            first_tokens: info.first_tokens.clone(),
            filed: ParserSummary::of(info).filed().to_owned(),
            tokens: info.tokens().iter().map(|t| t.to_string()).collect(),
        }
    }

    fn token_set(&self) -> BTreeSet<&str> {
        self.tokens.iter().map(String::as_str).collect()
    }

    /// Equality of all three, tokens as lists.
    pub fn same(&self, other: &Values) -> bool {
        self.first_tokens == other.first_tokens
            && self.filed == other.filed
            && self.tokens == other.tokens
    }

    /// The values stored in a dump line (`None` when a field is absent).
    pub fn stored(line: &Value) -> Option<Values> {
        let first: FirstTokensRecord = serde_json::from_value(line.get("first_tokens")?.clone())
            .expect("first_tokens of a parser line");
        Some(Values {
            first_tokens: FirstTokens::from(&first),
            filed: line.get("filed")?.as_str()?.to_owned(),
            tokens: line
                .get("tokens")?
                .as_array()?
                .iter()
                .filter_map(|t| t.as_str().map(str::to_owned))
                .collect(),
        })
    }
}

/// The computation of the gate: compile the record's tree with the information algebra.
pub fn compute(
    compiler: &InfoCompiler,
    entry: &ParserEntry,
    _line: &Value,
) -> Result<Values, String> {
    compiler
        .compile_tree(&entry.tree)
        .map(|info| Values::of(&info))
        .map_err(|e| e.to_string())
}

/// The compiler of the engine (phase 3a): the same grammar, the engine algebra.
pub type EngineCompiler = Compiler<EngineAlgebra, Arc<Grammar>>;

thread_local! {
    /// The engine compiler of the grammar measured last (one per grammar, as the information
    /// compiler of [`measure`]).
    static ENGINE: RefCell<Option<EngineCompiler>> = const { RefCell::new(None) };
}

/// The engine compiler of `grammar` (made when the grammar changes).
fn engine_compiler(grammar: &Arc<Grammar>) -> EngineCompiler {
    ENGINE.with(|cell| {
        let mut cell = cell.borrow_mut();
        match cell.as_ref() {
            Some(compiler) if Arc::ptr_eq(compiler.source(), grammar) => compiler.clone(),
            _ => {
                let compiler = Compiler::new(EngineAlgebra, grammar.clone());
                *cell = Some(compiler.clone());
                compiler
            }
        }
    })
}

/// The computation of gate G-b of phase 3a: compile the record's tree with the **engine**
/// algebra (whose parsers carry the information the engine computes alongside its functions)
/// and, independently, with the information algebra; the two must agree on every record
/// (otherwise the record is reported as a disagreement), and the gate compares the engine's
/// values with the stored ones.
pub fn compute_engine(
    compiler: &InfoCompiler,
    entry: &ParserEntry,
    line: &Value,
) -> Result<Values, String> {
    let engine = engine_compiler(compiler.source());
    let ours = engine
        .compile_tree(&entry.tree)
        .map(|parser| Values::of(&parser.info))
        .map_err(|e| e.to_string())?;
    let info = compute(compiler, entry, line)?;
    if ours.same(&info) {
        Ok(ours)
    } else {
        Err(format!(
            "the engine algebra and the information algebra disagree: {}",
            describe(&info, &ours)
        ))
    }
}

/// Removes the computed fields from every parser line.
pub fn strip(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let mut record: Value = serde_json::from_str(line).expect("a dump line");
        if record.get("type").and_then(Value::as_str) == Some("parser") {
            if let Some(object) = record.as_object_mut() {
                for field in COMPUTED_FIELDS {
                    object.remove(field);
                }
            }
            out.push_str(&serde_json::to_string(&record).expect("a dump line"));
        } else {
            out.push_str(line);
        }
        out.push('\n');
    }
    out
}

/// The stripper that does nothing (for the bypass test).
pub fn no_strip(text: &str) -> String {
    text.to_owned()
}

/// One group's table and details.
#[derive(Clone, Debug, Default)]
pub struct Report {
    /// The group.
    pub group: String,
    /// Parser records measured (all records of the layer).
    pub records: usize,
    /// Values equal.
    pub equal: usize,
    /// Values different (or not computable).
    pub different: usize,
    /// Among `different`: records that could not be compiled.
    pub errors: usize,
    /// Computed fields found in the text given to the loader (non-empty = BYPASSED).
    pub bypassed: BTreeSet<String>,
    /// One line per different record: `cat \t decl \t what`.
    pub diffs: Vec<String>,
    /// Counts of compile errors by message head.
    pub error_kinds: BTreeMap<String, usize>,
}

impl Report {
    /// The table row.
    pub fn row(&self) -> String {
        let verdict = if self.bypassed.is_empty() {
            String::new()
        } else {
            format!(
                " BYPASSED (fields reached the loader: {})",
                self.bypassed.iter().cloned().collect::<Vec<_>>().join(", ")
            )
        };
        format!(
            "| {} | {} | {} | {} | {} |{verdict}",
            self.group, self.records, self.equal, self.different, self.errors
        )
    }
}

/// The header of the table.
pub const TABLE_HEADER: &str =
    "| group | records | equal | different | of which not compiled |\n|---|---|---|---|---|";

/// What to measure.
pub struct Group<'a> {
    /// Its name in the table.
    pub name: &'a str,
    /// The layers below, already loaded.
    pub lower: &'a [Arc<GrammarLayer>],
    /// The kind of the measured layer.
    pub kind: LayerKind,
    /// The original text of the measured dump file.
    pub text: &'a str,
    /// Further text loaded into the same layer (its side files).
    pub extra: &'a str,
}

fn describe(stored: &Values, computed: &Values) -> String {
    let mut parts = Vec::new();
    if stored.first_tokens != computed.first_tokens {
        parts.push(format!(
            "first_tokens stored {} computed {}",
            stored.first_tokens, computed.first_tokens
        ));
    }
    if stored.filed != computed.filed {
        parts.push(format!(
            "filed stored {} computed {}",
            stored.filed, computed.filed
        ));
    }
    let (a, b) = (stored.token_set(), computed.token_set());
    if a != b {
        let missing: Vec<_> = a.difference(&b).collect();
        let extra: Vec<_> = b.difference(&a).collect();
        parts.push(format!("tokens missing {missing:?} extra {extra:?}"));
    } else if stored.tokens != computed.tokens {
        parts.push(format!(
            "tokens order stored {:?} computed {:?}",
            stored.tokens, computed.tokens
        ));
    }
    parts.join("; ")
}

/// Measures one group.
pub fn measure(
    group: &Group<'_>,
    stripper: &dyn Fn(&str) -> String,
    computation: Compute<'_>,
) -> Report {
    let loader_text = stripper(group.text);
    let mut report = Report {
        group: group.name.to_owned(),
        ..Report::default()
    };
    // Keys are names (a name may be written as a string or as an array of components).
    let key_of = |v: &Value, k: &str| -> Name {
        serde_json::from_value(v.get(k).cloned().unwrap_or(Value::Null)).expect("a name")
    };
    let mut loader_lines: HashMap<(Name, Name), Value> = HashMap::new();
    for line in loader_text.lines().filter(|l| !l.trim().is_empty()) {
        let record: Value = serde_json::from_str(line).expect("a dump line");
        if record.get("type").and_then(Value::as_str) != Some("parser") {
            continue;
        }
        for field in COMPUTED_FIELDS {
            if record.get(field).is_some() {
                report.bypassed.insert(field.to_owned());
            }
        }
        loader_lines
            .entry((key_of(&record, "cat"), key_of(&record, "decl")))
            .or_insert(record);
    }
    let mut stored: HashMap<(Name, Name), Values> = HashMap::new();
    for line in group.text.lines().filter(|l| !l.trim().is_empty()) {
        let record: Value = serde_json::from_str(line).expect("a dump line");
        if record.get("type").and_then(Value::as_str) == Some("parser") {
            if let Some(values) = Values::stored(&record) {
                stored
                    .entry((key_of(&record, "cat"), key_of(&record, "decl")))
                    .or_insert(values);
            }
        }
    }
    let mut layer = GrammarLayer::parse(group.kind, &loader_text).expect("the layer loads");
    layer.add_text(group.extra).expect("the extra text loads");
    let mut grammar = Grammar::new();
    for lower in group.lower {
        grammar.push_shared(lower.clone());
    }
    let entries: Vec<ParserEntry> = layer.parsers().to_vec();
    grammar.push(layer);
    let grammar = Arc::new(grammar);
    let compiler = Compiler::new(InfoAlgebra, grammar.clone());
    let empty = Value::Null;
    for entry in &entries {
        report.records += 1;
        let key = (entry.cat.clone(), entry.decl.clone());
        let line = loader_lines.get(&key).unwrap_or(&empty);
        let result = computation(&compiler, entry, line);
        let verdict = match (&result, stored.get(&key)) {
            (Ok(computed), Some(stored)) if computed.same(stored) => Ok(()),
            (Ok(computed), Some(stored)) => Err(describe(stored, computed)),
            (Ok(_), None) => Err("no stored values".to_owned()),
            (Err(error), _) => {
                report.errors += 1;
                let head: String = error
                    .split(": ")
                    .last()
                    .unwrap_or(error)
                    .chars()
                    .take(120)
                    .collect();
                *report.error_kinds.entry(head).or_default() += 1;
                Err(format!("error: {error}"))
            }
        };
        match verdict {
            Ok(()) => report.equal += 1,
            Err(why) => {
                report.different += 1;
                report.diffs.push(format!("{}\t{}\t{why}", key.0, key.1));
            }
        }
    }
    report
}
