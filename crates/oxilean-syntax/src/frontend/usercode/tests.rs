//! The unit tests of rule E ([`super`], `src/frontend/usercode.rs`).

use super::*;
use crate::frontend::{FileConfig, Frontend};

fn parse(text: &str) -> Vec<Syntax> {
    let frontend = Frontend::toolchain().expect("shipped data");
    frontend
        .parse_file(text, &FileConfig::plain("A.lean"))
        .commands
        .into_iter()
        .map(|c| c.output.syntax)
        .collect()
}

fn first_door(text: &str) -> Option<String> {
    parse(text)
        .iter()
        .find_map(door_kind_in)
        .map(|k| k.to_string())
}

/// Every simproc command kind of the list is a command kind of the shipped data, and every
/// command kind of the data that declares a simproc is in the list.
#[test]
fn simproc_commands_are_the_datas() {
    let kinds = crate::frontend::cmdkinds::toolchain_kinds();
    for k in SIMPROC_COMMANDS {
        let n = Name::from_display(k).expect("a kind");
        assert!(kinds.contains_key(&n), "{k}");
    }
    // Derived from the data (step S4l): the kinds whose macro or elaborator is of a module
    // of the simproc registrations.
    let text = crate::grammar::embedded::CORE_CMDKINDS;
    let modules = [
        "Init.Simproc",
        "Init.CbvSimproc",
        "Lean.Elab.Tactic.Simproc",
        "Lean.Elab.Tactic.CbvSimproc",
    ];
    let mut in_data: Vec<String> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter(|v| {
            ["macros", "elabs"].iter().any(|f| {
                v[*f].as_array().is_some_and(|a| {
                    a.iter()
                        .any(|e| modules.contains(&e["module"].as_str().unwrap_or_default()))
                })
            })
        })
        .filter_map(|v| v["kind"].as_str().map(str::to_owned))
        .collect();
    in_data.sort();
    let mut listed: Vec<String> = SIMPROC_COMMANDS
        .iter()
        .map(|k| Name::from_display(k).expect("a kind").to_string())
        .collect();
    listed.sort();
    assert_eq!(in_data, listed);
}

#[test]
fn table_reads_whole() {
    let t = door_table();
    assert!(t.malformed.is_empty(), "malformed rows: {:?}", t.malformed);
    assert_eq!(t.kinds.len(), 33);
    assert_eq!(t.attrs.len(), 189);
    assert_eq!(t.regs.len(), 123);
    assert_eq!(t.sites.len(), 31);
    let n = t
        .attrs
        .values()
        .filter(|c| matches!(c, AttrClass::NotRegistration(_)))
        .count();
    assert_eq!(n, 51);
    assert_eq!(
        t.kinds.get(&table_name("Lean.Parser.Term.dynamicQuot")),
        Some(&KindCondition::QuotParserDecl)
    );
    assert!(t.sites.iter().any(
        |(s, by, times)| s == &table_name("Lean.Parser.addBuiltinParser")
            && by == "toolchain"
            && times == "init,parse"
    ));
}

/// **Every class of the table's `site` rows has a route of the driver** (step S4l, entries
/// 4 and 7; finding B2-F2 of the second review of S4i to S4k): a site row names what Lean
/// evaluates later by the class of declaration that feeds it. For an `attr:<a>|<b>` class
/// every attribute is an `R` row (the walk makes its application a registration); for every
/// other class the list below NAMES the route of the driver (a description, read against
/// the callers of the registering function in the pinned sources; the test does not run
/// the route). A class the list does not name fails here, and so does any new, changed or
/// removed (site, class) pair of the table (the frozen list `SITES`, step S4m, finding F5).
#[test]
fn every_site_class_has_a_route() {
    const ROUTES: &[(&str, &str)] = &[
        // `registerSimproc` / `registerCbvSimproc` (`Lean/Elab/Tactic/Simproc.lean:40-46`,
        // `CbvSimproc.lean:60`): the `simproc` / `dsimproc` macros and the pattern commands
        // (`SIMPROC_COMMANDS`, the walk's simproc declarations); `@[simp]` on one
        // (`R-if-simproc` rows, `is_simproc`).
        (
            "decl:simproc",
            "SIMPROC_COMMANDS and R-if-simproc attributes",
        ),
        // `processExplicitArg`, `processNoField`, `printStructure`, `delabParamsAux`: the
        // constant `autoParam` however written (`may_name_auto_param`), also on a rule's
        // right side (`rhs_marker`).
        (
            "decl:autoParam",
            "may_name_auto_param in the walk and in rhs_marker",
        ),
        // `evalReplacementUnsafe`: only `deprecated_syntax` declares an entry
        // (`Lean/Elab/BuiltinCommand.lean:841-855`): the walk's `deprecatedSyntax` entry.
        ("decl:deprecatedSyntax", "the walk's deprecatedSyntax entry"),
        // `compileParserDescrCore.visit`: a `ParserDescr` constant of a parser attribute,
        // evaluated by the port from its text, else a gap (`decl:parserDescr`, S-U0).
        (
            "decl:parserDescr",
            "ParserDescr terms evaluated from text or the hatch gap",
        ),
        // `formatterForKindUnsafe`, `parenthesizerForKindUnsafe`, `kwImpl`, `withAtoms`:
        // the formatter of a kind is a `formatter` / `parenthesizer` attribute (R rows) or
        // compiled from the kind's parser (`syntax`: the description the port evaluates).
        (
            "decl:kind",
            "formatter/parenthesizer attributes (R rows) and syntax descriptions",
        ),
        // `evalPanelWidgets`: only `show_panel_widgets` adds (`Lean/Widget/Commands.lean`),
        // a door kind of the table (`Lean.Widget.showPanelWidgetsCmd`).
        (
            "decl:show_panel_widgets",
            "the door kind Lean.Widget.showPanelWidgetsCmd",
        ),
        // `getFolderCoreUnsafe`: `registerFolder` (`ConstantFold.lean:853`) has no caller
        // in the toolchain: only user code reaches it, itself a door or an initializer.
        ("code:folderExt", "no toolchain caller of registerFolder"),
        // `addBuiltinParser`: toolchain code only.
        ("toolchain", "toolchain code"),
        // `runModInit`: the module initializers (`initializers.rs`, `Initializer` entries).
        ("init", "initializer_findings"),
        // `mkLazyImportedParser`: `parser` names the parser attributes of every category
        // (`registerParserAttribute`, `Lean/Parser/Extension.lean`), not one attribute: the
        // registrations the port's tracker follows, an imported parser compiled from its
        // summary's description or a gap (`ParserEnv`, S-U0 hatches).
        (
            "attr:parser",
            "the parser tracker and the summaries' descriptions",
        ),
    ];
    // The 31 `site` rows of `data/doors.tsv` (round six, sha256 5b4f18f8…) as (site,
    // class) pairs (finding F5 of the final check of S4l): a new site row, a changed class
    // or a removed row fails here, so a new evaluation site of an existing class (the
    // case of finding B-F2) cannot pass without this list, and the route above, being
    // looked at again.
    const SITES: &[(&str, &str)] = &[
        ("Lean.LibrarySuggestions.getSelectorImpl", "attr:library_suggestions"),
        ("Lean.Meta.Simp.getSimprocFromDeclImpl", "decl:simproc"),
        ("Lean.Parser.addBuiltinParser", "toolchain"),
        ("Lean.ParserCompiler.CombinatorAttribute.runDeclFor", "attr:combinator_formatter|combinator_parenthesizer"),
        ("Lean.ParserCompiler.registerParserCompiler", "attr:run_parser_attribute_hooks|run_builtin_parser_attribute_hooks"),
        ("Lean.PrettyPrinter.Formatter.formatterForKindUnsafe", "decl:kind"),
        ("Lean.PrettyPrinter.Parenthesizer.parenthesizerForKindUnsafe", "decl:kind"),
        ("Lean.Widget.evalPanelWidgets", "decl:show_panel_widgets"),
        ("_private.Lean.Compiler.InitAttr.0.Lean.runInitAttrForMod", "attr:init"),
        ("_private.Lean.Compiler.InitAttr.0.Lean.runModInit", "init"),
        ("_private.Lean.Compiler.LCNF.Simp.ConstantFold.0.Lean.Compiler.LCNF.Simp.ConstantFold.getFolderCoreUnsafe", "code:folderExt"),
        ("_private.Lean.DocString.Markdown.0.Lean.Doc.blockRendererForUnsafe", "attr:doc_block_md"),
        ("_private.Lean.DocString.Markdown.0.Lean.Doc.inlineRendererForUnsafe", "attr:doc_inline_md"),
        ("_private.Lean.Elab.App.0.Lean.Elab.Term.ElabAppArgs.processExplicitArg", "decl:autoParam"),
        ("_private.Lean.Elab.DeprecatedSyntax.Basic.0.Lean.Elab.evalReplacementUnsafe", "decl:deprecatedSyntax"),
        ("_private.Lean.Elab.DocString.0.Lean.Doc.codeBlockExpandersForUnsafe", "attr:doc_code_block"),
        ("_private.Lean.Elab.DocString.0.Lean.Doc.codeBlockSuggestionsUnsafe", "attr:doc_code_block_suggestions"),
        ("_private.Lean.Elab.DocString.0.Lean.Doc.codeSuggestionsUnsafe", "attr:doc_code_suggestions"),
        ("_private.Lean.Elab.DocString.0.Lean.Doc.commandExpandersForUnsafe", "attr:doc_command"),
        ("_private.Lean.Elab.DocString.0.Lean.Doc.directiveExpandersForUnsafe", "attr:doc_directive"),
        ("_private.Lean.Elab.DocString.0.Lean.Doc.roleExpandersForUnsafe", "attr:doc_role"),
        ("_private.Lean.Elab.DocString.Builtin.Keywords.0.Lean.Doc.kwImpl", "decl:kind"),
        ("_private.Lean.Elab.DocString.Builtin.Keywords.0.Lean.Doc.withAtoms", "decl:kind"),
        ("_private.Lean.Elab.DocString.Builtin.Postponed.0.Lean.Doc.DeferredCheck.getHandlerUnsafe", "attr:deferred_doc_check"),
        ("_private.Lean.Elab.Print.0.Lean.Elab.Command.printStructure", "decl:autoParam"),
        ("_private.Lean.Elab.StructInst.0.Lean.Elab.Term.StructInst.processNoField", "decl:autoParam"),
        ("_private.Lean.Elab.Tactic.Try.0.Lean.Elab.Tactic.Try.mkTryEvalSuggestStxUnsafe", "attr:try_suggestion"),
        ("_private.Lean.Environment.0.Lean.finalizePersistentExtensions.loop", "attr:init"),
        ("_private.Lean.Parser.Extension.0.Lean.Parser.compileParserDescrCore.visit", "decl:parserDescr"),
        ("_private.Lean.Parser.Extension.0.Lean.Parser.mkLazyImportedParser", "attr:parser"),
        ("_private.Lean.PrettyPrinter.Delaborator.Builtins.0.Lean.PrettyPrinter.Delaborator.delabForallParamsWithSignature.delabParamsAux", "decl:autoParam"),
    ];
    let t = door_table();
    let mut table: Vec<(String, String)> = t
        .sites
        .iter()
        .map(|(site, class, _)| (site.to_string(), class.to_string()))
        .collect();
    table.sort();
    let mut frozen: Vec<(String, String)> = SITES
        .iter()
        .map(|(s, c)| ((*s).to_owned(), (*c).to_owned()))
        .collect();
    frozen.sort();
    assert_eq!(table, frozen, "the site rows of the door table changed");
    for (site, class, _) in &t.sites {
        if ROUTES.iter().any(|(c, _)| c == class) {
            continue;
        }
        if let Some(attrs) = class.strip_prefix("attr:") {
            for a in attrs.split('|') {
                let row = t.attrs.get(&table_name(a));
                assert!(
                    matches!(row, Some(AttrClass::Runs { .. })),
                    "site {site}: attribute {a} is not an R row: {row:?}"
                );
            }
            continue;
        }
        assert!(
            ROUTES.iter().any(|(c, _)| c == class),
            "site {site}: the class {class} has no route of the driver"
        );
    }
}

/// An N row has the single form `attrnot:<source>`; the forms of earlier door rounds are
/// refused when the table is loaded (the attribute is then no toolchain attribute, which is
/// a registration), and `R undecided` stays R.
#[test]
fn n_rows_other_than_attrnot_are_refused() {
    let t = DoorTable::parse(
        "attr\ta1\tN\tattrnot:Lean/X.lean:1-2\n\
         attr\ta2\tN\tdata-fed:ref=x\n\
         attr\ta3\tN\tno-site-reachable:ref=y\n\
         attr\ta4\tR\tundecided\n",
    );
    assert_eq!(
        t.attrs.get(&table_name("a1")),
        Some(&AttrClass::NotRegistration(
            "attrnot:Lean/X.lean:1-2".to_owned()
        ))
    );
    assert_eq!(t.attrs.get(&table_name("a2")), None);
    assert_eq!(t.attrs.get(&table_name("a3")), None);
    assert_eq!(
        t.attrs.get(&table_name("a4")),
        Some(&AttrClass::Runs { undecided: true })
    );
    assert_eq!(
        t.malformed,
        vec![
            "attr\ta2\tN\tdata-fed:ref=x".to_owned(),
            "attr\ta3\tN\tno-site-reachable:ref=y".to_owned()
        ]
    );
}

#[test]
fn attribute_verdicts() {
    let v = |s: &str, p| attribute_verdict(&table_name(s), p);
    // N rows: not registrations.
    for a in [
        "inline",
        "reducible",
        "instance",
        "ext",
        "norm_cast",
        "coe",
        "csimp",
    ] {
        assert_eq!(v(a, None), None, "{a}");
    }
    // R rows, decided and undecided.
    assert_eq!(
        v("term_elab", None),
        Some(AttrRegistration::Runs { undecided: false })
    );
    assert_eq!(
        v("unification_hint", None),
        Some(AttrRegistration::Runs { undecided: true })
    );
    // R-if-simproc: only on a simproc, or when the caller cannot tell.
    assert_eq!(v("simp", Some(false)), None);
    assert_eq!(v("simp", Some(true)), Some(AttrRegistration::RunsOnSimproc));
    assert_eq!(v("simp", None), Some(AttrRegistration::RunsOnSimproc));
    // Not a toolchain attribute: a user attribute or a name that resolves to nothing.
    assert_eq!(v("to_additive", None), Some(AttrRegistration::NotToolchain));
    assert_eq!(
        v("no_such_attribute", Some(false)),
        Some(AttrRegistration::NotToolchain)
    );
}

#[test]
fn attribute_names_as_lean_names_them() {
    let cmds = parse("@[simp, inline, simproc] theorem t : True := trivial\n");
    let mut names = Vec::new();
    for c in &cmds {
        for n in c.top_down(false) {
            if n.is_of_kind(&Name::from_parts(&[
                "Lean",
                "Parser",
                "Term",
                "attrInstance",
            ])) {
                if let Some(a) = attribute_name(n.get_arg(1)) {
                    names.push(a.to_string());
                }
            }
        }
    }
    assert_eq!(names, ["simp", "inline", "simprocAttr"]);
}

/// The first gap of a file as `(command index, cause)` in words.
fn first_gap(text: &str) -> Option<(Option<usize>, String)> {
    let frontend = Frontend::toolchain().expect("shipped data");
    let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
    out.commands
        .last()
        .map_or(&out.header.after, |c| &c.after)
        .unknown
        .clone()
        .map(|g| (g.command_index, format!("{:?}", g.cause)))
}

#[test]
fn rule_e_in_the_driver() {
    // Known: N attributes, templates, `decide`, `simp`, `by`, `#check`.
    for text in [
        "@[simp] theorem t : True := trivial\n@[inline, reducible] def f := 1\ninstance : Inhabited Nat := ⟨1⟩\n",
        "notation \"one\" => (1 : Nat)\nmacro \"two\" : term => `(2)\nmacro_rules | `(tactic| trivial) => `(tactic| decide)\n",
        "example : 1 = 1 := by decide\nexample : 1 = 1 := by simp\n#check 1\n",
        "structure S where\n  x : Nat := 1\n  deriving Repr, BEq, DecidableEq\n",
        // Step S4s, entry 0: a class without a toolchain handler (Lean: "No deriving
        // handlers", nothing runs) is no entry of rule E either.
        "structure S where\n  x : Nat\n  deriving Countable\n",
        // N since door round six (attrnot rows): data only
        "@[pp_nodot] def f : Nat := 1\n@[inherit_doc f] def g : Nat := 1\n@[defeq] theorem t : (1 : Nat) = 1 := rfl\n",
    ] {
        assert_eq!(first_gap(text), None, "{text}");
    }
    // RunAt: a door in the tree, at its command and after.
    let g = first_gap("def a := 1\n#eval a\ndef b := 2\n").expect("a gap");
    assert_eq!(g.0, Some(1));
    assert!(
        g.1.contains("UserCodeRunAt") && g.1.contains("Lean.Parser.Command.eval"),
        "{g:?}"
    );
    let g = first_gap("example : 1 = 1 := by decide +native\n").expect("a gap");
    assert!(
        g.1.contains("UserCodeRunAt") && g.1.contains("decide"),
        "{g:?}"
    );
    let g = first_gap("variable (h : 1 = 1 := by native_decide)\ndef x := 1\n").expect("a gap");
    assert_eq!(g.0, Some(0));
    assert!(g.1.contains("nativeDecide"), "{g:?}");
    // InForce: an R attribute, an undecided one, a user attribute, a rule with code, a
    // template with a door, an explicit `autoParam`.
    for (text, what) in [
        ("@[term_elab foo] def f : Nat := 1\n", "term_elab"),
        ("@[unification_hint] def f : Nat := 1\n", "unification_hint"),
        ("@[to_additive] def f : Nat := 1\n", "to_additive"),
        ("def f : Nat := 1\nattribute [-my_attr] f\n", "my_attr"),
        (
            "macro \"t\" : tactic => do `(tactic| rfl)\n",
            "code on the right side",
        ),
        (
            "macro_rules | `(tactic| trivial) => `(tactic| decide +native)\n",
            "door Lean.Parser.Tactic.decide",
        ),
        (
            "elab \"e\" : term => pure (Lean.mkNatLit 1)\n",
            "elaborator",
        ),
        (
            "def f (h : autoParam (1 = 1) myTac) : Nat := 1\n",
            "autoParam",
        ),
    ] {
        let g = first_gap(text).unwrap_or_else(|| panic!("no gap: {text}"));
        assert!(
            g.1.contains("UserCodeInForce") && g.1.contains(what),
            "{text}: {g:?}"
        );
    }
}

/// Per command of `text`: the engine gap's name with the constant, or the after-state's
/// cause, in words (`-` for a known command).
fn quot_outcomes(text: &str) -> Vec<String> {
    quot_outcomes_of(&Frontend::toolchain().expect("shipped data"), text)
}

fn quot_outcomes_of(frontend: &Frontend, text: &str) -> Vec<String> {
    let out = frontend.parse_file(text, &FileConfig::plain("A.lean"));
    out.commands
        .iter()
        .map(|c| {
            let own = match &c.output.gap {
                Some(crate::parser::EngineGap::UserCodeAtParse { decl, .. }) => {
                    format!("AT-PARSE {decl}")
                }
                Some(g) => format!("ENGINE {}", g.name()),
                None => "parsed".to_owned(),
            };
            let after = match &c.after.unknown {
                None => "-".to_owned(),
                Some(g) => format!("{:?}", g.cause),
            };
            format!("{own} | {after}")
        })
        .collect()
}

/// The condition `quot-parser-decl` (step S4k): a dynamic quotation of parsed text whose
/// identifier resolves to exactly one parser constant outside the toolchain is user code
/// run at the parse of its command; a category, an alias, a toolchain constant, an
/// unknown or ambiguous name are not.
#[test]
fn quot_parser_decl_at_the_parse() {
    let o = quot_outcomes(
        "import Lean\nopen Lean Parser\ndef myp : Parser := ident\ndef u : MacroM Syntax := `(myp| abc)\ndef v := 1\n",
    );
    // `open`, the parser's definition: known; the quotation's command: its own tree not
    // claimed, RunAt from it on
    assert!(o[1].starts_with("parsed | -"), "{o:?}");
    assert!(o[2].starts_with("AT-PARSE myp | UserCodeRunAt"), "{o:?}");
    assert!(o[2].contains("dynamicQuot"), "{o:?}");
    assert!(o[3].starts_with("parsed | UserCodeRunAt"), "{o:?}");
    // a category, an alias, a toolchain constant named in full: nothing evaluated
    for text in [
        "import Lean\nopen Lean\ndef u : MacroM Syntax := `(term| 1)\n",
        "import Lean\nopen Lean\ndef u : MacroM Syntax := `(num| 3)\n",
        "import Lean\nopen Lean\ndef u : MacroM Syntax := `(Lean.Parser.Term.hole| _)\n",
        // a description the port evaluates from the text (`syntax` abbreviation): the
        // gate `TextEvaluationDiffers`, not this row (audit (d))
        "import Lean\nopen Lean\nsyntax w9item := num <|> ident\ndef u : MacroM Syntax := `(w9item| 3)\n",
    ] {
        let o = quot_outcomes(text);
        assert!(o.iter().all(|l| l.starts_with("parsed | -")), "{text}: {o:?}");
    }
    // a written description that names a compiled user parser: Lean's
    // `compileParserDescr` evaluates `inner` (probe `check6/probes/dq6.lean` case 7)
    let o = quot_outcomes(
        "import Lean\nopen Lean Parser\ndef inner : Parser := ident\ndef d : ParserDescr := ParserDescr.parser ``inner\ndef u : MacroM Syntax := `(d| abc)\n",
    );
    assert!(o[3].starts_with("AT-PARSE inner | UserCodeRunAt"), "{o:?}");
    // a nearer namespace level with a declaration that is no parser: Lean's "unknown
    // parser", nothing evaluated
    let o = quot_outcomes(
        "import Lean\nopen Lean Parser\ndef nsP : Parser := ident\nnamespace N\ndef nsP : Nat := 0\ndef u : MacroM Syntax := `(nsP| abc)\nend N\n",
    );
    assert!(!o.iter().any(|l| l.contains("AT-PARSE")), "{o:?}");
}

/// The condition `quot-parser-decl` across modules (step S4k, the open point of its second
/// instance): a description of an imported module whose value names that module's PRIVATE
/// compiled parser is a door in the importer (`compileParserDescr` evaluates the compiled
/// constant whatever its visibility, `Lean/Parser/Extension.lean:268-313`), and a
/// description of the same module over a toolchain parser is not.
#[test]
fn quot_parser_decl_through_an_imported_private_parser() {
    use crate::frontend::layered::{Layered, ModuleSource};
    let summary_of = |text: &str| {
        let frontend = Frontend::toolchain().expect("shipped data");
        let mut config = FileConfig::plain("Dq/A.lean");
        config.main_module = Name::dotted("Dq.A");
        crate::frontend::summary::ModuleSummary::of_run(&frontend.parse_file(text, &config))
    };
    let importer = |summary: crate::frontend::summary::ModuleSummary| {
        let toolchain = crate::frontend::toolchain::Toolchain::shipped().expect("shipped data");
        let source: std::sync::Arc<dyn ModuleSource> =
            std::sync::Arc::new(Layered::new(toolchain, vec![summary]).expect("the summary"));
        quot_outcomes_of(
            &Frontend::new(source),
            "import Dq.A\nopen Lean\ndef u : MacroM Syntax := `(dqD| abc)\ndef v := 1\n",
        )
    };
    let private_inner = summary_of(
        "import Lean\nopen Lean Parser\nprivate def inner : Parser := ident\ndef dqD : ParserDescr := ParserDescr.parser ``inner\n",
    );
    let o = importer(private_inner);
    assert!(o[1].starts_with("AT-PARSE "), "{o:?}");
    assert!(o[1].contains("_private") && o[1].contains("inner"), "{o:?}");
    let toolchain_inner = summary_of(
        "import Lean\nopen Lean Parser\ndef dqD : ParserDescr := ParserDescr.parser ``Lean.Parser.ident\n",
    );
    let o = importer(toolchain_inner);
    assert!(!o.iter().any(|l| l.contains("AT-PARSE")), "{o:?}");
    // Step S4l, entry 6 (finding B-F4): a dependency the constant table lacks, declared by
    // the module (no written type, `@Parser`): undecided, so the description is a door.
    for inner in ["def inner := ident", "def inner : @Parser := ident"] {
        let undecided = summary_of(&format!(
            "import Lean\nopen Lean Parser\n{inner}\ndef dqD : ParserDescr := ParserDescr.parser ``inner\n"
        ));
        let o = importer(undecided);
        assert!(o[1].starts_with("AT-PARSE "), "{inner}: {o:?}");
    }
}

/// The planted fault `QuotParserDeclIgnored` (step S4k): the command whose parse evaluated
/// a user parser constant is no longer marked, and nothing after it is a gap.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_quot_parser_decl_ignored_is_caught() {
    let frontend = Frontend::toolchain()
        .expect("shipped data")
        .with_fault(crate::frontend::FrontendFault::QuotParserDeclIgnored);
    let o = quot_outcomes_of(
        &frontend,
        "import Lean\nopen Lean Parser\ndef myp : Parser := ident\ndef u : MacroM Syntax := `(myp| abc)\ndef v := 1\n",
    );
    assert!(!o.iter().any(|l| l.contains("AT-PARSE")), "{o:?}");
}

/// The `by` defaults a summary records (`auto_tactic_kinds`): `decide`'s row is conditional
/// on its configuration, so a plain `by decide` default (Plausible's `oneOf`, `Gen.lean`
/// line 229) is not recorded and `decide +native` is.
#[test]
fn auto_tactic_kinds_apply_the_decide_test() {
    let kinds = |text: &str| -> Vec<String> {
        let frontend = crate::frontend::Frontend::toolchain().expect("shipped data");
        let mut config = crate::frontend::FileConfig::plain("M.lean");
        config.main_module = Name::mk_simple("M");
        let run = frontend.parse_file(text, &config);
        crate::frontend::summary::ModuleSummary::of_run(&run)
            .auto_tactic_kinds
            .unwrap_or_default()
            .iter()
            .map(ToString::to_string)
            .collect()
    };
    let decide = "Lean.Parser.Tactic.decide".to_owned();
    let plain = kinds("def f (n : Nat) (h : 0 < 1 := by decide) : Nat := n\n");
    assert!(!plain.contains(&decide), "{plain:?}");
    let native = kinds("def f (n : Nat) (h : 0 < 1 := by decide +native) : Nat := n\n");
    assert!(native.contains(&decide), "{native:?}");
}

#[test]
fn door_kinds_of_trees() {
    assert_eq!(first_door("theorem t : True := trivial\n"), None);
    assert_eq!(
        first_door("example : 1 = 1 := by native_decide\n").as_deref(),
        Some("Lean.Parser.Tactic.nativeDecide")
    );
    assert_eq!(
        first_door("#eval 1\n").as_deref(),
        Some("Lean.Parser.Command.eval")
    );
    // `decide`: a door only when the configuration may select `native`.
    assert_eq!(first_door("example : 1 = 1 := by decide\n"), None);
    assert_eq!(first_door("example : 1 = 1 := by decide -native\n"), None);
    assert_eq!(first_door("example : 1 = 1 := by decide +kernel\n"), None);
    assert_eq!(
        first_door("example : 1 = 1 := by decide (native := false)\n"),
        None
    );
    for c in [
        "+native",
        "+«native»",
        "(native := true)",
        "(native := b)",
        "(config := {})",
    ] {
        assert_eq!(
            first_door(&format!("example : 1 = 1 := by decide {c}\n")).as_deref(),
            Some("Lean.Parser.Tactic.decide"),
            "{c}"
        );
    }
    // A Verso docstring body: the port's parser builds the node where `doc.verso` is true
    // at the docstring (`Lean/DocString/Parser.lean:2248-2283`), as Lean's does.
    assert_eq!(first_door("/-- a -/ def x := 1\n"), None);
    assert_eq!(
        first_door("set_option doc.verso true\n/-- a -/ def x := 1\n").as_deref(),
        Some("Lean.Parser.Command.versoCommentBody")
    );
    // The right side of a template rule (K1/K2): searched inside its quotation.
    let rhs = |text: &str| {
        parse(text)
            .iter()
            .filter_map(rule_right_sides)
            .flatten()
            .find_map(rule_rhs_door)
            .map(|k| k.to_string())
    };
    assert_eq!(
        rhs("macro_rules | `(tactic| trivial) => `(tactic| decide +native)\n").as_deref(),
        Some("Lean.Parser.Tactic.decide")
    );
    assert_eq!(
        rhs("macro_rules | `(tactic| trivial) => `(tactic| decide)\n"),
        None
    );
    // `binder_predicate`'s right side is a `macro_rules` right side (finding R2A-F1).
    assert_eq!(
        rhs("binder_predicate x \" >>> \" y:term => `($x > $y ∧ (by native_decide : True))\n")
            .as_deref(),
        Some("Lean.Parser.Tactic.nativeDecide")
    );
    // A door on the left side only: the rule rewrites it away.
    assert_eq!(
        rhs("macro_rules | `(tactic| native_decide) => `(tactic| rfl)\n"),
        None
    );
    assert_eq!(
        rhs("notation \"nd\" => (by native_decide : 1 = 1)\n").as_deref(),
        Some("Lean.Parser.Tactic.nativeDecide")
    );
    assert_eq!(rhs("notation \"one\" => (1 : Nat)\n"), None);
    assert_eq!(
        rhs("macro \"t\" : tactic => `(tactic| native_decide)\n").as_deref(),
        Some("Lean.Parser.Tactic.nativeDecide")
    );
    // The content of a quotation is data at its command.
    assert_eq!(
        first_door("macro \"t\" : tactic => `(tactic| native_decide)\n"),
        None
    );
}

/// A `decide` node whose second child is not an `optConfig` node of the expected shape (an
/// application, an identifier, an atom) may select `native`: the test cannot read it, so it
/// is a door (C).
#[test]
fn decide_with_another_second_child_is_a_door() {
    let decide = Name::dotted("Lean.Parser.Tactic.decide");
    for second in [
        Syntax::mk_node(Name::dotted("Lean.Parser.Term.app"), vec![]),
        Syntax::mk_ident(Name::mk_simple("native")),
        Syntax::mk_atom("+native"),
        Syntax::mk_node(
            Name::dotted("Lean.Parser.Tactic.optConfig"),
            vec![Syntax::mk_null_node(vec![Syntax::mk_node(
                Name::dotted("Lean.Parser.Term.app"),
                vec![],
            )])],
        ),
    ] {
        let node = Syntax::mk_node(decide.clone(), vec![Syntax::mk_atom("decide"), second]);
        assert!(decide_may_run_native(&node), "{node:?}");
        assert_eq!(door_kind_in(&node), Some(decide.clone()), "{node:?}");
    }
    // The control: an empty `optConfig` is no door.
    let node = Syntax::mk_node(
        decide.clone(),
        vec![
            Syntax::mk_atom("decide"),
            Syntax::mk_node(
                Name::dotted("Lean.Parser.Tactic.optConfig"),
                vec![Syntax::mk_null_node(vec![])],
            ),
        ],
    );
    assert!(!decide_may_run_native(&node));
}

/// A summary of a module outside the toolchain over `Init`, with the facts rule E reads set
/// to "none" and one theorem `My.c`.
fn recorded_summary() -> crate::frontend::summary::ModuleSummary {
    use crate::frontend::summary::{ModuleSummary, SummaryDecl, SummaryImport};
    let mut s = ModuleSummary::new(Name::dotted("My.Base"), false);
    s.imports.push(SummaryImport::plain(Name::dotted("Init")));
    s.namespaces.push(Name::dotted("My"));
    s.decls.push(SummaryDecl {
        name: Name::dotted("My.c"),
        protected: false,
        exported: true,
    });
    s.command_rules = Some(Vec::new());
    s.user_code = Some(Vec::new());
    s.auto_tactic_kinds = Some(Vec::new());
    s.simprocs = Some(Vec::new());
    s.text_eval_hatches = Some(Vec::new());
    s
}

/// The first gap of a file over one summary.
fn gap_over(
    summary: crate::frontend::summary::ModuleSummary,
    text: &str,
) -> Option<crate::frontend::StateGap> {
    use crate::frontend::layered::{Layered, ModuleSource};
    let toolchain = crate::frontend::toolchain::Toolchain::shipped().expect("shipped data");
    let source: std::sync::Arc<dyn ModuleSource> =
        std::sync::Arc::new(Layered::new(toolchain, vec![summary]).expect("the summary"));
    let out = Frontend::new(source).parse_file(text, &FileConfig::plain("U.lean"));
    out.commands
        .last()
        .map_or(&out.header.after, |c| &c.after)
        .unknown
        .clone()
}

/// A summary outside the toolchain that does not record `user_code`, `auto_tactic_kinds` or
/// `text_eval_hatches` leaves every importer's header the gap `UserCodeNotRecorded` (step S4i's staged patch,
/// applied in S4j); with both recorded as empty the importer is known.
#[test]
fn unrecorded_rule_e_facts_are_a_header_gap() {
    use crate::frontend::StateGapCause;
    let text = "import My.Base\nopen My\n";
    assert_eq!(gap_over(recorded_summary(), text), None);
    // 2: `text_eval_hatches` (finding R2A-N1 of the second review).
    for unrecorded in [0, 1, 2] {
        let mut s = recorded_summary();
        match unrecorded {
            0 => s.user_code = None,
            1 => s.auto_tactic_kinds = None,
            _ => s.text_eval_hatches = None,
        }
        let gap = gap_over(s, text).expect("a gap");
        assert_eq!(gap.command_index, None);
        assert_eq!(
            gap.cause,
            StateGapCause::UserCodeNotRecorded {
                module: Name::dotted("My.Base")
            }
        );
    }
}

/// `attribute [simp] c` on a constant of an import outside the toolchain: an `R-if-simproc`
/// row, a registration when that import does not record its simprocs (the port cannot
/// tell), none when every such import records none (the toolchain's own summaries, which
/// record no simprocs, are not asked).
#[test]
fn simp_on_an_imported_constant_asks_the_non_toolchain_summaries() {
    use crate::frontend::summary::UserCodeEntry;
    use crate::frontend::StateGapCause;
    let text = "import My.Base\nattribute [simp] My.c\n";
    assert_eq!(gap_over(recorded_summary(), text), None);
    let mut s = recorded_summary();
    s.simprocs = None;
    let gap = gap_over(s, text).expect("a gap");
    assert_eq!(gap.command_index, Some(0));
    match gap.cause {
        StateGapCause::UserCodeInForce {
            entry: UserCodeEntry::Attribute { attr, .. },
        } => assert_eq!(attr, Name::mk_simple("simp")),
        other => panic!("{other:?}"),
    }
}
