//! Removal of irrefutable pattern columns using direct substitution.

use crate::syntax::{AnyPattern, Pattern, Term};
use crate::traits::Subst;

use super::matrix::{Matrix, Row, Subject};

/// Removes the first irrefutable pattern and substitutes its binder in the body.
///
/// Requires a non-empty row and matching subject chirality and type.
/// Subject identifiers must be fresh for nested binders in the body.
pub fn remove_irrefutable_row(subject: &Subject, row: &Row) -> Row {
    match (&row.patterns[0], subject) {
        (AnyPattern::Producer(Pattern::XVar(binder)), Subject::Producer(value)) => {
            let body = row
                .body
                .clone()
                .subst_var(binder.var.clone(), Term::XVar(value.clone()));
            Row {
                patterns: row.patterns[1..].to_vec(),
                body,
            }
        }
        (AnyPattern::Consumer(Pattern::XVar(binder)), Subject::Consumer(value)) => {
            let body = row
                .body
                .clone()
                .subst_covar(binder.var.clone(), Term::XVar(value.clone()));
            Row {
                patterns: row.patterns[1..].to_vec(),
                body,
            }
        }
        (AnyPattern::Producer(Pattern::Wildcard { .. }), Subject::Producer(_)) => Row {
            patterns: row.patterns[1..].to_vec(),
            body: row.body.clone(),
        },
        (AnyPattern::Consumer(Pattern::Wildcard { .. }), Subject::Consumer(_)) => Row {
            patterns: row.patterns[1..].to_vec(),
            body: row.body.clone(),
        },
        _ => unreachable!("Expected an irrefutable pattern matching the subject chirality"),
    }
}

/// Removes the first irrefutable pattern from every row.
///
/// Substitutes binders with the current subject and preserves row order.
/// Each row must satisfy the preconditions of 'remove_irrefutable_row'.
pub fn remove_irrefutable_column(subject: &Subject, matrix: &Matrix) -> Matrix {
    let mut res_matrix = vec![];

    for row in matrix {
        res_matrix.push(remove_irrefutable_row(subject, row));
    }

    res_matrix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern_compilation::matrix::{Row, Subject};
    use crate::syntax::statements::print::PrintI64;
    use crate::syntax::*;
    use std::rc::Rc;

    fn id(name: &str) -> Identifier {
        Identifier::new(name.to_string())
    }

    fn producer(name: &str) -> XVar<Prd> {
        XVar {
            prdcns: Prd,
            var: id(name),
            ty: Ty::I64,
        }
    }

    fn consumer(name: &str) -> XVar<Cns> {
        XVar {
            prdcns: Cns,
            var: id(name),
            ty: Ty::I64,
        }
    }

    fn p(name: &str) -> Term<Prd> {
        Term::XVar(producer(name))
    }

    fn c(name: &str) -> Term<Cns> {
        Term::XVar(consumer(name))
    }

    fn p_pattern(name: &str) -> AnyPattern {
        AnyPattern::Producer(Pattern::XVar(producer(name)))
    }

    fn c_pattern(name: &str) -> AnyPattern {
        AnyPattern::Consumer(Pattern::XVar(consumer(name)))
    }

    fn p_wildcard() -> AnyPattern {
        AnyPattern::Producer(Pattern::Wildcard {
            chi: Prd,
            ty: Ty::I64,
        })
    }

    fn c_wildcard() -> AnyPattern {
        AnyPattern::Consumer(Pattern::Wildcard {
            chi: Cns,
            ty: Ty::I64,
        })
    }

    fn integer(value: i64) -> Term<Prd> {
        Term::Literal(Literal { lit: value })
    }

    fn exit(arg: Term<Prd>) -> Statement {
        Statement::Exit(Exit {
            arg: Rc::new(arg),
            ty: Ty::I64,
        })
    }

    fn print(arg: Term<Prd>, next: Statement) -> Statement {
        Statement::PrintI64(PrintI64 {
            newline: true,
            arg: Rc::new(arg),
            next: Rc::new(next),
        })
    }

    fn cut(producer: Term<Prd>, consumer: Term<Cns>) -> Statement {
        Statement::Cut(Cut {
            producer: Rc::new(producer),
            consumer: Rc::new(consumer),
            ty: Ty::I64,
        })
    }

    fn row(patterns: PatternVec, body: Statement) -> Row {
        Row {
            patterns,
            body: Rc::new(body),
        }
    }

    #[test]
    fn producer_binder_is_substituted_in_all_body_occurrences() {
        let subject = Subject::Producer(producer("number"));
        let remaining = c_pattern("alpha");

        let original = row(
            vec![p_pattern("x"), remaining.clone()],
            print(p("x"), exit(p("x"))),
        );
        let snapshot = original.clone();

        let result = remove_irrefutable_row(&subject, &original);

        assert_eq!(result.patterns, vec![remaining]);
        assert_eq!(result.body.as_ref(), &print(p("number"), exit(p("number"))));
        assert_eq!(original, snapshot);
    }

    #[test]
    fn consumer_binder_is_substituted_in_the_body() {
        let subject = Subject::Consumer(consumer("reply"));
        let remaining = p_pattern("other");

        let original = row(
            vec![c_pattern("alpha"), remaining.clone()],
            cut(integer(0), c("alpha")),
        );
        let snapshot = original.clone();

        let result = remove_irrefutable_row(&subject, &original);

        assert_eq!(result.patterns, vec![remaining]);
        assert_eq!(result.body.as_ref(), &cut(integer(0), c("reply")));
        assert_eq!(original, snapshot);
    }

    #[test]
    fn producer_wildcard_keeps_the_shared_body_unchanged() {
        let subject = Subject::Producer(producer("number"));
        let remaining = c_pattern("alpha");

        let original = row(vec![p_wildcard(), remaining.clone()], exit(integer(5)));

        let result = remove_irrefutable_row(&subject, &original);

        assert_eq!(result.patterns, vec![remaining]);
        assert!(Rc::ptr_eq(&result.body, &original.body));
    }

    #[test]
    fn consumer_wildcard_keeps_the_shared_body_unchanged() {
        let subject = Subject::Consumer(consumer("reply"));
        let remaining = p_pattern("x");

        let original = row(vec![c_wildcard(), remaining.clone()], exit(integer(5)));

        let result = remove_irrefutable_row(&subject, &original);

        assert_eq!(result.patterns, vec![remaining]);
        assert!(Rc::ptr_eq(&result.body, &original.body));
    }

    #[test]
    fn producer_substitution_respects_an_inner_mu_tilde_binder() {
        let subject = Subject::Producer(producer("number"));

        let inner = Term::Mu(Mu {
            prdcns: Cns,
            variable: id("x"),
            statement: Rc::new(exit(p("x"))),
            ty: Ty::I64,
        });

        let original = row(
            vec![p_pattern("x")],
            print(p("x"), cut(integer(1), inner.clone())),
        );

        let result = remove_irrefutable_row(&subject, &original);

        assert_eq!(
            result.body.as_ref(),
            &print(p("number"), cut(integer(1), inner))
        );
    }

    #[test]
    fn consumer_substitution_respects_an_inner_mu_binder() {
        let subject = Subject::Consumer(consumer("reply"));

        let inner = Term::Mu(Mu {
            prdcns: Prd,
            variable: id("alpha"),
            statement: Rc::new(cut(integer(0), c("alpha"))),
            ty: Ty::I64,
        });

        let original = row(vec![c_pattern("alpha")], cut(inner.clone(), c("alpha")));

        let result = remove_irrefutable_row(&subject, &original);

        assert_eq!(result.body.as_ref(), &cut(inner, c("reply")));
    }

    #[test]
    fn producer_column_preserves_rows_and_substitutes_each_rows_own_binder() {
        let subject = Subject::Producer(producer("number"));
        let first = c_pattern("alpha");
        let second = c_pattern("beta");
        let third = c_pattern("gamma");

        let matrix = vec![
            row(vec![p_pattern("x"), first.clone()], exit(p("x"))),
            row(
                vec![p_pattern("y"), second.clone()],
                print(p("y"), exit(integer(1))),
            ),
            row(vec![p_wildcard(), third.clone()], exit(integer(2))),
        ];
        let snapshot = matrix.clone();

        let expected = vec![
            row(vec![first], exit(p("number"))),
            row(vec![second], print(p("number"), exit(integer(1)))),
            row(vec![third], exit(integer(2))),
        ];

        let result = remove_irrefutable_column(&subject, &matrix);

        assert_eq!(result, expected);
        assert!(Rc::ptr_eq(&result[2].body, &matrix[2].body));
        assert_eq!(matrix, snapshot);
    }

    #[test]
    fn consumer_column_preserves_rows_and_substitutes_each_rows_own_binder() {
        let subject = Subject::Consumer(consumer("reply"));
        let first = p_pattern("x");
        let second = p_pattern("y");
        let third = p_pattern("z");

        let matrix = vec![
            row(
                vec![c_pattern("alpha"), first.clone()],
                cut(integer(0), c("alpha")),
            ),
            row(
                vec![c_pattern("beta"), second.clone()],
                cut(integer(1), c("beta")),
            ),
            row(vec![c_wildcard(), third.clone()], exit(integer(2))),
        ];

        let expected = vec![
            row(vec![first], cut(integer(0), c("reply"))),
            row(vec![second], cut(integer(1), c("reply"))),
            row(vec![third], exit(integer(2))),
        ];

        let result = remove_irrefutable_column(&subject, &matrix);

        assert_eq!(result, expected);
        assert!(Rc::ptr_eq(&result[2].body, &matrix[2].body));
    }

    #[test]
    fn removing_the_last_column_keeps_the_rows_for_first_match_selection() {
        let subject = Subject::Producer(producer("number"));

        let matrix = vec![
            row(vec![p_pattern("x")], exit(p("x"))),
            row(vec![p_wildcard()], exit(integer(99))),
        ];

        let result = remove_irrefutable_column(&subject, &matrix);

        assert_eq!(result.len(), 2);
        assert!(result.iter().all(|row| row.patterns.is_empty()));
        assert_eq!(result[0].body.as_ref(), &exit(p("number")));
        assert_eq!(result[1].body.as_ref(), &exit(integer(99)));
    }
}
