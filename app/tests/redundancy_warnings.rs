use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT_FILE: AtomicUsize = AtomicUsize::new(0);

/// Owns a temporary source file and removes it when the test finishes.
struct SourceFile {
    path: PathBuf,
}

impl SourceFile {
    fn new(source: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "scc-redundancy-{}-{}.sc",
            std::process::id(),
            NEXT_FILE.fetch_add(1, Ordering::Relaxed),
        ));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .expect("The temporary source file must be created");
        file.write_all(source.as_bytes())
            .expect("The test source must be written");

        Self { path }
    }
}

impl Drop for SourceFile {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn check_source(source: &str) -> Output {
    let file = SourceFile::new(source);

    Command::new(env!("CARGO_BIN_EXE_scc"))
        .arg("check")
        .arg(&file.path)
        .env("NO_COLOR", "1")
        .output()
        .expect("The compiler must start")
}

fn assert_one_warning(output: &Output, clause: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        output.status.success(),
        "Typechecking must succeed:\n{stderr}"
    );
    assert!(output.stdout.is_empty(), "Warnings belong on stderr");
    assert_eq!(
        stderr.matches("W-001").count(),
        1,
        "Expected one warning:\n{stderr}"
    );
    assert!(
        stderr.contains("This clause is unreachable"),
        "Missing warning message:\n{stderr}"
    );
    assert!(
        stderr.contains(clause),
        "The diagnostic must show the redundant clause:\n{stderr}"
    );
}

#[test]
fn check_warns_about_a_case_clause_shadowed_by_a_wildcard() {
    let output = check_source(
        r#"
        data Nat { Zero, Succ(pred: Nat) }

        def classify(n: Nat): i64 {
            n.case {
                _ => 0,
                Zero => 1
            }
        }

        def main(): i64 { classify(Zero) }
        "#,
    );

    assert_one_warning(&output, "Zero => 1");
}

#[test]
fn check_stays_silent_when_all_case_clauses_are_useful() {
    let output = check_source(
        r#"
        data Nat { Zero, Succ(pred: Nat) }

        def classify(n: Nat): i64 {
            n.case {
                Zero => 0,
                Succ(x) => 1
            }
        }

        def main(): i64 { classify(Zero) }
        "#,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        output.status.success(),
        "Typechecking must succeed:\n{stderr}"
    );
    assert!(output.stdout.is_empty());
    assert!(
        output.stderr.is_empty(),
        "Expected no diagnostics:\n{stderr}"
    );
}

#[test]
fn check_warns_about_a_new_clause_shadowed_by_an_outer_wildcard() {
    let output = check_source(
        r#"
        codata Choice { first: i64, second: i64 }

        def fallback(): Choice {
            new { first => 1, second => 2 }
        }

        def example(): Choice {
            new {
                _ => fallback(),
                first => 3
            }
        }

        def main(): i64 { 0 }
        "#,
    );

    assert_one_warning(&output, "first => 3");
}

#[test]
fn check_warns_about_a_longer_path_shadowed_by_a_short_clause() {
    let output = check_source(
        r#"
        data Nat { Zero, Succ(pred: Nat) }
        codata Stream { head: i64, tail: Stream }
        codata Fun { apply(n: Nat): Stream }

        def fallback(): Stream {
            new { head => 0, tail => fallback() }
        }

        def example(): Fun {
            new {
                apply(_) => fallback(),
                apply(Zero).head => 1
            }
        }

        def main(): i64 { 0 }
        "#,
    );

    assert_one_warning(&output, "apply(Zero).head => 1");
}

const CACHE_CASE_SOURCE: &str = r#"
data Nat { Zero, Succ(pred: Nat) }

def classify(n: Nat): i64 {
    n.case { _ => 0, Zero => 1 }
}

def main(): i64 { classify(Zero) }
"#;

const CACHE_NEW_SOURCE: &str = r#"
codata Choice { first: i64, second: i64 }

def fallback(): Choice {
    new { first => 1, second => 2 }
}

def example(): Choice {
    new { _ => fallback(), first => 3 }
}

def main(): i64 { 0 }
"#;

fn run_cache_child(test_name: &str, source: &str) -> Output {
    let file = SourceFile::new(source);

    Command::new(std::env::current_exe().expect("The test executable must be available"))
        .args(["--exact", test_name, "--nocapture"])
        .env("SCC_WARNING_CACHE_SOURCE", &file.path)
        .env("NO_COLOR", "1")
        .output()
        .expect("The cache test subprocess must start")
}

fn assert_no_warning_after_cache_marker(output: &Output) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        output.status.success(),
        "The cache test subprocess must succeed:\nstdout:\n{stdout}\nstderr:\n{stderr}"
    );

    let (first_check, cached_calls) = stderr
        .split_once("CACHE_HIT_BEGIN")
        .expect("The subprocess must reach the cached calls");

    assert_eq!(
        first_check.matches("W-001").count(),
        1,
        "The first check must emit exactly one warning:\n{stderr}"
    );
    assert!(
        cached_calls.contains("CACHE_HIT_END"),
        "The cached calls must finish:\n{stderr}"
    );
    assert_eq!(
        cached_calls.matches("W-001").count(),
        0,
        "Cached calls must not repeat warnings:\n{stderr}"
    );
}

#[test]
fn checked_cache_preserves_warnings_without_printing_them_again() {
    if let Some(path) = std::env::var_os("SCC_WARNING_CACHE_SOURCE") {
        let path = PathBuf::from(path);
        let mut driver = driver::Driver::new();
        let first = driver.checked(&path).expect("The first check must succeed");
        assert_eq!(first.warnings.len(), 1);

        eprintln!("CACHE_HIT_BEGIN");
        let second = driver.checked(&path).expect("The cache hit must succeed");
        let third = driver
            .checked(&path)
            .expect("A further cache hit must succeed");
        assert_eq!(first, second);
        assert_eq!(first, third);
        eprintln!("CACHE_HIT_END");
        return;
    }

    for source in [CACHE_CASE_SOURCE, CACHE_NEW_SOURCE] {
        let output = run_cache_child(
            "checked_cache_preserves_warnings_without_printing_them_again",
            source,
        );
        assert_no_warning_after_cache_marker(&output);
    }
}

#[test]
fn later_pipeline_stages_do_not_repeat_cached_typechecking_warnings() {
    if let Some(path) = std::env::var_os("SCC_WARNING_CACHE_SOURCE") {
        let path = PathBuf::from(path);
        let mut driver = driver::Driver::new();
        let checked = driver.checked(&path).expect("The first check must succeed");
        assert_eq!(checked.warnings.len(), 1);

        eprintln!("CACHE_HIT_BEGIN");
        driver.compiled(&path).expect("Compilation must succeed");
        driver.flatten(&path).expect("Flattening must succeed");
        let cached = driver
            .checked(&path)
            .expect("The checked result must remain cached");
        assert_eq!(checked, cached);
        eprintln!("CACHE_HIT_END");
        return;
    }

    for source in [CACHE_CASE_SOURCE, CACHE_NEW_SOURCE] {
        let output = run_cache_child(
            "later_pipeline_stages_do_not_repeat_cached_typechecking_warnings",
            source,
        );
        assert_no_warning_after_cache_marker(&output);
    }
}
