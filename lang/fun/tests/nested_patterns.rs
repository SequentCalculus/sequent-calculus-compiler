//! Regression tests for nested Fun clause heads and their typing.

use fun::{
    parser::{parse_module, parse_term},
    syntax::{
        Case, Chirality, Cns, New, Prd, Term, Ty, TypeArgs, XVar, context::ContextBinding,
        copatterns::Copattern, patterns::Pattern, program::CheckedProgram, util::dummy_span,
    },
    traits::OptTyped,
    typing::Error,
};
use printer::Print;

const DECLARATIONS: &str = r#"
data Nat { Zero, Succ(pred: Nat) }
data Pair { Pair(left: Nat, right: Nat) }
data List[A] { Nil, Cons(value: A, rest: List[A]) }
codata Stream { head: Nat, tail: Stream }
codata Fun { apply(n: Nat): Stream }
codata Stepper { step(n: Nat): Stepper }
codata Channel { send(n: Nat, k: cns Nat): Nat }
"#;

fn check(definition: &str) -> Result<CheckedProgram, Error> {
    let source = format!("{DECLARATIONS}\n{definition}");
    parse_module(&source)
        .expect("The test program must parse")
        .check()
}

fn checked_body(definition: &str) -> Term {
    check(definition)
        .expect("The test program must typecheck")
        .defs
        .into_iter()
        .next()
        .expect("The test program must contain a definition")
        .body
}

fn checked_case(definition: &str) -> Case {
    match checked_body(definition) {
        Term::Case(case) => case,
        other => panic!("Expected a case expression, got {other:?}"),
    }
}

fn checked_new(definition: &str) -> New {
    match checked_body(definition) {
        Term::New(new) => new,
        other => panic!("Expected a new expression, got {other:?}"),
    }
}

fn decl_ty(name: &str) -> Ty {
    Ty::mk_decl(name, TypeArgs::default())
}

fn binding(name: &str, chi: Chirality, ty: Ty) -> ContextBinding {
    ContextBinding {
        var: name.to_owned(),
        chi,
        ty,
    }
}

fn typed_binder(name: &str, chi: Chirality, ty: Ty) -> Pattern {
    Pattern::XVar(XVar {
        span: dummy_span(),
        var: name.to_owned(),
        chi: Some(chi),
        ty: Some(ty),
    })
}

fn ctor_head(name: &str, args: Vec<Pattern>, ty: Ty) -> Pattern {
    Pattern::Constructor {
        span: dummy_span(),
        name: name.to_owned(),
        args,
        ty: Some(ty),
    }
}

#[test]
fn nested_constructor_patterns_are_annotated() {
    let case = checked_case(
        "def example(n: Nat): Nat {
            n.case { Succ(Succ(x)) => x, _ => Zero }
        }",
    );

    assert_eq!(
        case.clauses[0].head,
        ctor_head(
            "Succ",
            vec![ctor_head(
                "Succ",
                vec![typed_binder("x", Prd, decl_ty("Nat"))],
                decl_ty("Nat"),
            )],
            decl_ty("Nat"),
        )
    );
    assert_eq!(
        case.clauses[0].context.bindings,
        vec![binding("x", Prd, decl_ty("Nat"))]
    );
    assert_eq!(case.clauses[0].body.get_type(), Some(decl_ty("Nat")));
}

#[test]
fn nested_pattern_vectors_preserve_binder_order_and_scope() {
    let case = checked_case(
        "def example(p: Pair, outer: Nat): Nat {
            p.case {
                Pair(Succ(x), y) => outer,
                Pair(Zero, y) => outer
            }
        }",
    );

    assert_eq!(
        case.clauses[0].context.bindings,
        vec![
            binding("x", Prd, decl_ty("Nat")),
            binding("y", Prd, decl_ty("Nat")),
        ]
    );
    assert_eq!(case.clauses[0].body.get_type(), Some(decl_ty("Nat")));
}

#[test]
fn wildcard_only_case_infers_its_scrutinee_type() {
    let case = checked_case("def example(n: Nat): Nat { n.case { _ => Zero } }");

    assert_eq!(
        case.clauses[0].head,
        Pattern::Wildcard {
            span: dummy_span(),
            ty: Some(decl_ty("Nat")),
        }
    );
    assert!(case.clauses[0].context.bindings.is_empty());
    assert_eq!(case.scrutinee.get_type(), Some(decl_ty("Nat")));
}

#[test]
fn variable_only_case_binds_the_whole_scrutinee() {
    let case = checked_case("def example(n: Nat): Nat { n.case { whole => whole } }");

    assert_eq!(
        case.clauses[0].head,
        typed_binder("whole", Prd, decl_ty("Nat"))
    );
    assert_eq!(
        case.clauses[0].context.bindings,
        vec![binding("whole", Prd, decl_ty("Nat"))]
    );
    assert_eq!(case.clauses[0].body.get_type(), Some(decl_ty("Nat")));
}

#[test]
fn an_irrefutable_head_can_precede_constructor_heads() {
    let case = checked_case(
        "def example(n: Nat): Nat {
            n.case { whole => whole, Succ(x) => x, Zero => Zero }
        }",
    );

    assert_eq!(
        case.clauses[0].head,
        typed_binder("whole", Prd, decl_ty("Nat"))
    );
    assert!(matches!(
        &case.clauses[1].head,
        Pattern::Constructor { name, .. } if name == "Succ"
    ));
    assert!(matches!(
        &case.clauses[2].head,
        Pattern::Constructor { name, .. } if name == "Zero"
    ));
}

#[test]
fn duplicate_binders_across_nested_patterns_are_rejected() {
    let result = check(
        "def example(p: Pair): Nat {
            p.case { Pair(x, Succ(x)) => Zero, _ => Zero }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::DefinedMultipleTimes { name, .. }) if name == "x"
    ));
}

#[test]
fn nested_constructor_arity_is_checked() {
    let result = check(
        "def example(n: Nat): Nat {
            n.case { Succ(Succ(x, y)) => Zero, _ => Zero }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::WrongNumberOfBinders {
            expected: 1,
            provided: 2,
            ..
        })
    ));
}

#[test]
fn nested_constructor_must_belong_to_the_expected_type() {
    // The Pair parameter ensures that its constructor signature is instantiated.
    let result = check(
        "def example(n: Nat, p: Pair): Nat {
            n.case { Succ(Pair(x, y)) => Zero, _ => Zero }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::Mismatch { expected, got, .. })
            if expected == "Nat" && got == "Pair"
    ));
}

#[test]
fn case_clauses_keep_source_order() {
    let case = checked_case(
        "def example(n: Nat): Nat {
            n.case { Succ(x) => x, Zero => Zero }
        }",
    );

    let names: Vec<_> = case
        .clauses
        .iter()
        .map(|clause| match &clause.head {
            Pattern::Constructor { name, .. } => name.as_str(),
            _ => panic!("Expected constructor heads"),
        })
        .collect();

    assert_eq!(names, vec!["Succ", "Zero"]);
}

#[test]
fn copattern_paths_track_each_input_type() {
    let new = checked_new(
        "def example(s: Stream): Fun {
            new { apply(x).tail.head => x, apply(x) => s }
        }",
    );

    let Copattern::ObservationPath { name, ty, path, .. } = &new.clauses[0].head else {
        panic!("Expected apply followed by a path")
    };
    assert_eq!(name, "apply");
    assert_eq!(ty, &Some(decl_ty("Fun")));

    let Copattern::ObservationPath { name, ty, path, .. } = path.as_ref() else {
        panic!("Expected tail followed by head")
    };
    assert_eq!(name, "tail");
    assert_eq!(ty, &Some(decl_ty("Stream")));

    let Copattern::Destructor { name, ty, .. } = path.as_ref() else {
        panic!("Expected final head observation")
    };
    assert_eq!(name, "head");
    assert_eq!(ty, &Some(decl_ty("Stream")));

    assert_eq!(new.clauses[0].body.get_type(), Some(decl_ty("Nat")));
    assert_eq!(new.ty, Some(decl_ty("Fun")));
}

#[test]
fn short_and_long_copattern_clauses_can_coexist() {
    let new = checked_new(
        "def example(s: Stream): Fun {
            new {
                apply(Zero).head => Zero,
                apply(Succ(x)).head => x,
                apply(x) => s
            }
        }",
    );

    assert!(matches!(
        &new.clauses[0].head,
        Copattern::ObservationPath { .. }
    ));
    assert!(matches!(
        &new.clauses[1].head,
        Copattern::ObservationPath { .. }
    ));
    assert!(matches!(
        &new.clauses[2].head,
        Copattern::Destructor { name, .. } if name == "apply"
    ));

    assert_eq!(new.clauses[0].body.get_type(), Some(decl_ty("Nat")));
    assert_eq!(new.clauses[1].body.get_type(), Some(decl_ty("Nat")));
    assert_eq!(new.clauses[2].body.get_type(), Some(decl_ty("Stream")));
    assert!(new.clauses[0].context.bindings.is_empty());

    for clause in &new.clauses[1..] {
        assert_eq!(
            clause.context.bindings,
            vec![binding("x", Prd, decl_ty("Nat"))]
        );
    }
}

#[test]
fn a_short_clause_before_a_long_clause_is_not_reordered() {
    let new = checked_new(
        "def example(s: Stream): Fun {
            new { apply(x) => s, apply(Zero).head => Zero }
        }",
    );

    assert!(matches!(&new.clauses[0].head, Copattern::Destructor { .. }));
    assert!(matches!(
        &new.clauses[1].head,
        Copattern::ObservationPath { .. }
    ));
    assert_eq!(new.clauses[0].body.get_type(), Some(decl_ty("Stream")));
}

#[test]
fn a_short_clause_body_must_have_the_destructor_return_type() {
    let result = check("def example(): Fun { new { apply(x) => x } }");

    assert!(matches!(
        result,
        Err(Error::Mismatch { expected, got, .. })
            if expected == "Stream" && got == "Nat"
    ));
}

#[test]
fn duplicate_binders_across_observations_are_rejected() {
    let result = check(
        "def example(s: Stepper): Stepper {
            new { step(x).step(x) => s, step(z) => s }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::DefinedMultipleTimes { name, .. }) if name == "x"
    ));
}

#[test]
fn observations_cannot_continue_after_a_data_result() {
    let result = check(
        "def example(s: Stream): Fun {
            new { apply(x).head.tail => Zero, apply(x) => s }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::Mismatch { expected, got, .. })
            if expected == "Nat" && got == "Stream"
    ));
}

#[test]
fn destructor_arguments_support_nesting_and_covariable_binders() {
    let new = checked_new(
        "def example(): Channel {
            new { send(Succ(x), k) => x, send(Zero, k) => Zero }
        }",
    );

    assert_eq!(
        new.clauses[0].context.bindings,
        vec![
            binding("x", Prd, decl_ty("Nat")),
            binding("k", Cns, decl_ty("Nat")),
        ]
    );

    let Copattern::Destructor { args, ty, .. } = &new.clauses[0].head else {
        panic!("Expected send observation")
    };

    assert_eq!(ty, &Some(decl_ty("Channel")));
    assert_eq!(
        args[0],
        ctor_head(
            "Succ",
            vec![typed_binder("x", Prd, decl_ty("Nat"))],
            decl_ty("Nat"),
        )
    );
    assert_eq!(args[1], typed_binder("k", Cns, decl_ty("Nat")));
}

#[test]
fn destructor_pattern_arity_is_checked() {
    let result = check("def example(s: Stream): Fun { new { apply() => s } }");

    assert!(matches!(
        result,
        Err(Error::WrongNumberOfBinders {
            expected: 1,
            provided: 0,
            ..
        })
    ));
}

#[test]
fn irrefutable_cases_check_explicit_type_arguments() {
    let result = check(
        "def example(xs: List[i64]): i64 {
            xs.case[Nat] { _ => 0 }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::Mismatch { expected, got, .. })
            if expected == "i64" && got == "Nat"
    ));
}

#[test]
fn irrefutable_cases_check_type_argument_arity() {
    let result = check(
        "def example(xs: List[i64]): i64 {
            xs.case[i64, Nat] { _ => 0 }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::WrongNumberOfTypeArguments {
            expected: 1,
            got: 2,
            ..
        })
    ));
}

#[test]
fn nested_clause_heads_roundtrip_through_the_printer() {
    for source in [
        "n.case { Succ(Succ(x)) => x, _ => Zero }",
        "new { apply(Succ(x)).tail.head => x, apply(x) => s }",
    ] {
        let parsed = parse_term(source).expect("The nested expression must parse");
        let printed = parsed.print_to_string(None);

        assert_eq!(parse_term(&printed).unwrap(), parsed, "Source: {source}");
    }
}

#[test]
fn outer_wildcard_only_new_uses_the_expected_codata_type() {
    let new = checked_new(
        "def example(fallback: Fun): Fun {
            new { _ => fallback }
        }",
    );

    assert_eq!(new.ty, Some(decl_ty("Fun")));
    assert_eq!(new.clauses.len(), 1);
    assert_eq!(
        new.clauses[0].head,
        Copattern::Wildcard {
            span: dummy_span(),
            ty: Some(decl_ty("Fun")),
        }
    );
    assert!(new.clauses[0].context.bindings.is_empty());
    assert_eq!(new.clauses[0].body.get_type(), Some(decl_ty("Fun")));
    assert!(matches!(
        &new.clauses[0].body,
        Term::XVar(var) if var.var == "fallback" && var.chi == Some(Prd)
    ));
}

#[test]
fn outer_wildcard_and_observation_path_have_distinct_body_types() {
    let new = checked_new(
        "def example(fallback: Fun): Fun {
            new {
                apply(Succ(x)).head => x,
                _ => fallback
            }
        }",
    );

    assert_eq!(new.clauses.len(), 2);
    assert!(matches!(
        &new.clauses[0].head,
        Copattern::ObservationPath { name, .. } if name == "apply"
    ));
    assert_eq!(new.clauses[0].head.get_type(), Some(decl_ty("Fun")));
    assert_eq!(new.clauses[0].body.get_type(), Some(decl_ty("Nat")));
    assert_eq!(
        new.clauses[0].context.bindings,
        vec![binding("x", Prd, decl_ty("Nat"))]
    );

    assert_eq!(
        new.clauses[1].head,
        Copattern::Wildcard {
            span: dummy_span(),
            ty: Some(decl_ty("Fun")),
        }
    );
    assert!(new.clauses[1].context.bindings.is_empty());
    assert_eq!(new.clauses[1].body.get_type(), Some(decl_ty("Fun")));
}

#[test]
fn outer_wildcard_before_an_observation_path_is_not_reordered() {
    let new = checked_new(
        "def example(fallback: Fun): Fun {
            new {
                _ => fallback,
                apply(Zero).head => Zero
            }
        }",
    );

    // Typing preserves source order; redundancy is checked separately.
    assert_eq!(new.clauses.len(), 2);
    assert!(matches!(&new.clauses[0].head, Copattern::Wildcard { .. }));
    assert!(matches!(
        &new.clauses[1].head,
        Copattern::ObservationPath { name, .. } if name == "apply"
    ));
    assert_eq!(new.clauses[0].body.get_type(), Some(decl_ty("Fun")));
    assert_eq!(new.clauses[1].body.get_type(), Some(decl_ty("Nat")));
}

#[test]
fn outer_wildcard_body_must_return_the_whole_object_type() {
    let result = check(
        "def example(n: Nat): Fun {
            new { _ => n }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::Mismatch { expected, got, .. })
            if expected == "Fun" && got == "Nat"
    ));
}

#[test]
fn outer_wildcard_does_not_inherit_another_clauses_binders() {
    let result = check(
        "def example(): Fun {
            new {
                apply(x).head => x,
                _ => x
            }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::UnboundVariable { var, .. }) if var == "x"
    ));
}

#[test]
fn outer_wildcard_body_can_choose_between_nested_new_expressions() {
    let new = checked_new(
        "def example(flag: i64, n: Nat, s: Stream): Stream {
            new {
                head => n,
                _ => if flag == 0 {
                    new { head => Succ(n), tail => s }
                } else {
                    new { head => Zero, tail => s }
                }
            }
        }",
    );

    assert!(matches!(&new.clauses[1].head, Copattern::Wildcard { .. }));
    assert!(new.clauses[1].context.bindings.is_empty());
    assert_eq!(new.clauses[1].body.get_type(), Some(decl_ty("Stream")));

    let Term::IfC(ifc) = &new.clauses[1].body else {
        panic!("Expected a conditional wildcard body")
    };

    for branch in [ifc.thenc.as_ref(), ifc.elsec.as_ref()] {
        let Term::New(inner) = branch else {
            panic!("Expected a nested new expression")
        };
        assert_eq!(inner.ty, Some(decl_ty("Stream")));
        assert_eq!(inner.clauses.len(), 2);
    }
}

#[test]
fn outer_wildcard_does_not_allow_new_at_a_data_type() {
    let result = check(
        "def example(n: Nat): Nat {
            new { _ => n }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::ExpectedDataForNew { data, .. }) if data == "Nat"
    ));
}

#[test]
fn outer_wildcard_is_not_allowed_inside_an_observation_path() {
    for source in [
        "new { apply(x)._ => fallback }",
        "new { apply(x).tail._ => fallback }",
        "new { _.head => fallback }",
    ] {
        assert!(parse_term(source).is_err(), "Unexpectedly parsed: {source}");
    }
}

#[test]
fn bare_outer_name_is_a_destructor_not_a_covariable_binder() {
    let parsed = parse_term("new { alpha => fallback }")
        .expect("A bare lowercase name parses as a nullary destructor");

    let Term::New(new) = parsed else {
        panic!("Expected a new expression")
    };

    assert!(matches!(
        &new.clauses[0].head,
        Copattern::Destructor { name, args, .. }
            if name == "alpha" && args.is_empty()
    ));

    let result = check(
        "def example(fallback: Fun, alpha: cns Fun): Fun {
            new { alpha => fallback }
        }",
    );

    assert!(matches!(
        result,
        Err(Error::Undefined { name, .. }) if name == "alpha"
    ));
}

#[test]
fn outer_wildcard_does_not_change_the_collected_binders() {
    use fun::traits::UsedBinders;
    use std::collections::HashSet;

    let head = Copattern::Wildcard {
        span: dummy_span(),
        ty: Some(decl_ty("Fun")),
    };
    let mut used = HashSet::from(["existing".to_string()]);
    let expected = used.clone();

    head.used_binders(&mut used);

    assert_eq!(used, expected);
}

#[test]
fn outer_wildcard_clause_heads_roundtrip_through_the_printer() {
    for source in [
        "new { _ => fallback }",
        "new { apply(Succ(x)).tail.head => x, _ => fallback }",
        "new { _ => fallback, apply(Zero).head => Zero }",
    ] {
        let parsed = parse_term(source).expect("The wildcard expression must parse");
        let printed = parsed.print_to_string(None);
        let reparsed = parse_term(&printed).expect("The printed expression must parse");

        assert_eq!(reparsed, parsed, "Source: {source}");
    }
}
