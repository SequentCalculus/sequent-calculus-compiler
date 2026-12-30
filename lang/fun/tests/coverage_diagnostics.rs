use fun::{
    parser::parse_module,
    syntax::program::CheckedProgram,
    typing::{Error, Warning},
};
use miette::SourceSpan;

const DECLARATIONS: &str = r#"
data Nat { Zero, Succ(pred: Nat) }
data Pair { Pair(left: Nat, right: Nat) }
codata Stream { head: Nat, tail: Stream }
codata Fun { apply(n: Nat): Stream }
"#;

fn program_source(definition: &str) -> String {
    format!("{DECLARATIONS}\n{definition}")
}

fn check_source(source: &str) -> Result<CheckedProgram, Error> {
    parse_module(source)
        .expect("The diagnostic test source must parse")
        .check()
}

/// Computes the expected byte range independently of the parsed syntax tree.
fn source_span(source: &str, fragment: &str) -> SourceSpan {
    let start = source
        .find(fragment)
        .expect("The expected source fragment must exist");
    SourceSpan::from(start..start + fragment.len())
}

fn assert_non_exhaustive(source: &str, expression: &str, expected_witness: &str) {
    let error = check_source(source).expect_err("The incomplete match must be rejected");

    match error {
        Error::NonExhaustiveMatch { span, witness } => {
            assert_eq!(span, source_span(source, expression));
            assert_eq!(witness, expected_witness);
        }
        other => panic!("Expected NonExhaustiveMatch, got {other:?}"),
    }
}

#[test]
fn incomplete_nested_constructor_case_reports_the_gap_and_expression_span() {
    let expression = "n.case { Zero => Zero, Succ(Zero) => Zero }";
    let source = program_source(&format!("def example(n: Nat): Nat {{ {expression} }}"));

    assert_non_exhaustive(&source, expression, "Succ(Succ(_))");
}

#[test]
fn incomplete_pattern_vector_reports_a_correlated_constructor_gap() {
    let expression = "p.case { Pair(Zero, _) => Zero, Pair(Succ(_), Zero) => Zero }";
    let source = program_source(&format!("def example(p: Pair): Nat {{ {expression} }}"));

    assert_non_exhaustive(&source, expression, "Pair(Succ(_), Succ(_))");
}

#[test]
fn incomplete_nested_comatch_reports_the_remaining_observation_path() {
    let expression = "new { head => n, tail.head => n }";
    let source = program_source(&format!("def example(n: Nat): Stream {{ {expression} }}"));

    assert_non_exhaustive(&source, expression, "tail.tail");
}

#[test]
fn incomplete_comatch_reports_an_argument_specific_observation_gap() {
    let expression = "new { apply(Zero).head => Zero, apply(Succ(_)).head => Zero, apply(Succ(_)).tail => rest }";
    let source = program_source(&format!(
        "def example(rest: Stream): Fun {{ {expression} }}"
    ));

    assert_non_exhaustive(&source, expression, "apply(Zero).tail");
}

#[test]
fn a_later_short_clause_fills_remaining_observation_gaps_without_a_warning() {
    let source = program_source(
        r#"
        def example(rest: Stream): Fun {
            new {
                apply(Zero).head => Zero,
                apply(Succ(_)).head => Zero,
                apply(_) => rest
            }
        }
        "#,
    );

    let checked = check_source(&source).expect("The short clause must fill the remaining gaps");

    assert!(checked.warnings.is_empty());
}

#[test]
fn redundant_case_warning_marks_the_complete_redundant_clause() {
    let source = program_source(
        r#"
        def example(n: Nat): i64 {
            n.case {
                _ => 0,
                Zero => 1
            }
        }
        "#,
    );
    let checked = check_source(&source).expect("Redundancy must not reject the program");

    assert_eq!(
        checked.warnings,
        vec![Warning::RedundantClause {
            span: source_span(&source, "Zero => 1"),
        }]
    );
}

#[test]
fn outer_wildcard_warning_marks_the_shadowed_observation_clause() {
    let source = program_source(
        r#"
        def example(n: Nat, rest: Stream): Stream {
            new {
                _ => rest,
                head => n
            }
        }
        "#,
    );
    let checked = check_source(&source).expect("The outer wildcard must remain accepted");

    assert_eq!(
        checked.warnings,
        vec![Warning::RedundantClause {
            span: source_span(&source, "head => n"),
        }]
    );
}

#[test]
fn short_clause_warning_marks_the_complete_shadowed_observation_path() {
    let source = program_source(
        r#"
        def example(rest: Stream): Fun {
            new {
                apply(_) => rest,
                apply(Zero).head => Zero
            }
        }
        "#,
    );
    let checked = check_source(&source).expect("The short clause must cover the whole object");

    let [Warning::RedundantClause { span }] = checked.warnings.as_slice() else {
        panic!("Expected exactly one redundant-clause warning");
    };
    let clause = "apply(Zero).head => Zero";
    assert_eq!(span.offset(), source_span(&source, clause).offset());

    // A clause ending in a constructor may include trailing parser whitespace.
    let marked_text = &source[span.offset()..span.offset() + span.len()];
    assert_eq!(marked_text.trim_end(), clause);
}

#[test]
fn nested_warning_collection_preserves_byte_offsets_after_unicode() {
    let source = program_source(
        r#"
        // Grüße aus dem Test 🦀
        def example(n: Nat, rest: Stream): Stream {
            n.case {
                _ => new {
                    _ => rest,
                    head => n
                },
                Zero => rest
            }
        }
        "#,
    );
    let checked = check_source(&source).expect("Both redundant clauses must remain accepted");

    assert_eq!(
        checked.warnings,
        vec![
            Warning::RedundantClause {
                span: source_span(&source, "head => n")
            },
            Warning::RedundantClause {
                span: source_span(&source, "Zero => rest")
            },
        ]
    );
}
