//! **A rule that makes an attribute is user code in force** (step S4w, part B, package 9, fix
//! turn 7). `elabAttr` (`Lean/Elab/Attributes.lean`, lines 51-62) expands the macros of an
//! attribute before it takes its name. So `macro_rules (kind := X.simp) | `(attr| zzat $k) =>
//! `(attr| macro $k)` puts a function into `macroAttribute` wherever `@[zzat k]` stands: in a
//! template, in a tactic default, behind an `open … in`, where the attribute was asked before
//! the rule was in force or no command shows it. The rule is therefore judged by the attribute
//! it makes, at its own command (`attribute_made` of `src/frontend/usercode/rule_attrs.rs`):
//! user code in force, unless it makes exactly one written attribute that evaluates nothing of
//! the user. A parser attribute is exempt on a declaration and in an `attribute` command, not on
//! a `let rec`.
//!
//! An attribute that is WRITTEN in no instance (inside another attribute, in the argument of a
//! term) is asked at the command that writes it (`outside_an_instance`, fix turn 8): a rule can
//! put it into an instance, since Lean does not check the kinds of a splice's elements, and it
//! names the attribute by the last component of the node's kind, whatever the node's category.
//!
//! - [`ROWS`]: the inputs with an answer of real Lean. In each but six, code of the file runs
//!   and a token exists behind it that Lean refuses to read as a name; an earlier form of the
//!   port called the state known without that error;
//! - [`FORMS`]: the forms of the rule, as text. No answer of Lean: they hold that the port names
//!   the gap at that command;
//! - [`FOLLOWED`]: rules that stay followed, as text (no answer of Lean), and [`CONTROLS`]: files
//!   that stay known to the end, every error equal to Lean's.

#[path = "common/mod.rs"]
mod common;
#[allow(dead_code)]
#[path = "plain_support/mod.rs"]
mod plain_support;

use oxilean_syntax::frontend::summary::ModuleSummary;
use oxilean_syntax::frontend::Frontend;
use plain_support::gaps::{check_gap, lean_errors, parse, port_errors, sources, summaries_of, At};
use plain_support::{dir, gap_of, layered, read};

/// The words of the cause: the rule makes the attribute `macro`.
const MAKES_MACRO: &[&str] = &[
    "UserCodeInForce",
    "Rule",
    "Command.macro_rules",
    "\"attribute macro on the right side\"",
];
/// The attribute stands on a `let rec` of the command.
const PARSER_ON_LET_REC: &[&str] = &["UserCodeInForce", "Attribute", "attr: `term_parser"];

/// One input: the modules of `src/` in the order they are built, the file of `use/`, the gap,
/// the words of its cause.
type Row = (
    &'static [&'static str],
    &'static str,
    At,
    &'static [&'static str],
);

/// The rule holds the attribute `macro` inside another one, or a term that names it.
const MACRO_INSIDE: &[&str] = &["UserCodeInForce", "Rule", "marker attribute macro on"];

/// The inputs with an answer of real Lean (`lean/<input>.txt`).
const ROWS: &[Row] = &[
    // A scoped rule, in force only where the namespace is open: behind `open Q in` before a
    // `let rec`, before a template's use, before a tactic default runs.
    (&[], "t7_s1", At::Command("scoped macro_rules"), MAKES_MACRO),
    (&[], "t7_s2", At::Command("scoped macro_rules"), MAKES_MACRO),
    (&[], "t7_s3", At::Command("scoped macro_rules"), MAKES_MACRO),
    // The rule after the text that uses it: a template of `macro`, of `macro_rules`, of
    // `notation` (`t7_comb3`, with a rule for `command_elab` and rules for the toolchain's
    // `Attr.simple` behind it), of `binder_predicate`; the attribute inside another one.
    (&[], "t7_h1z", At::Command("macro_rules"), MAKES_MACRO),
    (
        &[],
        "t7_h4",
        At::Command("macro_rules (kind := X.simp)"),
        MAKES_MACRO,
    ),
    (&[], "t7_comb3", At::Command("macro_rules"), MAKES_MACRO),
    (&[], "t7_binp", At::Command("macro_rules"), MAKES_MACRO),
    (&[], "t7_nest", At::Command("macro \"zzmk"), MACRO_INSIDE),
    // A rule for an attribute of the toolchain (`inline`), and a local one.
    (
        &[],
        "t7_a4h_tpl",
        At::Command("set_option hygiene false in\nmacro_rules"),
        MAKES_MACRO,
    ),
    (
        &[],
        "t7_local",
        At::Command("local macro_rules"),
        MAKES_MACRO,
    ),
    // The right side by the parser's name, and a term whose kind ends in `macro` (Lean:
    // "Unexpected attribute argument": no code runs there, the port does not ask which kinds an
    // attribute refuses).
    (&[], "t7_name", At::Command("macro_rules"), MAKES_MACRO),
    (&[], "t7_term", At::Command("macro_rules"), MACRO_INSIDE),
    // A command's template that holds the rule: the attribute is written in the template.
    (
        &[],
        "t7_cmdtpl",
        At::Command("set_option hygiene false in\nmacro \"zzgen"),
        MACRO_INSIDE,
    ),
    // The rule in an import, in an importer of the template, in a module beside, scoped in an
    // import.
    (&["T7K"], "t7_h1k_use", At::Header("T7K"), MAKES_MACRO),
    (
        &["T7A"],
        "t7_h1a_use",
        At::Command("macro_rules"),
        MAKES_MACRO,
    ),
    (
        &["T7Rt", "T7Ru", "T7Rv"],
        "t7_r_use",
        At::Header("T7Ru"),
        MAKES_MACRO,
    ),
    (&["T7Sq"], "t7_sq_use", At::Header("T7Sq"), MAKES_MACRO),
    // The function names a function of a `let rec` at run time: Lean accepts the file, and the
    // port read a token `zz1` that a refused `syntax` had not left (a false error).
    (
        &[],
        "t7_m1",
        At::Command("macro_rules (kind := X.simp)"),
        MAKES_MACRO,
    ),
    // A parser attribute on a `let rec`: of a command, of a template, of a tactic default.
    (&[], "t7_p1", At::Command("def zzuse"), PARSER_ON_LET_REC),
    (
        &[],
        "t7_p2",
        At::Command("macro \"zzmk\""),
        &["UserCodeInForce", "marker attribute term_parser on"],
    ),
    (&[], "t7_p3", At::Command("def zzd"), PARSER_ON_LET_REC),
    // The rule of a harmless attribute is followed, its USE is a gap as before (the name Lean
    // applies there is the rule's): a cost, Lean accepts the file.
    (
        &[],
        "t7_zzin_use",
        At::Command("@[zzin]"),
        &["UserCodeInForce", "Attribute", "attrZzin"],
    ),
    // A user's node that holds an attribute, put into the instance of a `let rec` by a splice:
    // a parser attribute, `term_elab`, `macro` (Lean accepts the last file: a false error).
    (&[], "t8_d5", At::Command("def zzuse"), PARSER_ON_LET_REC),
    (
        &[],
        "t8_d6",
        At::Command("def zzuse"),
        &["UserCodeInForce", "Attribute", "attr: `term_elab"],
    ),
    (
        &[],
        "t8_d7",
        At::Command("def zzuse"),
        &["UserCodeInForce", "Attribute", "attr: `macro"],
    ),
    // An attribute inside another one, whose kind is a term's when its rule is made: in one
    // file, in two modules that do not import each other.
    (&[], "t8_e1", At::Command("macro \"zzmk"), MACRO_INSIDE),
    (
        &["T8Ma", "T8Mb"],
        "t8_e3_use",
        At::Header("T8Mb"),
        MACRO_INSIDE,
    ),
    // A command held by a term of a user's kind `X.quot`: no quotation.
    (
        &[],
        "t8_q3",
        At::Command("macro \"zzp\""),
        &["UserCodeInForce", "marker attribute term_parser on"],
    ),
    // A TERM whose kind ends in the name of an attribute that takes any node (`doc_role`), put
    // into an instance by a splice: Lean applies it, and the docstring finds the role.
    (
        &[],
        "t8_role",
        At::Command("def zzuse"),
        &["UserCodeInForce", "Attribute", "attr: `doc_role"],
    ),
    // The attribute inside an attribute of a `local syntax`.
    (&[], "t8_j1", At::Command("macro \"zzmk"), MACRO_INSIDE),
    // `(kind := X.c)` is the private kind of the `local syntax`, not the public one further out.
    // A cost: Lean refuses the pattern `_` under `(kind := …)` and adds no rule.
    (
        &[],
        "t8_k1",
        At::Command("zzk"),
        &["ElabCommandEffectUnknown"],
    ),
    // The same with a pattern of the kind: Lean adds the rule, whose text makes a token. The port
    // called these known without the error before the private kinds were tried (step S4w, part B,
    // entry `t8_k1b`): a rule of the private kind that counts for the public one leaves `zzk`
    // without an effect. In a file with `module`; the kind of a `private def`; and the pattern of
    // the PUBLIC kind under the private name (`t8_k1b_root`: every kind may then have the rule, the
    // next command is the gap).
    (
        &[],
        "t8_k1b",
        At::Command("zzk"),
        &["ElabCommandEffectUnknown"],
    ),
    (
        &[],
        "t8_k1b_module",
        At::Command("zzk"),
        &["ElabCommandEffectUnknown"],
    ),
    (
        &[],
        "t8_k1b_def",
        At::Command("zzk"),
        &["ElabCommandEffectUnknown"],
    ),
    (
        &[],
        "t8_k1b_root",
        At::Command("end N"),
        &["ElabCommandEffectUnknown"],
    ),
];

/// The rows whose gap is the rule's own entry of [`ROWS`]: all but the parser attributes, the use
/// of a harmless one and what is written in no instance.
#[cfg(feature = "instrument-faults")]
fn is_rule_row(id: &str) -> bool {
    let other = [
        "t7_nest",
        "t7_term",
        "t7_cmdtpl",
        "t7_p1",
        "t7_p2",
        "t7_p3",
        "t7_zzin_use",
    ];
    !(other.contains(&id) || id.starts_with("t8_"))
}

/// The files that stay known to the end.
const CONTROLS: &[(&[&str], &str)] = &[(&[], "t7_ctl"), (&["T7C"], "t7_impctl")];

/// Ordinary files that stay known to the end: attributes of declarations, attributes made by
/// rules, notations and macros of terms and tactics, a parser written by hand, a category of its
/// own. Compared are the parser's errors (one, at the file's last line): Lean's elaborator
/// refuses a few of the declarations, which changes nothing the parser reads.
const ORDINARY: &[&str] = &["t8_ctl1", "t8_ctl2"];

/// What the texts of [`FORMS`] and [`FOLLOWED`] stand behind.
const HEAD: &str = "import Lean\nopen Lean\nsyntax (name := zzK) \"zzk\" : command\n\
    syntax (name := X.simp) \"zzat \" ident : attr\n\
    syntax (name := X.inline) \"zzin \" attr : attr\n\
    syntax (name := zzT) \"zzt\" : term\n";

/// The forms of a rule that makes an attribute: what follows [`HEAD`], the command of the gap,
/// words of its cause.
const FORMS: &[(&str, &str, &str, &[&str])] = &[
    (
        "a macro command of the category",
        "macro \"zza\" : attr => `(attr| macro zzK)\n",
        "macro \"zza\"",
        &["Command.macro,", "\"attribute macro on"],
    ),
    (
        "scoped",
        "namespace Q\nscoped macro \"zza\" : attr => `(attr| macro zzK)\nend Q\n",
        "scoped macro",
        &["Command.macro,", "\"attribute macro on"],
    ),
    (
        "local",
        "local macro \"zza\" : attr => `(attr| macro zzK)\n",
        "local macro",
        &["Command.macro,", "\"attribute macro on"],
    ),
    (
        "by the parser's name",
        "macro \"zza\" : attr => `(Lean.Parser.Attr.macro| macro zzK)\n",
        "macro \"zza\"",
        &["\"attribute macro on"],
    ),
    (
        "a parser attribute",
        "macro \"zza\" : attr => `(attr| term_parser)\n",
        "macro \"zza\"",
        &["\"attribute term_parser on"],
    ),
    (
        "simp: the rule does not say what it is put on",
        "macro \"zza\" : attr => `(attr| simp)\n",
        "macro \"zza\"",
        &["\"attribute simp on"],
    ),
    (
        "a name that is no attribute of the toolchain",
        "macro \"zza\" : attr => `(attr| zznone)\n",
        "macro \"zza\"",
        &["\"attribute zznone on"],
    ),
    (
        "an antiquotation that stands for the attribute",
        "macro \"zza \" a:attr : attr => `(attr| $a)\n",
        "macro \"zza \"",
        &["\"attribute on"],
    ),
    (
        "an attribute inside a harmless one",
        "macro \"zza\" : attr => `(attr| zzin macro zzK)\n",
        "macro \"zza\"",
        &["marker attribute macro on"],
    ),
    (
        "an antiquotation inside a harmless one",
        "macro \"zza \" a:attr : attr => `(attr| zzin $a)\n",
        "macro \"zza \"",
        &["\"attribute inline on"],
    ),
    (
        "a right side of another category",
        "macro \"zza\" : attr => `(zzt)\n",
        "macro \"zza\"",
        &["\"rule of an attribute\""],
    ),
    (
        "a harmless alternative before",
        "macro_rules | `(attr| zzat a) => `(attr| inline) | `(attr| zzat $k) => `(attr| macro $k)\n",
        "macro_rules",
        &["\"attribute macro on"],
    ),
    (
        "the rule of a term",
        "macro_rules | `(zzt) => `(attr| macro zzK)\n",
        "macro_rules",
        &["\"attribute macro on"],
    ),
    (
        "a binder predicate",
        "binder_predicate x \" zzbp\" => `(attr| macro zzK)\n",
        "binder_predicate",
        &["Command.binderPredicate", "\"attribute macro on"],
    ),
    (
        "a notation with a parser attribute on a let rec",
        "set_option quotPrecheck false in\nnotation \"zzn\" => (let rec @[term_parser] zzp : Nat := 1; zzp)\n",
        "set_option",
        &["Command.notation", "marker attribute term_parser"],
    ),
    (
        "a kind named beside a pattern that shows none",
        "macro_rules (kind := X.simp) | _ => `(zzt)\n",
        "macro_rules",
        &["\"rule of an attribute\""],
    ),
    (
        "a kind of a scoped syntax that is not active",
        "namespace Q\nscoped syntax (name := zzs) \"zzs\" : attr\nend Q\nmacro_rules (kind := Q.zzs) | _ => `(zzt)\n",
        "macro_rules",
        &["\"rule of an attribute\""],
    ),
    (
        "a kind of a local syntax before a term's kind of that name",
        "namespace N\nlocal syntax (name := zzT) \"zzs\" : attr\nmacro_rules (kind := zzT) | `(attr| zzs) => `(zzt)\nend N\n",
        "macro_rules",
        &["\"rule of an attribute\""],
    ),
    (
        "a kind that does not resolve",
        "macro_rules (kind := zzNone) | _ => `(zzt)\n",
        "macro_rules",
        &["\"may be a rule of an attribute\""],
    ),
    (
        "a parser of the category registered by hand",
        "@[attr_parser] def zzp : Parser.Parser := Parser.leadingNode `zzT Parser.maxPrec \"zzq\"\n",
        "@[attr_parser]",
        &["Attribute", "attr: `attr_parser"],
    ),
    (
        "a parser attribute on a function of a where",
        "def zzu : Nat := 1\nwhere @[term_parser] zzp : Nat := 1\n",
        "def zzu",
        &["Attribute", "attr: `term_parser"],
    ),
    (
        "a parser attribute on a declaration a term holds",
        "syntax \"zzc \" command : term\nmacro_rules | `(zzc $_c) => `(1)\ndef zzu : Nat := zzc @[term_parser] def zzp : Nat := 1\n",
        "def zzu",
        &["Attribute", "attr: `term_parser"],
    ),
    (
        "a command held by a term of any kind",
        "syntax \"zzr \" command : term\nmacro_rules | `(zzr $_c) => `(1)\nmacro (name := X.quoz) \"zzq \" c:command : term => `(zzr $c)\nmacro \"zzp\" : term => `(zzq @[term_parser] def zzP : Parser.Parser := Parser.symbol \"zzold\")\n",
        "macro \"zzp\"",
        &["marker attribute term_parser on"],
    ),
    (
        "an attribute inside another one, on a declaration",
        "@[zzin macro zzK] def zzf : Nat := 1\n",
        "@[zzin",
        &["Attribute", "attr: `macro"],
    ),
    (
        "an attribute inside another one, in an attribute command",
        "attribute [zzin term_parser] Nat.add\n",
        "attribute",
        &["Attribute", "attr: `term_parser"],
    ),
    (
        "an attribute as the argument of a term",
        "syntax \"zza \" attr : term\nmacro_rules | `(zza $_a) => `(1)\ndef zzu : Nat := zza macro zzK\n",
        "def zzu",
        &["Attribute", "attr: `macro"],
    ),
    (
        "a term whose kind ends in the name of an attribute that runs code",
        "syntax (name := X.frameproc) \"zzf\" : term\nmacro_rules | `(zzf) => `(1)\ndef zzu : Nat := zzf\n",
        "def zzu",
        &["Attribute", "attr: `frameproc"],
    ),
    (
        "such a term on the right side of a rule",
        "syntax (name := X.frameproc) \"zzf\" : term\nmacro \"zzm\" : term => `(zzf)\n",
        "macro \"zzm\"",
        &["marker attribute frameproc on"],
    ),
];

/// Rules that stay followed: one harmless attribute, written out; rules of terms and tactics.
const FOLLOWED: &[(&str, &str)] = &[
    ("inline", "macro \"zza\" : attr => `(attr| inline)\n"),
    (
        "inline by the parser's name",
        "macro_rules (kind := X.simp) | `(attr| zzat $_k) => `(Lean.Parser.Attr.simple| inline)\n",
    ),
    (
        "an antiquotation that is no attribute",
        "macro \"zza \" s:str : attr => `(attr| deprecated $s:str)\n",
    ),
    (
        "a harmless attribute inside none",
        "macro_rules | `(attr| zzat $_k) => `(attr| reducible)\n",
    ),
    (
        "a rule of a term by its kind",
        "macro_rules (kind := zzT) | _ => `(1)\n",
    ),
    (
        "a rule of a scoped term that is not active",
        "namespace Q\nscoped syntax (name := zzs) \"zzs\" : term\nend Q\nmacro_rules (kind := Q.zzs) | _ => `(1)\n",
    ),
    (
        "a parser attribute on a declaration",
        "@[term_parser] def zzp : Parser.Parser := leading_parser \"zzq\"\n",
    ),
    (
        "a parser attribute on a declaration that a rule makes",
        "macro \"zzc\" : command => `(@[term_parser] def zzp : Parser.Parser := leading_parser \"zzq\")\n",
    ),
    (
        "a harmless attribute inside another one",
        "@[zzin noinline] def zzf : Nat := 1\n",
    ),
    (
        "a term whose kind ends in the name of a harmless attribute",
        "syntax (name := Y.noinline) \"zzy\" : term\nmacro_rules | `(zzy) => `(1)\ndef zzu : Nat := zzy\n",
    ),
    (
        "the toolchain's tactics that share an attribute's name",
        "example (a b : Nat) (h : a < b) : a ≤ b := by lia\nexample : 1 + 0 = 1 := by simp\n",
    ),
];

/// The forms across an import: the module `ZzE`, whose entry its importers get at the header.
const IMPORTED: &[(&str, &str)] = &[
    (
        "global",
        "import Lean\nmacro \"zza\" : attr => `(attr| macro zzK)\n",
    ),
    (
        "scoped",
        "import Lean\nnamespace Q\nscoped macro \"zza\" : attr => `(attr| macro zzK)\nend Q\n",
    ),
    // Lean exports no local entry: a cost.
    (
        "local",
        "import Lean\nlocal macro \"zza\" : attr => `(attr| macro zzK)\n",
    ),
];

/// The uses of an attribute whose rule is followed: the module `ZzE` (empty: none), the text.
/// The gap stands at the use, named by the kind: the name Lean applies is the rule's (`ext`,
/// which declares `ZzS.ext`), not the node's (`simp`).
const USES: &[(&str, &str, &str)] = &[
    (
        "the use of the file's rule",
        "",
        "import Lean\nsyntax (name := X.simp) \"zzat \" ident : attr\n\
         macro_rules | `(attr| zzat $_k) => `(attr| ext)\n\
         @[zzat a] structure ZzS where\n  x : Nat\n",
    ),
    (
        "the use of an import's rule",
        "import Lean\nsyntax (name := X.simp) \"zzat \" ident : attr\n\
         macro_rules | `(attr| zzat $_k) => `(attr| ext)\n",
        "import ZzE\n@[zzat a] structure ZzS where\n  x : Nat\n",
    ),
];

fn shipped(summaries: Vec<ModuleSummary>) -> Frontend {
    Frontend::new(layered(summaries))
}

fn text_of(id: &str) -> String {
    read(&dir().join("use").join(format!("{id}.lean")))
}

/// The differences of everything that names a gap, under its label.
fn gap_differences(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> Vec<(&'static str, Vec<String>)> {
    let mut out = Vec::new();
    for &(modules, id, at, words) in ROWS {
        let frontend = frontend_of(summaries_of(frontend_of, &sources(modules)));
        let text = text_of(id);
        let run = parse(&frontend, id, &text);
        out.push((id, check_gap(id, &run, &text, at, words)));
    }
    let plain = frontend_of(Vec::new());
    for &(name, after, prefix, words) in FORMS {
        let text = format!("{HEAD}{after}");
        let run = parse(&plain, "ZzForm", &text);
        out.push((
            name,
            check_gap(name, &run, &text, At::Command(prefix), words),
        ));
    }
    for &(name, module) in IMPORTED {
        let summaries = summaries_of(frontend_of, &[("ZzE", module.to_owned())]);
        let text = "import ZzE\nexample : Nat := 1\n";
        let run = parse(&frontend_of(summaries), "ZzForm", text);
        let words = &["UserCodeInForce", "\"attribute macro on"];
        out.push((name, check_gap(name, &run, text, At::Header("ZzE"), words)));
    }
    out
}

/// The differences of [`USES`], and whether the text is known to the end.
fn use_differences(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> Vec<(&'static str, Vec<String>, bool)> {
    let mut out = Vec::new();
    for &(name, module, text) in USES {
        let modules: &[(&str, String)] = &[("ZzE", module.to_owned())];
        let modules = if module.is_empty() { &[] } else { modules };
        let run = parse(
            &frontend_of(summaries_of(frontend_of, modules)),
            "ZzForm",
            text,
        );
        let words = &["UserCodeInForce", "Attribute", "attr: `X.simp"];
        let d = check_gap(name, &run, text, At::Command("@[zzat a]"), words);
        out.push((name, d, gap_of(&run).is_none()));
    }
    out
}

/// The parser's errors among `errors`.
fn parser_errors(errors: Vec<(String, String)>) -> Vec<(String, String)> {
    errors
        .into_iter()
        .filter(|(_, t)| t.starts_with("unexpected token"))
        .collect()
}

/// The differences of everything that is followed, under its label.
fn followed_differences(
    frontend_of: &dyn Fn(Vec<ModuleSummary>) -> Frontend,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for &(modules, id) in CONTROLS {
        let frontend = frontend_of(summaries_of(frontend_of, &sources(modules)));
        let run = parse(&frontend, id, &text_of(id));
        if let Some(gap) = gap_of(&run) {
            out.push((id, format!("a gap: {gap:?}")));
        }
        let (ours, lean) = (port_errors(&run), lean_errors(id));
        assert!(!lean.is_empty(), "{id}: nothing compared");
        if ours != lean {
            out.push((id, format!("errors {ours:?}, Lean's {lean:?}")));
        }
    }
    let plain = frontend_of(Vec::new());
    for &id in ORDINARY {
        let run = parse(&plain, id, &text_of(id));
        if let Some(gap) = gap_of(&run) {
            out.push((id, format!("a gap: {gap:?}")));
        }
        let (ours, lean) = (
            parser_errors(port_errors(&run)),
            parser_errors(lean_errors(id)),
        );
        assert_eq!(lean.len(), 1, "{id}: nothing compared");
        if ours != lean {
            out.push((id, format!("errors {ours:?}, Lean's {lean:?}")));
        }
    }
    for &(name, after) in FOLLOWED {
        let run = parse(&plain, "ZzForm", &format!("{HEAD}{after}"));
        if let Some(gap) = gap_of(&run) {
            out.push((name, format!("a gap: {gap:?}")));
        }
    }
    out
}

#[test]
fn a_rule_that_makes_an_attribute_is_user_code_in_force() {
    let out: Vec<String> = gap_differences(&shipped)
        .into_iter()
        .flat_map(|(label, d)| d.into_iter().map(move |l| format!("{label}: {l}")))
        .collect();
    assert!(out.is_empty(), "differences:\n{}", out.join("\n"));
}

#[test]
fn the_rules_of_harmless_attributes_stay_followed() {
    let out = followed_differences(&shipped);
    assert!(out.is_empty(), "differences: {out:#?}");
}

/// A followed rule changes the name Lean applies: its use is a gap (the question of
/// `attribute_as_elaborated` is not made superfluous by the one about the rule).
#[test]
fn the_use_of_a_followed_rule_is_a_gap() {
    for (name, d, _) in use_differences(&shipped) {
        assert!(d.is_empty(), "{name}: {d:?}");
    }
}

/// The planted fault `AttrMacrosIgnored` (step S4l, entry 1: the attribute named from the node
/// as parsed): both uses are known, though the attribute applied is another one.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_attr_macros_ignored_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let faulty = |s| shipped(s).with_fault(FrontendFault::AttrMacrosIgnored);
    for (name, d, known) in use_differences(&faulty) {
        assert!(!d.is_empty() && known, "{name}: {d:?}");
    }
}

/// In every row but six the code ran in real Lean: the token it adds exists behind it. In
/// `t7_term` the attribute refuses the node, in `t8_k1` Lean refuses the rule; it accepts `t7_m1`,
/// `t8_d7`, `t7_zzin_use` and `t8_role` (whose token does not outlive the docstring).
#[test]
fn lean_ran_the_code_of_the_rows() {
    for &(_, id, _, _) in ROWS {
        let ran = lean_errors(id)
            .iter()
            .any(|(_, t)| t.starts_with("unexpected token 'zzold"));
        let quiet = [
            "t7_term",
            "t7_m1",
            "t8_d7",
            "t7_zzin_use",
            "t8_role",
            "t8_k1",
        ]
        .contains(&id);
        assert_eq!(ran, !quiet, "{id}");
    }
}

/// With `fault`: the labels of the gaps that are not as expected, and the rows that are known to
/// the end where the port's parser errors are not Lean's (a wrong known state).
#[cfg(feature = "instrument-faults")]
fn red_and_wrong(
    fault: oxilean_syntax::frontend::FrontendFault,
) -> (Vec<&'static str>, Vec<&'static str>) {
    let faulty = |s| shipped(s).with_fault(fault);
    let red = gap_differences(&faulty)
        .into_iter()
        .filter(|(_, d)| !d.is_empty())
        .map(|(label, _)| label)
        .collect();
    let wrong = ROWS
        .iter()
        .filter(|(modules, id, _, _)| {
            let frontend = faulty(summaries_of(&faulty, &sources(modules)));
            let run = parse(&frontend, id, &text_of(id));
            gap_of(&run).is_none()
                && parser_errors(port_errors(&run)) != parser_errors(lean_errors(id))
        })
        .map(|(_, id, _, _)| *id)
        .collect();
    (red, wrong)
}

/// The planted fault `RuleAttributeNotAsked` (R1 left out): every row and form whose gap is the
/// rule's own entry is red, and the rows are known and wrong again.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_rule_attribute_not_asked_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (red, wrong) = red_and_wrong(FrontendFault::RuleAttributeNotAsked);
    let rows = ROWS.iter().map(|(_, id, _, _)| *id);
    let expected: Vec<&str> = rows
        .filter(|id| is_rule_row(id))
        .chain(
            FORMS
                .iter()
                .filter(|(_, _, _, words)| {
                    let other = |w: &&str| *w == "Attribute" || w.starts_with("marker");
                    !words.iter().any(other)
                })
                .map(|(name, _, _, _)| *name),
        )
        .chain(IMPORTED.iter().map(|(name, _)| *name))
        .collect();
    assert_eq!(red, expected);
    assert_eq!(wrong, WRONG_WITHOUT_THE_QUESTION);
}

/// The rows that are known to the end without the question while Lean's parser says something
/// else (from a run of the test above).
#[cfg(feature = "instrument-faults")]
const WRONG_WITHOUT_THE_QUESTION: &[&str] = &[
    "t7_s1",
    "t7_s2",
    "t7_s3",
    "t7_h1z",
    "t7_h4",
    "t7_binp",
    "t7_a4h_tpl",
    "t7_local",
    "t7_name",
    "t7_h1k_use",
    "t7_h1a_use",
    "t7_r_use",
    "t7_sq_use",
    "t7_m1",
];

/// The planted fault `RuleAttributeAlwaysEntry` (R1 without its exception): the rules of one
/// harmless attribute are gaps; the rules of terms and the gaps are as they were.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_rule_attribute_always_entry_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let faulty = |s| shipped(s).with_fault(FrontendFault::RuleAttributeAlwaysEntry);
    let followed = followed_differences(&faulty);
    let mut turned: Vec<&str> = followed.iter().map(|(label, _)| *label).collect();
    turned.dedup();
    assert_eq!(
        turned,
        [
            "t7_ctl",
            "t7_impctl",
            "t8_ctl1",
            "inline",
            "inline by the parser's name",
            "an antiquotation that is no attribute",
            "a harmless attribute inside none",
        ],
        "{followed:#?}"
    );
}

/// The planted fault `ParserAttributesExemptEverywhere` (R4 left out): the parser attributes on
/// a `let rec` and in a command that a term holds are no entry, and the rows are known and wrong.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_parser_attributes_exempt_everywhere_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (red, wrong) = red_and_wrong(FrontendFault::ParserAttributesExemptEverywhere);
    assert_eq!(
        red,
        [
            "t7_p1",
            "t7_p2",
            "t7_p3",
            "t8_q3",
            "a notation with a parser attribute on a let rec",
            "a parser attribute on a function of a where",
            "a parser attribute on a declaration a term holds",
            "a command held by a term of any kind",
        ]
    );
    assert_eq!(wrong, ["t7_p1", "t7_p2", "t7_p3", "t8_q3"]);
}

/// The planted fault `AttributeOutsideInstanceNotAsked`: an attribute that stands in no instance
/// is asked nowhere, and the rows are known and wrong again (`t7_nest`, `t7_cmdtpl` and `t8_j1`:
/// a gap at a later command, `t8_role` at the docstring that runs the role, `t7_term` for another
/// reason).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_attribute_outside_instance_not_asked_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (red, wrong) = red_and_wrong(FrontendFault::AttributeOutsideInstanceNotAsked);
    assert_eq!(
        red,
        [
            "t7_nest",
            "t7_term",
            "t7_cmdtpl",
            "t8_d5",
            "t8_d6",
            "t8_d7",
            "t8_e1",
            "t8_e3_use",
            "t8_role",
            "t8_j1",
            "an attribute inside a harmless one",
            "an attribute inside another one, on a declaration",
            "an attribute inside another one, in an attribute command",
            "an attribute as the argument of a term",
            "a term whose kind ends in the name of an attribute that runs code",
            "such a term on the right side of a rule",
        ]
    );
    assert_eq!(wrong, ["t8_d5", "t8_d6", "t8_d7", "t8_e1", "t8_e3_use"]);
}

/// The planted fault `UserQuotKeepsCommand`: the content of a term of a user's kind `X.quot` is
/// a command, its parser attribute exempt: exactly that row is known and wrong again.
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_user_quot_keeps_command_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (red, wrong) = red_and_wrong(FrontendFault::UserQuotKeepsCommand);
    assert_eq!(red, ["t8_q3"]);
    assert_eq!(wrong, ["t8_q3"]);
}

/// The planted fault `PrivateKindsNotTried`: a kind named by a rule is not looked for among the
/// private kinds: exactly the rows and the form with a public kind of that name differ. `t8_k1`
/// is known to the end; so are the rows whose rule Lean accepts, and wrong: the port sees no rule
/// for `zzk`, and the token its text makes is missing (`t8_k1b_root`: a gap at the use instead).
#[cfg(feature = "instrument-faults")]
#[test]
fn planted_private_kinds_not_tried_is_caught() {
    use oxilean_syntax::frontend::FrontendFault;
    let (red, wrong) = red_and_wrong(FrontendFault::PrivateKindsNotTried);
    assert_eq!(
        red,
        [
            "t8_k1",
            "t8_k1b",
            "t8_k1b_module",
            "t8_k1b_def",
            "t8_k1b_root",
            "a kind of a local syntax before a term's kind of that name"
        ]
    );
    assert_eq!(wrong, ["t8_k1b", "t8_k1b_module", "t8_k1b_def"]);
    let faulty = shipped(Vec::new()).with_fault(FrontendFault::PrivateKindsNotTried);
    assert!(gap_of(&parse(&faulty, "t8_k1", &text_of("t8_k1"))).is_none());
}

/// The regeneration: real Lean answers every file again with the recorded output.
#[test]
fn rule_attribute_fixtures_regenerate() {
    let Some(lean) = std::env::var_os(common::ENV_LEAN_BIN).filter(|l| !l.is_empty()) else {
        eprintln!("skipped: {} is not set", common::ENV_LEAN_BIN);
        return;
    };
    let mut modules: Vec<(&str, &str)> = Vec::new();
    let mut ids: Vec<&str> = Vec::new();
    let rows = ROWS.iter().map(|&(m, id, _, _)| (m, id));
    let ordinary = ORDINARY.iter().map(|&id| (&[][..], id));
    for (of, id) in rows.chain(CONTROLS.iter().copied()).chain(ordinary) {
        ids.push(id);
        for &m in of {
            if !modules.contains(&(m, m)) {
                modules.push((m, m));
            }
        }
    }
    plain_support::regenerate(&lean, "w11-s4w-rule-attrs", &modules, &ids);
}
