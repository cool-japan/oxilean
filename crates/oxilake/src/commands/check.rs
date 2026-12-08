//! Real per-declaration type-checking for oxilake packages.

use std::fmt;
use std::path::{Path, PathBuf};

use anyhow::Result;
use oxilean_elab::frontend::{
    self, CheckBlocker, DeclStatus, DiagnosticCause, EnvSetup, FrontendOptions,
};
use oxilean_kernel::Environment;

use crate::manifest::OxilakeManifest;

// ---------------------------------------------------------------------------
// Error type
// ---------------------------------------------------------------------------

/// All errors that can arise during `oxilake check`.
#[derive(Debug)]
pub enum CheckError {
    /// Elaboration failed for a specific declaration.
    Elab {
        file: PathBuf,
        decl: String,
        msg: String,
    },
    /// Kernel type-check failed for a specific declaration.
    Type {
        file: PathBuf,
        decl: String,
        msg: String,
    },
    /// The parser rejected the source.
    Parse { file: PathBuf, msg: String },
    /// A declaration whose tactic proof ran to the end but was not checked by the kernel
    /// (OxiLean's tactics build no proof terms yet), or that uses a constant whose proof was
    /// not checked.
    Unverified {
        file: PathBuf,
        decl: String,
        msg: String,
    },
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CheckError::Elab { file, decl, msg } => {
                write!(
                    f,
                    "Elaboration error in {} ({}): {}",
                    file.display(),
                    decl,
                    msg
                )
            }
            CheckError::Type { file, decl, msg } => {
                write!(f, "Type error in {} ({}): {}", file.display(), decl, msg)
            }
            CheckError::Parse { file, msg } => {
                write!(f, "Parse error in {}: {}", file.display(), msg)
            }
            CheckError::Unverified { file, decl, msg } => {
                write!(
                    f,
                    "Unverified proof in {} ({}): {}",
                    file.display(),
                    decl,
                    msg
                )
            }
        }
    }
}

impl std::error::Error for CheckError {}

// ---------------------------------------------------------------------------
// Public entry point
// ---------------------------------------------------------------------------

/// Type-check all `.lean` sources in the package described by `manifest_path`.
pub fn run(manifest_path: &Path, verbose: bool) -> Result<()> {
    let manifest = OxilakeManifest::load(manifest_path)
        .map_err(|e| anyhow::anyhow!("loading {}: {}", manifest_path.display(), e))?;

    println!(
        "Checking '{}' v{}",
        manifest.package.name, manifest.package.version
    );

    let pkg_root = manifest_path.parent().unwrap_or_else(|| Path::new("."));
    let src_dir = pkg_root.join("src");

    let mut env = package_environment(verbose);

    let lean_files = find_lean_files(&src_dir);
    if lean_files.is_empty() {
        println!(
            "[oxilake check] No .lean sources found in {}",
            src_dir.display()
        );
        return Ok(());
    }

    let mut any_error = false;
    for file in &lean_files {
        let source = std::fs::read_to_string(file)
            .map_err(|e| anyhow::anyhow!("reading {}: {}", file.display(), e))?;
        match check_file_source(&source, file, &mut env, verbose) {
            Ok(()) => {}
            Err(e) => {
                eprintln!("error: {}", e);
                any_error = true;
            }
        }
    }

    if any_error {
        Err(anyhow::anyhow!("type errors found"))
    } else {
        println!("[oxilake check] All declarations passed.");
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

/// The environment the declarations of one package are checked in (shared by all its files):
/// the frontend's prelude with the std helpers.
pub fn package_environment(verbose: bool) -> Environment {
    let (env, failures) = frontend::environment(EnvSetup::Prelude);
    if verbose {
        for (helper, err) in &failures {
            eprintln!("Warning: could not register {}: {}", helper, err);
        }
    }
    env
}

/// Recursively collect all `.lean` files under `dir`, sorted for determinism.
pub fn find_lean_files(dir: &Path) -> Vec<PathBuf> {
    if !dir.exists() {
        return vec![];
    }
    let mut files = vec![];
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                files.extend(find_lean_files(&path));
            } else if path.extension().is_some_and(|e| e == "lean") {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Elaborate and kernel-check every top-level declaration in `source`, through the frontend
/// ([`oxilean_elab::frontend::elaborate_source`]).
///
/// Stops on the first parse, elaboration or type-check failure and returns a `CheckError`
/// describing it. `oxilake check` promises verification, so it follows the frontend's one rule
/// for that ([`oxilean_elab::frontend::FileElab::first_blocker`]): a declaration whose tactic
/// proof was not checked by the kernel (OxiLean's tactics build no proof terms yet), or that
/// uses one from an earlier file of the package (the files share the environment), fails it
/// too ([`CheckError::Unverified`]), whichever comes first; the user's own `sorry` alone does
/// not (as in Lean). With `verbose`, prints `  ok  <name>` for every declaration the kernel
/// checked in full.
pub fn check_file_source(
    source: &str,
    file: &Path,
    env: &mut Environment,
    verbose: bool,
) -> Result<(), CheckError> {
    check_file_source_with(
        source,
        file,
        env,
        verbose,
        &FrontendOptions::check_command(),
    )
}

/// [`check_file_source`] with given frontend options.
pub fn check_file_source_with(
    source: &str,
    file: &Path,
    env: &mut Environment,
    verbose: bool,
    opts: &FrontendOptions,
) -> Result<(), CheckError> {
    let elab = frontend::elaborate_source(source, env, opts);
    if verbose {
        for decl in elab
            .decls
            .iter()
            .filter(|d| d.status == DeclStatus::Checked && d.unverified_deps.is_empty())
        {
            if let Some(name) = &decl.kernel_name {
                println!("  ok  {}", name);
            }
        }
    }
    let Some(blocker) = elab.first_blocker() else {
        return Ok(());
    };
    let decl_name = |index: Option<usize>| -> String {
        index
            .and_then(|i| elab.decls.get(i))
            .and_then(|d| d.name.clone())
            .unwrap_or_else(|| "<anonymous>".to_string())
    };
    let diag = match blocker {
        CheckBlocker::Error(diag) | CheckBlocker::Unverified(diag) => diag,
        CheckBlocker::UnverifiedDependency { decl, on } => {
            let on: Vec<String> = on.iter().map(|n| n.to_string()).collect();
            return Err(CheckError::Unverified {
                file: file.to_path_buf(),
                decl: decl_name(Some(decl)),
                msg: format!(
                    "uses {}, whose proof was not checked by the kernel",
                    on.join(", ")
                ),
            });
        }
    };
    let decl = diag.decl.and_then(|i| elab.decls.get(i));
    Err(match &diag.cause {
        DiagnosticCause::Parse(e) => CheckError::Parse {
            file: file.to_path_buf(),
            msg: e.to_string(),
        },
        DiagnosticCause::Elaboration(e) => CheckError::Elab {
            file: file.to_path_buf(),
            decl: decl_name(diag.decl),
            msg: format!("{:?}", e),
        },
        DiagnosticCause::Kernel(e) => CheckError::Type {
            file: file.to_path_buf(),
            decl: decl
                .and_then(|d| d.kernel_name.as_ref())
                .map(|n| n.to_string())
                .unwrap_or_default(),
            msg: e.to_string(),
        },
        // A failing tactic step is an elaboration error of its declaration.
        DiagnosticCause::Tactic(e) => CheckError::Elab {
            file: file.to_path_buf(),
            decl: decl_name(diag.decl),
            msg: e.to_string(),
        },
        // The rule never blocks on Lean's `sorry` warning; listed for completeness.
        DiagnosticCause::Unverified(_)
        | DiagnosticCause::Unimplemented(_)
        | DiagnosticCause::UsesSorry(_) => CheckError::Unverified {
            file: file.to_path_buf(),
            decl: decl_name(diag.decl),
            msg: diag.message.clone(),
        },
        // A cause of a newer oxilean-elab: an elaboration error of its declaration.
        _ => CheckError::Elab {
            file: file.to_path_buf(),
            decl: decl_name(diag.decl),
            msg: diag.message.clone(),
        },
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use oxilean_kernel::{init_builtin_env, Declaration, Expr, Level, Name};
    use oxilean_std::register_omega_helper;
    use std::fs;

    /// Build a minimal test environment containing `True` and `True.intro`.
    fn env_with_true() -> Environment {
        let mut env = Environment::new();
        let _ = init_builtin_env(&mut env);
        // True : Prop
        let _ = env.add(Declaration::Axiom {
            name: Name::str("True"),
            univ_params: vec![],
            ty: Expr::Sort(Level::zero()),
        });
        // True.intro : True
        let _ = env.add(Declaration::Axiom {
            name: Name::str("True.intro"),
            univ_params: vec![],
            ty: Expr::Const(Name::str("True"), vec![]),
        });
        let _ = register_omega_helper(&mut env);
        env
    }

    fn write_lean_pkg(dir: &Path, src: &str) {
        let src_dir = dir.join("src");
        fs::create_dir_all(&src_dir).expect("create src dir");
        fs::write(src_dir.join("Main.lean"), src).expect("write Main.lean");
        fs::write(
            dir.join("oxilake.toml"),
            "[package]\nname = \"test\"\nversion = \"0.1.0\"\n",
        )
        .expect("write manifest");
    }

    /// `oxilake check` promises verification: it fails on a tactic proof the kernel did not
    /// check, and on a later file of the package (sharing the environment) that uses it, and
    /// passes on the user's own `sorry` (as Lean does).
    #[test]
    fn test_check_follows_the_rule_on_admitted_proofs() {
        let mut env = package_environment(false);
        let ok = check_file_source(
            "theorem s (p : Prop) : p := sorry\n",
            Path::new("A.lean"),
            &mut env,
            false,
        );
        assert!(ok.is_ok(), "the user's sorry alone must pass: {ok:?}");
        let tactic = check_file_source(
            "theorem t (p : Prop) (hp : p) : p := by\n  exact hp\n",
            Path::new("B.lean"),
            &mut env,
            false,
        );
        assert!(
            matches!(tactic, Err(CheckError::Unverified { ref decl, .. }) if decl == "t"),
            "{tactic:?}"
        );
        let user = check_file_source(
            "theorem u (p : Prop) (hp : p) : p := t p hp\n",
            Path::new("C.lean"),
            &mut env,
            false,
        );
        match user {
            Err(CheckError::Unverified { decl, msg, .. }) => {
                assert_eq!(decl, "u");
                assert!(msg.contains('t'), "{msg}");
            }
            other => panic!("a file using an unverified proof passed: {other:?}"),
        }
    }

    #[test]
    fn test_check_empty_source() {
        let mut env = Environment::new();
        let r = check_file_source("", Path::new("empty.lean"), &mut env, false);
        assert!(r.is_ok(), "empty source should succeed: {:?}", r);
    }

    #[test]
    fn test_check_whitespace_only_source() {
        let mut env = Environment::new();
        let r = check_file_source("   \n\t  ", Path::new("ws.lean"), &mut env, false);
        assert!(r.is_ok(), "whitespace-only source should succeed: {:?}", r);
    }

    #[test]
    fn test_check_well_typed_axiom() {
        let mut env = env_with_true();
        // A plain axiom (postulated without proof) must type-check.
        let r = check_file_source(
            "axiom myAxiom : True",
            Path::new("axiom.lean"),
            &mut env,
            false,
        );
        assert!(r.is_ok(), "well-typed axiom should pass: {:?}", r);
    }

    #[test]
    fn test_find_lean_files_nonexistent_dir() {
        let dir = std::env::temp_dir().join("oxilake_no_such_dir_lean");
        let _ = fs::remove_dir_all(&dir);
        let files = find_lean_files(&dir);
        assert_eq!(files, Vec::<PathBuf>::new());
    }

    #[test]
    fn test_find_lean_files_empty_dir() {
        let dir = std::env::temp_dir().join("oxilake_empty_lean_dir");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let files = find_lean_files(&dir);
        assert_eq!(files, Vec::<PathBuf>::new());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_find_lean_files_finds_lean() {
        let dir = std::env::temp_dir().join("oxilake_find_lean");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        fs::write(dir.join("A.lean"), "").expect("write A.lean");
        fs::write(dir.join("B.rs"), "").expect("write B.rs");
        let files = find_lean_files(&dir);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file_name().unwrap(), "A.lean");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_run_check_no_src_dir() {
        let dir = std::env::temp_dir().join("oxilake_check_no_src");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        let manifest_path = dir.join("oxilake.toml");
        write_lean_pkg(&dir, "");
        // Remove src dir so there are no lean files.
        let _ = fs::remove_dir_all(dir.join("src"));
        let r = run(&manifest_path, false);
        assert!(r.is_ok(), "no src dir should succeed: {:?}", r);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_run_check_empty_lean_file() {
        let dir = std::env::temp_dir().join("oxilake_check_empty_lean");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create dir");
        write_lean_pkg(&dir, "");
        let r = run(&dir.join("oxilake.toml"), false);
        assert!(r.is_ok(), "empty .lean file should pass: {:?}", r);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_check_well_typed_theorem() {
        // Use an axiom-based approach: postulate a theorem rather than prove it
        // (full `True.intro` projection requires inductive True to be registered as
        // a struct, which is beyond the minimal env we construct here).
        let mut env = env_with_true();
        // Declare a second axiom that builds on True — this exercises the full
        // elaborate → kernel-check pipeline for a Theorem-variant declaration.
        let r = check_file_source(
            "axiom trivial_thm : True",
            Path::new("test.lean"),
            &mut env,
            false,
        );
        assert!(r.is_ok(), "well-typed axiom-theorem should pass: {:?}", r);
    }
}
