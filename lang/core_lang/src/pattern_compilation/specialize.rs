//! Specialization of structural groups during Core pattern compilation.

use crate::syntax::{AnyPattern, Identifier, Pattern};

use super::matrix::{Matrix, Row};

/// Specializes an xtor-headed row for the selected constructor or destructor,
///
/// Returns None when the row starts with a different xtor.
/// Matching rows expose their argument patterns before the remaining columns.
///
/// Requires a non-empty row from a well-typed structural group.
pub fn specialize_row(xtor_name: &Identifier, row: &Row) -> Option<Row> {
    match &row.patterns[0] {
        AnyPattern::Producer(Pattern::Xtor(xtor)) => {
            if &xtor.name != xtor_name {
                return None;
            }
            let mut patterns = xtor.args.clone();
            patterns.extend_from_slice(&row.patterns[1..]);

            Some(Row {
                patterns,
                body: row.body.clone(),
            })
        }
        AnyPattern::Consumer(Pattern::Xtor(xtor)) => {
            if &xtor.name != xtor_name {
                return None;
            }
            let mut patterns = xtor.args.clone();
            patterns.extend_from_slice(&row.patterns[1..]);

            Some(Row {
                patterns,
                body: row.body.clone(),
            })
        }
        _ => unreachable!("Expected an xtor-headed row"),
    }
}

/// Specializes a structural group for the selected xtor.
///
/// Preserves the relative order of matching rows.
/// Requires a well-typed group with an xtor in every first-column position.
pub fn specialize(xtor_name: &Identifier, matrix: &Matrix) -> Matrix {
    let mut res_matrix = vec![];

    for row in matrix {
        if let Some(specialized_row) = specialize_row(xtor_name, row) {
            res_matrix.push(specialized_row);
        }
    }

    res_matrix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern_compilation::matrix::Row;
    use crate::syntax::*;
    use std::rc::Rc;

    fn id(text: &str) -> Identifier {
        Identifier::new(text.to_string())
    }

    fn ty(text: &str) -> Ty {
        Ty::Decl(id(text))
    }

    fn prd(name: &str, ty: Ty) -> AnyPattern {
        AnyPattern::Producer(Pattern::XVar(XVar {
            prdcns: Prd,
            var: id(name),
            ty,
        }))
    }

    fn cns(name: &str, ty: Ty) -> AnyPattern {
        AnyPattern::Consumer(Pattern::XVar(XVar {
            prdcns: Cns,
            var: id(name),
            ty,
        }))
    }

    fn ctor(name: &str, args: PatternVec, result_type: &str) -> AnyPattern {
        AnyPattern::Producer(Pattern::Xtor(Xtor {
            prdcns: Prd,
            name: id(name),
            args,
            ty: ty(result_type),
        }))
    }

    fn dtor(name: &str, args: PatternVec, observed_type: &str) -> AnyPattern {
        AnyPattern::Consumer(Pattern::Xtor(Xtor {
            prdcns: Cns,
            name: id(name),
            args,
            ty: ty(observed_type),
        }))
    }

    fn row(patterns: PatternVec, exit_code: i64) -> Row {
        Row {
            patterns,
            body: Rc::new(Statement::Exit(Exit {
                arg: Rc::new(Term::Literal(Literal { lit: exit_code })),
                ty: Ty::I64,
            })),
        }
    }

    #[test]
    fn matching_constructor_exposes_only_its_arguments_before_remaining_columns() {
        let nested = ctor("Succ", vec![prd("x", ty("Nat"))], "Nat");
        let alpha = cns("alpha", ty("Result"));
        let remaining = ctor("Zero", vec![], "Nat");

        let original = row(
            vec![
                ctor("Send", vec![nested.clone(), alpha.clone()], "Request"),
                remaining.clone(),
            ],
            0,
        );
        let snapshot = original.clone();

        let result = specialize_row(&id("Send"), &original).expect("Send row must remain");

        assert_eq!(result.patterns, vec![nested, alpha, remaining]);
        assert!(Rc::ptr_eq(&result.body, &original.body));
        assert_eq!(original, snapshot);
    }

    #[test]
    fn different_constructor_discards_the_row() {
        let original = row(vec![ctor("Zero", vec![], "Nat")], 0);

        assert_eq!(specialize_row(&id("Succ"), &original), None);
    }

    #[test]
    fn nullary_constructor_keeps_remaining_columns() {
        let remaining = cns("alpha", ty("Result"));
        let original = row(vec![ctor("Zero", vec![], "Nat"), remaining.clone()], 0);

        let result = specialize_row(&id("Zero"), &original).expect("Zero row must remain");

        assert_eq!(result.patterns, vec![remaining]);
        assert!(Rc::ptr_eq(&result.body, &original.body));
    }

    #[test]
    fn nullary_constructor_can_leave_a_successful_empty_row() {
        let original = row(vec![ctor("Zero", vec![], "Nat")], 0);

        let result = specialize_row(&id("Zero"), &original)
            .expect("Empty pattern vector is still a matching row");

        assert!(result.patterns.is_empty());
        assert!(Rc::ptr_eq(&result.body, &original.body));
    }

    #[test]
    fn matching_destructor_exposes_mixed_arguments_without_flattening_nested_paths() {
        let number = ctor("Succ", vec![prd("x", ty("Nat"))], "Nat");
        let observation = dtor(
            "tail",
            vec![dtor("head", vec![cns("alpha", Ty::I64)], "Stream")],
            "Stream",
        );
        let remaining = prd("other", ty("Nat"));

        let original = row(
            vec![
                dtor("apply", vec![number.clone(), observation.clone()], "Fun"),
                remaining.clone(),
            ],
            0,
        );
        let snapshot = original.clone();

        let result = specialize_row(&id("apply"), &original).expect("apply row must remain");

        assert_eq!(result.patterns, vec![number, observation, remaining]);
        assert!(Rc::ptr_eq(&result.body, &original.body));
        assert_eq!(original, snapshot);
    }

    #[test]
    fn different_destructor_discards_the_row() {
        let original = row(vec![dtor("head", vec![cns("alpha", Ty::I64)], "Stream")], 0);

        assert_eq!(specialize_row(&id("tail"), &original), None);
    }

    #[test]
    fn constructor_specialization_filters_rows_and_preserves_relative_priority() {
        let first = prd("first", ty("Nat"));
        let alpha = cns("alpha", ty("Result"));
        let last = prd("last", ty("Nat"));
        let beta = cns("beta", ty("Result"));

        let rest_first = ctor("Zero", vec![], "Nat");
        let rest_last = ctor("Succ", vec![prd("n", ty("Nat"))], "Nat");

        let matrix = vec![
            row(
                vec![
                    ctor("Send", vec![first.clone(), alpha.clone()], "Request"),
                    rest_first.clone(),
                ],
                10,
            ),
            row(
                vec![
                    ctor("Ping", vec![cns("ignored", ty("Result"))], "Request"),
                    ctor("Zero", vec![], "Nat"),
                ],
                15,
            ),
            row(
                vec![
                    ctor("Send", vec![last.clone(), beta.clone()], "Request"),
                    rest_last.clone(),
                ],
                20,
            ),
        ];
        let snapshot = matrix.clone();

        let result = specialize(&id("Send"), &matrix);

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].patterns, vec![first, alpha, rest_first]);
        assert_eq!(result[1].patterns, vec![last, beta, rest_last]);
        assert!(Rc::ptr_eq(&result[0].body, &matrix[0].body));
        assert!(Rc::ptr_eq(&result[1].body, &matrix[2].body));
        assert_eq!(matrix, snapshot);
    }

    #[test]
    fn no_matching_rows_produces_an_empty_matrix() {
        let matrix = vec![row(vec![ctor("Zero", vec![], "Nat")], 0)];

        assert!(specialize(&id("Succ"), &matrix).is_empty());
    }

    #[test]
    fn destructor_specialization_filters_rows_and_preserves_relative_priority() {
        let alpha = cns("alpha", Ty::I64);
        let beta = cns("beta", Ty::I64);
        let first_rest = prd("first", ty("Nat"));
        let last_rest = prd("last", ty("Nat"));

        let matrix = vec![
            row(
                vec![
                    dtor("head", vec![alpha.clone()], "Stream"),
                    first_rest.clone(),
                ],
                10,
            ),
            row(
                vec![
                    dtor("tail", vec![cns("ignored", ty("Stream"))], "Stream"),
                    prd("middle", ty("Nat")),
                ],
                15,
            ),
            row(
                vec![
                    dtor("head", vec![beta.clone()], "Stream"),
                    last_rest.clone(),
                ],
                20,
            ),
        ];

        let result = specialize(&id("head"), &matrix);

        assert_eq!(result.len(), 2);
        assert_eq!(result[0].patterns, vec![alpha, first_rest]);
        assert_eq!(result[1].patterns, vec![beta, last_rest]);
        assert!(Rc::ptr_eq(&result[0].body, &matrix[0].body));
        assert!(Rc::ptr_eq(&result[1].body, &matrix[2].body));
    }
}
