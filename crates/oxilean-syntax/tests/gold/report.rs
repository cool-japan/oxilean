//! **The expectations of the context gates** ([`super::gates::measure`]): their names
//! ([`check`], shared with the planted-fault tests, which assert by name which of them a fault
//! breaks), the counts of a pass ([`Counts`]) and the summary ([`report`]).

use super::context::Outcome;
use super::gates::{pin_classes, Causes};
use super::table::Gate;
use std::collections::BTreeMap;
use std::time::Instant;

/// The names of the expectations (the text of each [`Gate::expect`]).
pub mod check {
    /// Every command: the stand-in parser answers "not implemented".
    pub const STAND_IN: &str = "stand-in parser: not implemented (every command)";
    /// Every command: the echo self-test answers gold's tree.
    pub const ECHO: &str = "self-test echo: identical (every command)";
    /// The echo self-test with one atom changed: one difference per file.
    pub const ECHO_ONE_DIFFERENT: &str = "self-test echo with one atom changed: different";
    /// The files with exactly one difference under the changed echo.
    pub const ECHO_ONE_FILES: &str =
        "self-test echo with one atom changed: files with exactly one difference";
    /// The derived start position equals gold's.
    pub const START: &str = "start position derived == range[0]";
    /// ns / open differences outside every class.
    pub const NS_OPEN: &str = "ns/open different, in no class";
    /// Effects differences outside every class.
    pub const EFFECTS: &str = "effects different, in no class";
    /// Documentation comments whose reading is predicted.
    pub const VERSO: &str = "documentation comments predicted (Verso or plain)";
    /// Documentation comments predicted wrongly.
    pub const VERSO_WRONG: &str = "documentation comments predicted wrongly";
    /// Choice nodes predicted.
    pub const CHOICES: &str = "choices predicted";
    /// Choice nodes predicted wrongly.
    pub const CHOICES_WRONG: &str = "choices predicted wrongly";
    /// Choice nodes no category holds.
    pub const CHOICES_UNMATCHED: &str = "choices without a category holding every child";
    /// L1 (a): the token table of the snapshot handed to the parser equals gold's token set.
    pub const SNAPSHOT_TOKENS: &str =
        "commands whose snapshot token table equals gold's token set (L1 a)";
    /// L1 (a): the kind sets of the snapshot (every category; `term`) equal gold's.
    pub const SNAPSHOT_KINDS: &str =
        "commands whose snapshot kind sets equal gold's, all categories and term (L1 a)";
    /// L1 (b): no snapshot has an empty token table.
    pub const EMPTY_TOKEN_TABLE: &str = "snapshots with an empty token table (L1 b)";
    /// L1: entries whose parser could not be built.
    pub const FILING_FAILURES: &str =
        "entries whose parser could not be built (no record in the file's layers, or a record that does not compile): not filed";
    /// L1: aliases whose value does not evaluate.
    pub const ALIAS_FAILURES: &str =
        "aliases of a file's environment whose value does not evaluate (summed over the files)";
    /// L1 (e): failed scoped activations.
    pub const ACTIVATION_FAILURES: &str = "scoped activations that failed to build a parser (R18, L1 e): through ParserEnv::activate_scoped and directly; a failure is a scoped registration whose record the file's layers lack or whose record does not compile";
    /// Imported or registered scoped entries gold added without an activation.
    pub const MISSED: &str = "scoped entries gold added without a tracker activation (missed)";
    /// Activations whose entries gold did not add.
    pub const WRONG: &str =
        "tracker activations with inactive registered entries gold did not add (wrong)";
    /// L4: in-file scoped records registered at the command their position names.
    pub const REGISTERED: &str =
        "in-file scoped records registered at the command their position names (L4)";
    /// L4: in-file scoped entries gold adds right after their registering command.
    pub const ACTIVE_AT_REGISTRATION: &str =
        "in-file scoped entries gold adds right after their registering command (active at once)";
    /// L4: in-file scoped entries gold adds later, checked against the tracker's activations.
    pub const IN_FILE_CHECKED: &str =
        "in-file scoped entries gold adds later, checked against the tracker's activations";
    /// L4: in-file scoped entries gold names before their registering command.
    pub const NAMED_BEFORE_REGISTRATION: &str =
        "in-file scoped entries gold names before their registering command (L4: 0 refutes nothing)";
    /// L4: in-file scoped records whose position lies in more than one command.
    pub const REGISTRATION_AMBIGUOUS: &str =
        "in-file scoped records whose position lies in more than one command";
    /// L4: in-file scoped records no command registers (the pinned list).
    pub const UNREGISTERED: &str =
        "in-file scoped records no command registers (the pinned list, unregistered.list)";
    /// The commands with an open declaration.
    pub const OPEN_DECL_COMMANDS: &str =
        "commands with an open declaration (open commands and open … in)";
    /// Of these, those whose open declarations activate at elaboration time.
    pub const OPEN_ELAB: &str = "of these, commands whose open declarations activate at elaboration time (simple, scoped, hiding)";
    /// L1 (d): the open … in check agrees, with real token tables.
    pub const OPEN_IN_AGREE: &str =
        "open … in: direct and through ParserEnv::activate_scoped agree (namespaces and token tables, L1 d)";
    /// The open … in check disagrees.
    pub const OPEN_IN_DISAGREE: &str =
        "open … in: direct and through ParserEnv::activate_scoped disagree";
    /// One removal check per command.
    pub const REMOVAL_CHECKS: &str = "removal checks (one per command)";
    /// Removal checks with an identical preparation.
    pub const REMOVAL_IDENTICAL: &str = "removal checks with identical preparation";
    /// Removed records read while preparing.
    pub const REMOVAL_READS: &str = "removed records read while preparing";
    /// Prefix re-drives with an identical preparation.
    pub const PREFIX_IDENTICAL: &str = "prefix re-drive cuts with identical preparation";

    /// The pinned origins of a class.
    pub fn class_origins(class: &str) -> String {
        format!("class {class}: origins equal to the pinned list")
    }

    /// The pinned size of a class.
    pub fn class_size(class: &str) -> String {
        format!("class {class}: size")
    }
}

/// The expected values that are not counts of a class (the pins of the final W8 runs).
pub mod pinned {
    /// Commands of the corpus driven (every command of every file whose header did not fail).
    pub const COMMANDS: u64 = 443_238;
    /// Files with exactly one command changed by the echo self-test.
    pub const ECHO_ONE_FILES: u64 = 9_265;
    /// Documentation comments predicted.
    pub const VERSO: u64 = 102_914;
    /// Choice nodes predicted.
    pub const CHOICES: u64 = 9_785;
    /// Commands with an open declaration.
    pub const OPEN_DECL_COMMANDS: u64 = 16_642;
    /// Of these, activating at elaboration time.
    pub const OPEN_ELAB: u64 = 16_279;
    /// L4: in-file scoped records registered by their position (first run of W8 leftovers;
    /// see the progress log).
    pub const REGISTERED: u64 = 717;
    /// L4: of these, added by gold right after their registering command.
    pub const ACTIVE_AT_REGISTRATION: u64 = 542;
    /// L4: in-file entries gold adds later (an activation; 237 + 151 before L4).
    pub const IN_FILE_CHECKED: u64 = 388;
    /// L4: records whose position lies in more than one command.
    pub const REGISTRATION_AMBIGUOUS: u64 = 0;
    /// L4: records no command registers.
    pub const UNREGISTERED: u64 = 0;
    /// The reported counts of the pass that are deterministic, pinned (W9 instrument, I4) from
    /// the last W8 run (`w8f-leftovers`, `context-gates.summary.json`), listed before the first
    /// W9 measurement: files driven and with commands; echo with one atom changed, identical;
    /// ns/open equal and excepted (generated namespaces); effects equal and excepted; commands
    /// gold did not elaborate with a predicted change; choice nodes, antiquotation choices,
    /// choices below an `open … in`, excepted choices; unresolved gold entries; commands whose
    /// snapshot changed; mean tokens per snapshot; file constants (L3); activations checked;
    /// excepted activation differences; in-file scoped records; inner `open … in` commands;
    /// `open … in` activations and excepted disagreements; prefix re-drive cuts.
    pub mod reported {
        pub const FILES: u64 = 9_308;
        pub const FILES_WITH_COMMANDS: u64 = 9_265;
        pub const ECHO_ONE_IDENTICAL: u64 = 433_973;
        pub const NS_OPEN_EQUAL: u64 = 443_177;
        pub const NS_OPEN_GENERATED_NAMESPACE: u64 = 61;
        pub const EFFECTS_EQUAL: u64 = 112_612;
        pub const EFFECTS_EXCEPTED: u64 = 2;
        pub const UNELABORATED_WITH_CHANGE: u64 = 0;
        pub const VERSO_DOC_COMMENT: u64 = 89_181;
        pub const VERSO_DOC_COMMENT_PLAIN: u64 = 27;
        pub const VERSO_MODULE_DOC: u64 = 13_706;
        pub const CHOICE_NODES: u64 = 9_930;
        pub const CHOICE_ANTIQUOT: u64 = 145;
        pub const CHOICE_OPEN_IN: u64 = 294;
        pub const CHOICE_EXCEPTED: u64 = 0;
        pub const UNRESOLVED_ENTRIES: u64 = 0;
        pub const SNAPSHOT_RECOMPUTED: u64 = 24_674;
        pub const MEAN_TOKENS: u64 = 729;
        pub const OWN_CONSTS: u64 = 513;
        pub const ACTIVATIONS_CHECKED: u64 = 41_135;
        pub const ACTIVATIONS_EXCEPTED: u64 = 0;
        pub const IN_FILE_RECORDS: u64 = 717;
        pub const OPEN_IN_INNER: u64 = 2_714;
        pub const OPEN_IN_ACTIVATIONS: u64 = 27_020;
        pub const OPEN_IN_EXCEPTED: u64 = 0;
        pub const PREFIX_CUTS: u64 = 18_354;
    }
}

/// The pin of one parser's outcome count (the self-tests: stand-in not implemented and echo
/// identical on every command; echo with one atom changed identical on the others, different
/// on one command per file with commands); every other outcome is pinned to zero.
fn outcome_pin(parser: &str, outcome: Outcome) -> u64 {
    match (parser, outcome.name()) {
        ("stand-in", "not implemented") | ("echo", "identical") => pinned::COMMANDS,
        ("echo-one-atom", "identical") => pinned::reported::ECHO_ONE_IDENTICAL,
        ("echo-one-atom", "different") => pinned::ECHO_ONE_FILES,
        _ => 0,
    }
}

/// The counts of one pass.
#[derive(Default)]
pub struct Counts {
    pub files: u64,
    pub files_with_commands: u64,
    pub commands: u64,
    pub ns_open_equal: u64,
    pub ns_open_different: u64,
    pub ns_open_excepted: BTreeMap<&'static str, u64>,
    pub effects_equal: u64,
    pub effects_different: u64,
    pub effects_excepted: u64,
    pub unelaborated_with_change: u64,
    pub verso: BTreeMap<String, (u64, u64)>,
    pub choice_nodes: u64,
    pub choice_antiquot: u64,
    pub choice_predicted: u64,
    pub choice_different: u64,
    pub choice_unmatched: u64,
    pub choice_open_in: u64,
    pub choice_excepted: u64,
    pub removal_checks: u64,
    pub removal_identical: u64,
    pub removal_future_reads: u64,
    pub prefix_cuts: u64,
    pub prefix_identical: u64,
    pub start_derived_equal: u64,
    pub outcomes: BTreeMap<(&'static str, Outcome), u64>,
    pub echo_one_atom_files_one_difference: u64,
    pub unresolved_entries: u64,
    pub filing_failures: u64,
    pub alias_failures: u64,
    pub activation_failures: u64,
    pub activations_checked: u64,
    pub activations_in_file_checked: u64,
    pub activations_missed: u64,
    pub activations_wrong: u64,
    pub activations_excepted: u64,
    pub in_file_records: u64,
    pub in_file_registered: u64,
    pub active_at_registration: u64,
    pub named_before_registration: u64,
    pub registration_ambiguous: u64,
    pub unregistered: Vec<String>,
    pub snapshot_tokens_equal: u64,
    pub snapshot_kinds_equal: u64,
    pub snapshot_tokens_recomputed: u64,
    pub empty_token_tables: u64,
    pub token_table_sizes: u64,
    pub own_consts_known: u64,
    pub open_in_commands: u64,
    pub open_in_inner: u64,
    pub open_elab_activating: u64,
    pub open_in_activations: u64,
    pub open_in_agree: u64,
    pub open_in_disagree: u64,
    pub open_in_excepted: u64,
    pub open_in_ref_agree: u64,
    pub open_in_ref_disagree: u64,
    pub open_in_ref_entries: u64,
    pub header_micros: u64,
}

/// The summary of a pass of [`super::gates::measure`].
pub fn report(gate: &mut Gate, causes: &Causes, n: &Counts, prefix_cuts: bool, started: Instant) {
    use check::*;
    // The classes: pinned origins and sizes (R2).
    pin_classes(gate, &causes.origins, &causes.counts);
    use pinned::reported as rp;
    gate.pin("files driven", rp::FILES, n.files);
    gate.pin("commands driven", pinned::COMMANDS, n.commands);
    for ((parser, outcome), count) in &n.outcomes {
        gate.pin(
            &format!("{parser}: {}", outcome.name()),
            outcome_pin(parser, *outcome),
            *count,
        );
    }
    let count = |p: &str, o: Outcome| n.outcomes.get(&(p, o)).copied().unwrap_or(0);
    gate.expect(
        STAND_IN,
        pinned::COMMANDS,
        count("stand-in", Outcome::NotImplemented),
    );
    gate.expect(ECHO, pinned::COMMANDS, count("echo", Outcome::Identical));
    gate.expect(
        ECHO_ONE_DIFFERENT,
        pinned::ECHO_ONE_FILES,
        count("echo-one-atom", Outcome::Different),
    );
    gate.expect(
        ECHO_ONE_FILES,
        pinned::ECHO_ONE_FILES,
        n.echo_one_atom_files_one_difference,
    );
    gate.pin(
        "files with at least one command",
        rp::FILES_WITH_COMMANDS,
        n.files_with_commands,
    );
    gate.expect(START, pinned::COMMANDS, n.start_derived_equal);
    gate.pin("ns/open equal", rp::NS_OPEN_EQUAL, n.ns_open_equal);
    for (class, c) in &n.ns_open_excepted {
        let pin = if *class == "generated-namespace" {
            rp::NS_OPEN_GENERATED_NAMESPACE
        } else {
            0
        };
        gate.pin(&format!("ns/open different, excepted: {class}"), pin, *c);
    }
    gate.expect(NS_OPEN, 0, n.ns_open_different);
    gate.pin(
        "effects equal (elaborated commands)",
        rp::EFFECTS_EQUAL,
        n.effects_equal,
    );
    gate.pin(
        "effects different, excepted",
        rp::EFFECTS_EXCEPTED,
        n.effects_excepted,
    );
    gate.expect(EFFECTS, 0, n.effects_different);
    gate.pin(
        "commands gold did not elaborate for which the tracker predicts a change",
        rp::UNELABORATED_WITH_CHANGE,
        n.unelaborated_with_change,
    );
    let (mut verso_ok, mut verso_bad) = (0, 0);
    for (what, (ok, bad)) in &n.verso {
        let pin = match what.as_str() {
            "docComment" => rp::VERSO_DOC_COMMENT,
            "docComment(plain)" => rp::VERSO_DOC_COMMENT_PLAIN,
            "moduleDoc" => rp::VERSO_MODULE_DOC,
            _ => 0,
        };
        gate.pin(&format!("verso {what} predicted"), pin, *ok);
        gate.pin(&format!("verso {what} wrong"), 0, *bad);
        verso_ok += ok;
        verso_bad += bad;
    }
    gate.expect(VERSO, pinned::VERSO, verso_ok);
    gate.expect(VERSO_WRONG, 0, verso_bad);
    gate.pin("choice nodes", rp::CHOICE_NODES, n.choice_nodes);
    gate.pin(
        "antiquotation choices (not predicted)",
        rp::CHOICE_ANTIQUOT,
        n.choice_antiquot,
    );
    gate.pin(
        "choices below an open … in",
        rp::CHOICE_OPEN_IN,
        n.choice_open_in,
    );
    gate.expect(CHOICES, pinned::CHOICES, n.choice_predicted);
    gate.expect(CHOICES_WRONG, 0, n.choice_different);
    gate.pin(
        "choices predicted wrongly, excepted",
        rp::CHOICE_EXCEPTED,
        n.choice_excepted,
    );
    gate.expect(CHOICES_UNMATCHED, 0, n.choice_unmatched);
    gate.pin(
        "gold entries no record resolves",
        rp::UNRESOLVED_ENTRIES,
        n.unresolved_entries,
    );
    // L1: what the parser receives.
    gate.expect(SNAPSHOT_TOKENS, pinned::COMMANDS, n.snapshot_tokens_equal);
    gate.expect(SNAPSHOT_KINDS, pinned::COMMANDS, n.snapshot_kinds_equal);
    gate.pin(
        "of these, commands at which a side changed (compared afresh; the others hold the result of the command before, both sides unchanged)",
        rp::SNAPSHOT_RECOMPUTED,
        n.snapshot_tokens_recomputed,
    );
    gate.expect(EMPTY_TOKEN_TABLE, 0, n.empty_token_tables);
    gate.pin(
        "tokens in the snapshots' token tables, mean per command",
        rp::MEAN_TOKENS,
        n.token_table_sizes.checked_div(n.commands).unwrap_or(0),
    );
    gate.expect(FILING_FAILURES, 0, n.filing_failures);
    gate.expect(ALIAS_FAILURES, 0, n.alias_failures);
    gate.expect(ACTIVATION_FAILURES, 0, n.activation_failures);
    gate.pin(
        "file constants entered into the constant table (summed over the files, L3)",
        rp::OWN_CONSTS,
        n.own_consts_known,
    );
    gate.pin(
        "tracker activations checked against gold's entries",
        rp::ACTIVATIONS_CHECKED,
        n.activations_checked,
    );
    gate.expect(MISSED, 0, n.activations_missed);
    gate.expect(WRONG, 0, n.activations_wrong);
    gate.pin(
        "activation differences, excepted",
        rp::ACTIVATIONS_EXCEPTED,
        n.activations_excepted,
    );
    // L4: the file's own scoped entries.
    gate.pin(
        "in-file scoped records of the driven files",
        rp::IN_FILE_RECORDS,
        n.in_file_records,
    );
    gate.expect(REGISTERED, pinned::REGISTERED, n.in_file_registered);
    gate.expect(
        ACTIVE_AT_REGISTRATION,
        pinned::ACTIVE_AT_REGISTRATION,
        n.active_at_registration,
    );
    gate.expect(
        IN_FILE_CHECKED,
        pinned::IN_FILE_CHECKED,
        n.activations_in_file_checked,
    );
    gate.expect(NAMED_BEFORE_REGISTRATION, 0, n.named_before_registration);
    gate.expect(
        REGISTRATION_AMBIGUOUS,
        pinned::REGISTRATION_AMBIGUOUS,
        n.registration_ambiguous,
    );
    gate.expect(
        UNREGISTERED,
        pinned::UNREGISTERED,
        n.unregistered.len() as u64,
    );
    gate.expect(
        OPEN_DECL_COMMANDS,
        pinned::OPEN_DECL_COMMANDS,
        n.open_in_commands,
    );
    gate.pin(
        "of these, commands other than `open` (inner open … in)",
        rp::OPEN_IN_INNER,
        n.open_in_inner,
    );
    gate.expect(OPEN_ELAB, pinned::OPEN_ELAB, n.open_elab_activating);
    gate.pin(
        "open … in: namespaces activated",
        rp::OPEN_IN_ACTIVATIONS,
        n.open_in_activations,
    );
    gate.expect(OPEN_IN_AGREE, pinned::OPEN_DECL_COMMANDS, n.open_in_agree);
    gate.expect(OPEN_IN_DISAGREE, 0, n.open_in_disagree);
    gate.pin(
        "open … in: disagreements excepted",
        rp::OPEN_IN_EXCEPTED,
        n.open_in_excepted,
    );
    {
        use super::reference::{check as r, pinned as rp};
        gate.expect(
            r::OPEN_IN_REF_AGREE,
            pinned::OPEN_DECL_COMMANDS,
            n.open_in_ref_agree,
        );
        gate.expect(r::OPEN_IN_REF_DISAGREE, 0, n.open_in_ref_disagree);
        gate.expect(
            r::OPEN_IN_REF_ENTRIES,
            rp::OPEN_IN_ENTRIES,
            n.open_in_ref_entries,
        );
    }
    gate.expect(REMOVAL_CHECKS, pinned::COMMANDS, n.removal_checks);
    gate.expect(REMOVAL_IDENTICAL, pinned::COMMANDS, n.removal_identical);
    gate.expect(REMOVAL_READS, 0, n.removal_future_reads);
    if prefix_cuts {
        gate.pin("prefix re-drive cuts", rp::PREFIX_CUTS, n.prefix_cuts);
        gate.expect(PREFIX_IDENTICAL, rp::PREFIX_CUTS, n.prefix_identical);
    }
    gate.report(
        "microseconds per file for the header state (StateSource::new)",
        n.header_micros.checked_div(n.files).unwrap_or(0),
    );
    gate.report("milliseconds (pass)", started.elapsed().as_millis() as u64);
    gate.report(
        "microseconds per command",
        (started.elapsed().as_micros() as u64)
            .checked_div(n.commands)
            .unwrap_or(0),
    );
}
