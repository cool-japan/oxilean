//! **The table of reads of step S4v names every reader** (section 4 of the module
//! documentation of `oxilean_syntax::env::generated`; split out of
//! `tests/frontend_generated_names_lean.rs` in the eighth run): a function of the listed files
//! that reads port state, or the context a name is resolved in, has a row or a reason here.

/// The text of a file of the crate.
fn read(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The accessors of port state the search of the table of reads looks for (the `grep` in
/// section 4 of the module doc of `env::generated`).
const READ_CALLS: [&str; 64] = [
    // What is in doubt with everything below it (step S4w).
    "cone",
    "is_below_set_name",
    "every_name_in_doubt",
    "user_name_in_doubt",
    "pair_above",
    "lasting_pair",
    "release",
    // The targets of an `export` as a set (step S4w).
    "is_above_a_known_name",
    "is_settled",
    "every_name_below",
    "every_name_below_in_doubt",
    "each_rule_name",
    "begins_a_touched_name",
    "let_recs_below_any_name",
    "possible_alias_sets",
    "lean_view_listed",
    "known_constants",
    // The absorbed names and the patterns of touched ones (ninth run).
    "is_absorbed",
    "namespace_possible",
    "set_name_above",
    "touched_here",
    "holder",
    "alias_keys",
    // The macro rules in force and what they rewrite (the check of the eighth run).
    "rewrites",
    "refused_block",
    "rewritten_holds",
    "below_set_name",
    "below_variable_let_rec",
    "let_rec_of_any_name",
    "stored_tactic",
    // The context of a resolution (eighth run).
    "curr_namespace",
    "parent_local",
    "mutual_block",
    // The declaration set and what is derived from it.
    "is_declared",
    "known_structure",
    "contains",
    "contains_decl",
    "contains_new_name",
    "contains_imported",
    "contains_const",
    "is_certain",
    "is_own",
    "is_protected",
    "declarer_of",
    "declaring_module_indices",
    "module_is_text",
    "lower_bound_declarer",
    "generated_constant_in_doubt",
    "resolution_in_doubt",
    "namespace_in_doubt",
    "namespace_is_certain",
    "toolchain_structure",
    "struct_record",
    "kind_of",
    "open_decls",
    "lean_opens",
    "lean_view",
    "aliases",
    "possible_aliases",
    "possible_alias_targets",
    "contested_names",
    "resolution_asks",
    "resolve_global_name",
    "imported_registrars",
];

/// The fields of port state of the same search.
const READ_FIELDS: [&str; 20] = [
    ".rewritten",
    ".variable_let_recs",
    ".curr_namespace",
    ".variables",
    ".mutual",
    ".entered_again",
    ".consts",
    ".namespaces",
    ".structs",
    ".kinds",
    ".touched",
    ".extending",
    ".parentless",
    ".parentless_extra",
    ".written_aux",
    ".inst_namespaces",
    ".imported_",
    ".lower_bound",
    ".possible_opens",
    ".possible_aliases",
];

/// The functions of `source` (up to its unit tests) whose code reads port state.
fn readers(source: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let mut current = String::new();
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        // The unit tests at the end of a file (`#[cfg(test)] mod tests;` is only a declaration).
        if line.starts_with("#[cfg(test)]") && lines.peek().is_some_and(|l| l.ends_with('{')) {
            break;
        }
        let code = line.trim_start();
        if code.starts_with("//") {
            continue;
        }
        if let Some((_, rest)) = code.split_once("fn ").filter(|(before, _)| {
            before
                .chars()
                .all(|c| word(c) || c == ' ' || c == '(' || c == ')')
        }) {
            current = rest.chars().take_while(|c| word(*c)).collect();
            continue;
        }
        let call = READ_CALLS.iter().any(|name| {
            code.match_indices(name).any(|(i, _)| {
                code[i + name.len()..].starts_with('(')
                    && !code[..i].chars().next_back().is_some_and(word)
            })
        });
        let field = READ_FIELDS.iter().any(|name| {
            code.match_indices(name).any(|(i, _)| {
                name.ends_with('_') || !code[i + name.len()..].chars().next().is_some_and(word)
            })
        });
        if call || field {
            out.insert(current.clone());
        }
    }
    out
}

/// Step S4v, seventh run: every function of the rule's files that reads port state is named in
/// the table of reads (section 4 of the module doc of `env::generated`) or among the functions
/// that only write the record or are asked by no conclusion. A new reader has to get a row.
#[test]
fn the_table_of_reads_names_every_reader() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let doc = read(&src.join("env/generated.rs"));
    let table: String = doc
        .lines()
        .skip_while(|l| !l.starts_with("//! # 4. The table of reads"))
        .take_while(|l| l.starts_with("//!"))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(table.contains("| reader | what is read |"));
    let missing_in = |source: &str| -> Vec<String> {
        readers(source)
            .into_iter()
            .filter(|f| !table.contains(&format!("`{f}`")) && !NO_CONCLUSION.contains(&f.as_str()))
            .collect()
    };
    let mut missing = Vec::new();
    for file in [
        "env/generated.rs",
        "env/decls.rs",
        "env/context/record.rs",
        "env/context/refused.rs",
        "env/context/structs.rs",
        "env/context/open.rs",
        "env/context/possible.rs",
        "env/context/targets.rs",
        "env/context/deferred.rs",
        "env/context/moment.rs",
        "env/context/possible/narrowed.rs",
        "env/context/mod.rs",
        "env/context/decls.rs",
        "env/context/mutual.rs",
        "env/context/joined.rs",
        "env/context/locals.rs",
        "env/generated/records.rs",
        "env/generated/absorbed.rs",
        "env/generated/cones.rs",
        "env/generated/scoped.rs",
        "env/names.rs",
        "env/structure_parents.rs",
        "frontend/export.rs",
        "frontend/layered.rs",
        "command/pdef/decl.rs",
    ] {
        let found = missing_in(&read(&src.join(file)));
        missing.extend(found.into_iter().map(|f| format!("{file}: {f}")));
    }
    assert!(missing.is_empty(), "readers without a row: {missing:#?}");
    // The header's row: every summary field it hands to the predicate.
    let header = read(&src.join("frontend/header.rs"));
    for field in [
        "instance_namespaces",
        "aux_names",
        "extending",
        "touched",
        "parentless",
        "parentless_extra",
        "decl_kinds",
        "decl_structs",
        "rewritten",
        "variable_let_recs",
    ] {
        assert!(header.contains(&format!("s.{field}.clone()")), "{field}");
        assert!(table.contains(&format!("`{field}`")), "{field}");
    }
    assert!(header.contains("s.touched_patterns") && table.contains("`touched_patterns`"));
    assert!(header.contains("s.stored_tactics") && table.contains("`stored_tactics`"));
    assert_eq!(header.matches(".with_imported_").count(), 10);
    // The planted reader: a function no row names is reported.
    let planted = "fn a_new_reader(&self) -> bool {\n    self.decls.contains(n)\n}\n";
    assert_eq!(missing_in(planted), ["a_new_reader"]);
}

/// The functions the search finds that conclude nothing about a name, so they have no row.
const NO_CONCLUSION: [&str; 87] = [
    // Step S4w, part B, entry S4w-73: hands the parser-typed constants to the collection of the
    // node kinds (`frontend`, module `driver::kinds`), which concludes about kinds and not about
    // what a name resolves to.
    "every_parser_constant",
    // Step S4w, package 10 (names with macro scopes, module `scoped`): the index of the records'
    // keys by their scopes, which every recorder writes, and the check of the unit tests that no
    // key is missing in it.
    "note_scoped_key",
    "no_key_is_missing",
    // Step S4w, part 3b (the parts of one command in Lean's order): hands what a leaf's
    // handlers declared to `enter_handler_constants` (which has its row) between the parts of
    // the command. Its own reads of the declarations and the namespaces are the copies two
    // planted faults keep; it concludes nothing about a name.
    "enter_made",
    // Step S4w, part B (the parts of one command, rule G2-1): the copy of the tracker that the
    // handlers of a leaf read (its tables and scopes as they are when the tracker reaches the
    // leaf). It concludes nothing itself: what the handlers read of the copy is in the rows of
    // their accessors, as it was for the copy the driver made before the command.
    "at_leaf",
    // Ninth run: the scope as `open` reads it, the instrument's figures, the enumerations of a
    // pattern for the summary, the removal of an entry the port has itself, the writer of a
    // step, the one name beside a pattern (asked by `note_touched_constants`), two readers of
    // the unit tests, and the parts of `each_asked` (the caller's sets: the row of
    // `resolution_candidates`).
    "open_state",
    "possible_opens_report",
    "names_up_to",
    "touched_for_summary",
    "drop_entry",
    "push_step",
    "completed_private_user",
    "is_touched",
    "touched_text",
    "qualified",
    "run",
    // Eighth run, `env::context`: the scope stack's own steps and views (Lean's `Scope`), and the
    // kinds of commands; `mutual` is a syntax kind there.
    "activate",
    "add_scope_with",
    "add_scopes_with",
    "elaborate_core",
    "is_namespace",
    "module_context",
    "namespaces",
    "open_strings",
    "register_one",
    "scope_free",
    "takes_apart",
    // Readers of a command's text alone.
    "decl_id_of",
    "syntax_declaration_prefixes",
    "syntax_declared_constant",
    "syntax_prefixes_with",
    "syntax_written_name",
    "walk",
    // The recorders of the sets and their enumerations for the summary (`env::generated`'s
    // `records`): written under the rows of `register_declarations` and `of_run`.
    "extending_names",
    "kind_entries",
    "no_record_text",
    "note_conditional_members",
    "note_entered_again",
    "note_extending",
    "note_instance_generator",
    "note_kind",
    "note_parentless",
    "note_structure",
    "note_touched",
    "note_rewritten",
    "note_variable_let_rec",
    "note_stored_tactic",
    "note_written_aux",
    "parentless_extra_names",
    "parentless_names",
    "struct_entries",
    "touched_names",
    "rewritten_names",
    "variable_let_rec_names",
    "written_aux_names",
    // `NamespaceSet` and lists of names (`env::names`): the set's own operations.
    "add",
    "erase_dups",
    "get",
    "insert",
    "is_imported",
    "register",
    // The unresolver of a printed name.
    "unresolve_name_global",
    // The source of modules: maps by module name, no constant is concluded about.
    "note_text_hatch",
    "defines_duplicate",
    "knows_root",
    "new",
    "of_summary",
    // The wide fallback of a module without a record: "is such a module imported at all".
    "any_lower_bound_import",
    // A wrapper of `possibly_generated_rule_in` for a caller that knows no other constant.
    "possibly_generated_rule",
    // The record of the hits, and of the constants, aliases and namespaces: writers.
    "record",
    "record_redeclared",
    "add_alias",
    "add_const",
    "add_possible_alias",
    "note_instance_generators",
    // Enumerations of the whole set for the summary and the exporting view, and its size.
    "is_empty",
    "len",
    "names",
    "possible_alias_pairs",
    "without",
    // `rev_aliases`: the unresolver of a printed name; no reader of the step asks it.
    "rev_aliases",
    // Read by a planted fault only.
    "is_own",
    "fault_drops",
    // The shape of a name or of a command's text, no port state (`contains` of a string or of a
    // list of written fields).
    "is_reserved_name_candidate_with",
    "has_deriving_node",
    "is_mapping_structure",
    // The port of `resolveGlobalConstNoOverloadCore` for the port's own `open` and `export`: part
    // of the row of `resolve_id`.
    "resolve_global_const_no_overload_core",
];
