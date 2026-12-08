//! What the REPL elaborates goes through the frontend (`oxilean_elab::frontend`) in the
//! session's environment, which starts as the prelude (core types and the helper lemmas of the
//! automation tactics): a term (`:type`, `:check`, `:eval`, `:time`, `:trace`, a bare term) by
//! [`elaborate_term`], a declaration or a `#`-command (`#check`, `#eval`, …) typed at the prompt
//! and a loaded file by [`declare`]: a `#`-command reports the frontend's information messages
//! (the answer of `#check`, or what OxiLean does not run). What is reported is the frontend's outcome, named: a declaration is "accepted"
//! only when the frontend accepted it (and it is then in the environment); a term OxiLean cannot
//! elaborate answers "not elaborated: …" (or the error that names the user's mistake), never the
//! input itself.

use super::types::{Repl, ReplState};
use oxilean_elab::frontend::{
    accepted, command_label, declare, diagnostic_sentence, elaborate_term, environment,
    status_sentence, DeclStatus, DiagnosticCause, EnvSetup, FileElab, Severity, TermResult,
};
use oxilean_kernel::{Environment, Expr, Name, Reducer};
use oxilean_parse::{Lexer, Parser};
use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

/// The session's starting environment: the prelude with the helper lemmas. A helper that does
/// not register is named on stderr.
pub fn session_environment() -> Environment {
    let (env, failures) = environment(EnvSetup::Prelude);
    for (helper, error) in failures {
        eprintln!("Warning: failed to register {helper}: {error}");
    }
    env
}

/// `expr` as Lean prints it (the elaborator's printer).
pub fn lean_text(env: &Environment, expr: &Expr) -> String {
    oxilean_elab::tactic::trace::render::print_expr(env, expr, &HashMap::new())
}

/// The lines that report what became of every command of `file` (and its parse errors).
pub fn report_lines(file: &FileElab) -> Vec<String> {
    let mut lines = Vec::new();
    for d in &file.diagnostics {
        if matches!(d.cause, DiagnosticCause::Parse(_)) {
            lines.push(format!(
                "line {}: {}",
                d.range.start.line + 1,
                diagnostic_sentence(d)
            ));
        }
    }
    for (index, decl) in file.decls.iter().enumerate() {
        // The answers of a `#`-command (`#check e`: `e : T`) and what OxiLean does not run
        // there are information messages: they are the report of the command.
        let answers: Vec<&str> = file
            .diagnostics
            .iter()
            .filter(|d| d.decl == Some(index) && d.severity == Severity::Information)
            .map(|d| d.message.as_str())
            .collect();
        if decl.status == DeclStatus::NoDeclaration && !answers.is_empty() {
            for answer in answers {
                lines.push(format!(
                    "line {}: {}: {answer}",
                    decl.range.start.line + 1,
                    command_label(decl)
                ));
            }
            continue;
        }
        lines.push(format!(
            "line {}: {}: {}",
            decl.range.start.line + 1,
            command_label(decl),
            status_sentence(file, index)
        ));
    }
    lines
}

/// Whether the text parses as one term (then it is elaborated as a term, else as commands).
fn parses_as_term(input: &str) -> bool {
    let tokens = Lexer::new(input).tokenize();
    let mut parser = Parser::new(tokens);
    parser.parse_expr().is_ok() && parser.is_eof()
}

impl Repl {
    /// A line at the prompt: a term is elaborated and printed with its type; anything else is
    /// declared.
    pub(super) fn eval_expr(&mut self, input: &str) {
        let start = Instant::now();
        if parses_as_term(input) {
            match elaborate_term(input, &self.state.env) {
                TermResult::Elaborated { value, ty } => println!(
                    "  {} : {}",
                    lean_text(&self.state.env, &value),
                    lean_text(&self.state.env, &ty)
                ),
                TermResult::NotElaborated(why) => println!("  {why}"),
            }
        } else {
            self.declare_input(input);
        }
        if self.state.options.show_timing {
            println!("  ({}ms)", start.elapsed().as_millis());
        }
    }

    /// Declares the commands of `input`: each is reported with the frontend's status; the
    /// accepted ones are in the environment from now on (`:undo` takes them back).
    pub(super) fn declare_input(&mut self, input: &str) {
        let before = self.state.env.clone();
        let file = declare(input, &mut self.state.env);
        for line in report_lines(&file) {
            println!("  {line}");
        }
        if let Some(decl) = file.decls.iter().find(|d| accepted(d.status)) {
            let name = decl
                .kernel_name
                .clone()
                .unwrap_or_else(|| Name::str(command_label(decl)));
            self.state.undo_stack.push(super::types::UndoEntry {
                name,
                old_env: before,
                description: input.lines().next().unwrap_or_default().to_string(),
            });
        }
    }

    /// `:type e`: the type of `e`.
    pub(super) fn show_type(&self, expr: &str) {
        match elaborate_term(expr, &self.state.env) {
            TermResult::Elaborated { ty, .. } => {
                println!("  : {}", lean_text(&self.state.env, &ty))
            }
            TermResult::NotElaborated(why) => println!("  {why}"),
        }
    }

    /// `:check e`: whether `e` elaborates and is well typed, and its type.
    pub(super) fn check_expr(&self, expr: &str) {
        match elaborate_term(expr, &self.state.env) {
            TermResult::Elaborated { ty, .. } => {
                println!("[ok] Expression is well-typed");
                println!("  Type: {}", lean_text(&self.state.env, &ty));
            }
            TermResult::NotElaborated(why) => println!("[error] {why}"),
        }
    }

    /// `:eval e`: the weak head normal form of `e` (beta, zeta, projections; the
    /// kernel's reducer, without unfolding definitions).
    pub(super) fn eval_to_normal_form(&self, expr: &str) {
        match elaborate_term(expr, &self.state.env) {
            TermResult::Elaborated { value, .. } => {
                let nf = Reducer::new().whnf(&value);
                println!("  {}", lean_text(&self.state.env, &nf));
            }
            TermResult::NotElaborated(why) => println!("  {why}"),
        }
    }

    /// `:time e`: the time the frontend takes to elaborate and check `e`.
    pub(super) fn time_expr(&self, expr: &str) {
        let start = Instant::now();
        let result = elaborate_term(expr, &self.state.env);
        let total = start.elapsed();
        match result {
            TermResult::Elaborated { ty, .. } => {
                println!("  : {}", lean_text(&self.state.env, &ty));
                println!("  Elaborate and check: {}us", total.as_micros());
            }
            TermResult::NotElaborated(why) => {
                println!("  {why}");
                println!("  (after {}us)", total.as_micros());
            }
        }
    }

    /// `:trace e`: the tokens, the elaborated term and its type.
    pub(super) fn trace_expr(&self, expr: &str) {
        println!("  [trace] Input: {expr}");
        let tokens = Lexer::new(expr).tokenize();
        println!("  [trace] Tokenized: {} tokens", tokens.len());
        match elaborate_term(expr, &self.state.env) {
            TermResult::Elaborated { value, ty } => {
                println!(
                    "  [trace] Elaborated: {}",
                    lean_text(&self.state.env, &value)
                );
                println!("  [trace] Type: {}", lean_text(&self.state.env, &ty));
            }
            TermResult::NotElaborated(why) => println!("  [trace] {why}"),
        }
    }

    /// `:load FILE`: every command of the file through the frontend; the accepted ones are added
    /// to the environment, and every other one is named with its reason.
    pub(super) fn load_file(&mut self, path: &str) {
        let path_buf = PathBuf::from(path);
        let contents = match std::fs::read_to_string(&path_buf) {
            Ok(c) => c,
            Err(e) => {
                println!("Failed to read file {path}: {e}");
                return;
            }
        };
        println!("Loading {path}...");
        let file = declare(&contents, &mut self.state.env);
        let total = file.decls.len();
        let ok = file.decls.iter().filter(|d| accepted(d.status)).count();
        for line in report_lines(&file)
            .into_iter()
            .filter(|l| !l.contains(": accepted: "))
        {
            println!("  {line}");
        }
        self.state.loaded_files.push(path_buf.clone());
        self.state.last_loaded = Some(path_buf);
        println!("  {ok} of {total} command(s) of {path} accepted");
    }
}

impl ReplState {
    /// A fresh environment for the session (the prelude).
    pub fn fresh_environment() -> Environment {
        session_environment()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_declaration_that_parses_but_does_not_elaborate_is_named() {
        let mut env = session_environment();
        let file = declare(
            "theorem bad (n : Nat) : n = no_such_thing := rfl\n",
            &mut env,
        );
        let lines = report_lines(&file);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(lines[0].contains("theorem bad: not "), "{lines:?}");
        assert!(!lines[0].contains("accepted:"), "{lines:?}");
        assert!(!lines[0].contains("NameNotFound"), "{lines:?}");
        let good = declare("theorem good (p : Prop) (hp : p) : p := hp\n", &mut env);
        assert_eq!(
            report_lines(&good),
            vec!["line 1: theorem good: accepted: checked by the kernel".to_string()]
        );
    }

    #[test]
    fn a_typed_hash_check_answers_through_the_frontend() {
        let mut env = session_environment();
        let file = declare("#check Nat.succ\n", &mut env);
        assert_eq!(
            report_lines(&file),
            vec!["line 1: #check: Nat.succ (n : Nat) : Nat".to_string()]
        );
        let file = declare("#check fun (n : Nat) => n\n", &mut env);
        assert_eq!(
            report_lines(&file),
            vec!["line 1: #check: fun n => n : Nat → Nat".to_string()]
        );
        let file = declare("#check no_such_name_xyz\n", &mut env);
        let lines = report_lines(&file);
        assert_eq!(lines.len(), 1, "{lines:?}");
        assert!(
            lines[0].starts_with("line 1: #check: not accepted: Unknown identifier"),
            "{lines:?}"
        );
    }

    #[test]
    fn a_typed_hash_command_that_is_not_run_says_so_once() {
        let mut env = session_environment();
        for (input, shown) in [
            ("#eval 1 + 1\n", "#eval"),
            ("#reduce 1 + 1\n", "#reduce"),
            ("#print Nat\n", "#print"),
            ("#print axioms Nat.succ\n", "#print axioms"),
        ] {
            let lines = report_lines(&declare(input, &mut env));
            assert_eq!(lines.len(), 1, "{input}: {lines:?}");
            let want = format!("OxiLean does not run `{shown}` yet");
            assert!(lines[0].contains(&want), "{input}: {lines:?}");
            assert!(!lines[0].contains("not elaborated"), "{input}: {lines:?}");
        }
    }

    #[test]
    fn the_session_starts_with_the_prelude() {
        let env = session_environment();
        match elaborate_term("Nat.succ Nat.zero", &env) {
            TermResult::Elaborated { ty, .. } => assert_eq!(lean_text(&env, &ty), "Nat"),
            TermResult::NotElaborated(why) => panic!("{why}"),
        }
    }

    #[test]
    fn a_term_that_does_not_elaborate_is_not_echoed() {
        let env = session_environment();
        match elaborate_term("no_such_thing_abc", &env) {
            TermResult::NotElaborated(why) => assert!(why.contains("no_such_thing_abc"), "{why}"),
            TermResult::Elaborated { .. } => panic!("an unknown name elaborated"),
        }
    }
}
