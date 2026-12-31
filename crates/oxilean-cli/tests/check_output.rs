//! `oxilean check`: every diagnostic once, as Lean's command line prints it
//! (`file:line:col: error: …`, the line from 1 and the column from 0; an information is its
//! text only), and a `#`-command never makes the check fail (R3-m2, S1-15).

use std::path::PathBuf;
use std::process::Command;

/// Writes `source` to a fresh file below the temporary directory and runs `oxilean check` on it:
/// whether it succeeded, its standard output, and the path it printed.
fn check(stem: &str, source: &str) -> (bool, String, String) {
    let dir: PathBuf = std::env::temp_dir().join(format!(
        "oxilean_check_output_{}_{stem}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).expect("temporary directory");
    let path = dir.join(format!("{stem}.lean"));
    std::fs::write(&path, source).expect("write the input");
    let out = Command::new(env!("CARGO_BIN_EXE_oxilean"))
        .arg("check")
        .arg(&path)
        .output()
        .expect("failed to run oxilean binary");
    let _ = std::fs::remove_dir_all(&dir);
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        path.display().to_string(),
    )
}

#[test]
fn valid_declarations_with_hash_commands_check() {
    let (ok, stdout, path) = check(
        "valid_hash",
        "def two : Nat := Nat.succ (Nat.succ Nat.zero)\n\n\
         theorem two_eq : two = two := rfl\n\n\
         #check two\n\n#check two_eq\n\n#eval two\n\n\
         #check fun (n : Nat) => Nat.succ n\n\n#print two\n\n#reduce two\n",
    );
    assert!(ok, "{stdout}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        vec![
            "two : Nat",
            "two_eq : two = two",
            "OxiLean does not run `#eval` yet (Lean evaluates the term and prints its value here)",
            "fun n => n.succ : Nat → Nat",
            "OxiLean does not run `#print` yet (Lean prints the declaration here)",
            "OxiLean does not run `#reduce` yet (Lean prints the reduced term here)",
            "✓ File checked successfully",
        ],
        "{path}"
    );
}

#[test]
fn every_error_is_printed_once_where_lean_puts_it() {
    let (ok, stdout, path) = check(
        "errors",
        "theorem un1 (p : Prop) (hp : p) : p := hpp\n\n\
         theorem fine (p : Prop) (hp : p) : p := hp\n\n\
         theorem un2 (n : Nat) : n = n := Nat.le_refl_typo n\n\n\
         #check nope_name\n",
    );
    assert!(!ok, "{stdout}");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines,
        vec![
            format!("{path}:1:39: error: Unknown identifier `hpp`"),
            format!("{path}:5:33: error: Unknown constant `Nat.le_refl_typo`"),
            format!("{path}:7:7: error: Unknown identifier `nope_name`"),
        ],
    );
}

#[test]
fn a_warning_is_printed_with_its_place_and_does_not_fail() {
    let (ok, stdout, path) = check("sorry", "theorem s (p : Prop) : p := sorry\n\n#check s\n");
    assert!(ok, "{stdout}");
    assert_eq!(
        stdout.lines().collect::<Vec<_>>(),
        vec![
            format!("{path}:1:8: warning: declaration uses `sorry`"),
            "s (p : Prop) : p".to_string(),
            "✓ File checked successfully".to_string(),
        ]
    );
}

/// The kernel computes the length of a string literal (its characters, not its bytes) and the
/// string that two of them make.
#[test]
fn equations_of_string_literals_are_checked() {
    let (ok, stdout, _) = check(
        "strings",
        "theorem ascii : String.length \"ab\" = 2 := Eq.refl 2\n\n\
         theorem empty : String.length \"\" = 0 := Eq.refl 0\n\n\
         theorem characters : String.length \"日本\" = 2 := Eq.refl 2\n\n\
         theorem both : String.append \"a\" \"b\" = \"ab\" := Eq.refl \"ab\"\n",
    );
    assert!(ok, "{stdout}");
    for (stem, wrong) in [
        ("three", "String.length \"ab\" = 3 := Eq.refl 3"),
        ("bytes", "String.length \"日本\" = 6 := Eq.refl 6"),
        (
            "order",
            "String.append \"a\" \"b\" = \"ba\" := Eq.refl \"ba\"",
        ),
    ] {
        let (ok, stdout, _) = check(stem, &format!("theorem wrong : {wrong}\n"));
        assert!(!ok, "{stem}: {stdout}");
    }
}

/// A `String` of the file's own is not elaborated (no `structure` and no `inductive` is), and
/// the strings of the prelude are as they were after it.
#[test]
fn a_string_type_of_the_files_own_leaves_the_literals_alone() {
    let after = "\n\ntheorem two : String.length \"ab\" = 2 := Eq.refl 2\n\n#check two\n";
    for (stem, own) in [
        ("structure", "structure String where\n  data : List Char"),
        (
            "inductive",
            "inductive String : Type where\n  | mk : List Char → String",
        ),
    ] {
        let (ok, stdout, path) = check(&format!("own_{stem}"), &format!("{own}{after}"));
        assert!(!ok, "{stdout}");
        let lines: Vec<&str> = stdout.lines().collect();
        assert_eq!(lines.len(), 2, "{stdout}");
        let refused = format!(
            "{path}:1:10: error: not elaborated: OxiLean does not elaborate `{stem}` declarations \
             yet"
        );
        assert!(lines[0].starts_with(&refused), "{stdout}");
        assert_eq!(lines[1], "two : String.length \"ab\" = 2");
    }
}
