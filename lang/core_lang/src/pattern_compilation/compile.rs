//! Backtracking compilation of working matrices into flat Core.

use std::rc::Rc;

use crate::pattern_typing::{PatternError, PatternSignature};
use crate::syntax::{Clause, Cns, Cut, Prd, Statement, Term, Ty, XCase};

use super::{
    failure::FailureTarget,
    irrefutable::remove_irrefutable_column,
    matrix::{ColumnKind, Matrix, Subject, atoms, classify_first_column, simple_prefix_len},
    specialize::specialize,
    state::CompilationState,
};

/// Compiles a working matrix into a flat Core statement.
///
/// Requires well-typed rows aligned with the subject vector.
/// Clause bodies must already be compiled to flat Core.
pub fn compile_matrix(
    subjects: &[Subject],
    matrix: Matrix,
    failure: &FailureTarget,
    signature: &PatternSignature<'_>,
    state: &mut CompilationState,
) -> Result<Statement, PatternError> {
    // No rows left in matrix
    if matrix.is_empty() {
        return Ok(failure.emit());
    }

    // No subjects left
    if subjects.is_empty() {
        return Ok(matrix[0].body.as_ref().clone());
    }

    match classify_first_column(&matrix) {
        ColumnKind::Irrefutable => {
            let first_subject = &subjects[0];
            let new_matrix = remove_irrefutable_column(first_subject, &matrix);

            compile_matrix(&subjects[1..], new_matrix, failure, signature, state)
        }
        ColumnKind::Xtor => {
            match &subjects[0] {
                Subject::Producer(p) => {
                    let ty_name = match &p.ty {
                        Ty::Decl(name) => name,
                        Ty::I64 => {
                            return Err(PatternError::ExpectedDataType {
                                found: p.ty.clone(),
                            });
                        }
                    };

                    let declaration = match signature.find_data_type(ty_name) {
                        Some(declaration) => declaration,
                        None => {
                            return Err(PatternError::ExpectedDataType {
                                found: p.ty.clone(),
                            });
                        }
                    };

                    let mut clauses: Vec<Clause<Cns>> = vec![];

                    for constructor in &declaration.xtors {
                        // Build the flat branch and compile its remaining patterns.
                        let context = state.fresh_context(&constructor.args);
                        let mut branch_subjects = atoms(&context);
                        branch_subjects.extend_from_slice(&subjects[1..]);
                        let branch_matrix = specialize(&constructor.name, &matrix);

                        let branch_body = compile_matrix(
                            &branch_subjects,
                            branch_matrix,
                            failure,
                            signature,
                            state,
                        )?;

                        let clause = Clause {
                            prdcns: Cns,
                            xtor: constructor.name.clone(),
                            context,
                            body: Rc::new(branch_body),
                        };

                        clauses.push(clause);
                    }

                    let consumer = Term::XCase(XCase {
                        prdcns: Cns,
                        clauses,
                        ty: p.ty.clone(),
                    });
                    let producer = Term::XVar(p.clone());

                    Ok(Statement::Cut(Cut::new(producer, consumer, p.ty.clone())))
                }
                Subject::Consumer(c) => {
                    let ty_name = match &c.ty {
                        Ty::Decl(name) => name,
                        Ty::I64 => {
                            return Err(PatternError::ExpectedCodataType {
                                found: c.ty.clone(),
                            });
                        }
                    };

                    let declaration = match signature.find_codata_type(ty_name) {
                        Some(declaration) => declaration,
                        None => {
                            return Err(PatternError::ExpectedCodataType {
                                found: c.ty.clone(),
                            });
                        }
                    };

                    let mut clauses: Vec<Clause<Prd>> = vec![];

                    for destructor in &declaration.xtors {
                        // Build the flat branch and compile its remaining patterns.
                        let context = state.fresh_context(&destructor.args);
                        let mut branch_subjects = atoms(&context);
                        branch_subjects.extend_from_slice(&subjects[1..]);
                        let branch_matrix = specialize(&destructor.name, &matrix);

                        let branch_body = compile_matrix(
                            &branch_subjects,
                            branch_matrix,
                            failure,
                            signature,
                            state,
                        )?;

                        let clause = Clause {
                            prdcns: Prd,
                            xtor: destructor.name.clone(),
                            context,
                            body: Rc::new(branch_body),
                        };

                        clauses.push(clause);
                    }

                    let consumer = Term::XVar(c.clone());
                    let producer = Term::XCase(XCase {
                        prdcns: Prd,
                        clauses,
                        ty: c.ty.clone(),
                    });

                    Ok(Statement::Cut(Cut::new(producer, consumer, c.ty.clone())))
                }
            }
        }
        ColumnKind::Mixed => {
            let prefix_len = simple_prefix_len(&matrix);
            let mut prefix = matrix;
            let rest = prefix.split_off(prefix_len);

            let rest_code = compile_matrix(subjects, rest, failure, signature, state)?;
            let rest_failure = state.lift_failure(rest_code);

            // Compile later clauses first so the prefix can jump to them on failure.
            compile_matrix(subjects, prefix, &rest_failure, signature, state)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pattern_compilation::{
        failure::FailureTarget,
        matrix::{Matrix, Row, atoms},
        state::CompilationState,
    };
    use crate::pattern_typing::{PatternSignature, check_patterns};
    use crate::syntax::arguments::Argument;
    use crate::syntax::*;
    use crate::traits::Subst;
    use std::rc::Rc;

    fn id(name: &str) -> Identifier {
        Identifier::new(name.to_string())
    }

    fn ty(name: &str) -> Ty {
        Ty::Decl(id(name))
    }

    fn binding(name: &str, chi: Chirality, ty: Ty) -> ContextBinding {
        ContextBinding {
            var: id(name),
            chi,
            ty,
        }
    }

    fn context(bindings: Vec<ContextBinding>) -> TypingContext {
        TypingContext { bindings }
    }

    fn integer(value: i64) -> Term<Prd> {
        Term::Literal(Literal { lit: value })
    }

    fn exit(value: i64) -> Statement {
        Statement::Exit(Exit {
            arg: Rc::new(integer(value)),
            ty: Ty::I64,
        })
    }

    fn pvar(name: &str, ty: Ty) -> AnyPattern {
        AnyPattern::Producer(Pattern::XVar(XVar {
            prdcns: Prd,
            var: id(name),
            ty,
        }))
    }

    fn cvar(name: &str, ty: Ty) -> AnyPattern {
        AnyPattern::Consumer(Pattern::XVar(XVar {
            prdcns: Cns,
            var: id(name),
            ty,
        }))
    }

    fn wildcard() -> AnyPattern {
        AnyPattern::Producer(Pattern::Wildcard {
            chi: Prd,
            ty: ty("Nat"),
        })
    }

    fn ctor(name: &str, args: PatternVec) -> AnyPattern {
        AnyPattern::Producer(Pattern::Xtor(Xtor {
            prdcns: Prd,
            name: id(name),
            args,
            ty: ty("Nat"),
        }))
    }

    fn dtor(name: &str, args: PatternVec) -> AnyPattern {
        AnyPattern::Consumer(Pattern::Xtor(Xtor {
            prdcns: Cns,
            name: id(name),
            args,
            ty: ty("Stream"),
        }))
    }

    fn row(patterns: PatternVec, body: Statement) -> Row {
        Row {
            patterns,
            body: Rc::new(body),
        }
    }

    fn nat(value: usize) -> Term<Prd> {
        let (name, entries) = if value == 0 {
            ("Zero", vec![])
        } else {
            ("Succ", vec![Argument::Producer(nat(value - 1))])
        };

        Term::Xtor(Xtor {
            prdcns: Prd,
            name: id(name),
            args: Arguments { entries },
            ty: ty("Nat"),
        })
    }

    fn observation(name: &str, next: Term<Cns>) -> Term<Cns> {
        Term::Xtor(Xtor {
            prdcns: Cns,
            name: id(name),
            args: Arguments {
                entries: vec![Argument::Consumer(next)],
            },
            ty: ty("Stream"),
        })
    }

    // A concrete I64 continuation used to observe covariable substitution.
    fn sink() -> Term<Cns> {
        Term::Mu(Mu {
            prdcns: Cns,
            variable: id("result"),
            ty: Ty::I64,
            statement: Rc::new(Statement::Exit(Exit {
                arg: Rc::new(Term::XVar(XVar {
                    prdcns: Prd,
                    var: id("result"),
                    ty: Ty::I64,
                })),
                ty: Ty::I64,
            })),
        })
    }

    fn program(scope: TypingContext) -> Prog {
        Prog {
            defs: vec![Def {
                name: id("main"),
                context: scope,
                body: exit(0),
            }],
            data_types: vec![
                DataDeclaration {
                    dat: Data,
                    name: id("Nat"),
                    xtors: vec![
                        CtorSig {
                            xtor: Data,
                            name: id("Zero"),
                            args: TypingContext::default(),
                        },
                        CtorSig {
                            xtor: Data,
                            name: id("Succ"),
                            args: context(vec![binding("n", Chirality::Prd, ty("Nat"))]),
                        },
                    ],
                },
                DataDeclaration {
                    dat: Data,
                    name: id("Request"),
                    xtors: vec![CtorSig {
                        xtor: Data,
                        name: id("Send"),
                        args: context(vec![
                            binding("number", Chirality::Prd, ty("Nat")),
                            binding("reply", Chirality::Cns, ty("Stream")),
                        ]),
                    }],
                },
            ],
            codata_types: vec![CodataDeclaration {
                dat: Codata,
                name: id("Stream"),
                xtors: vec![
                    DtorSig {
                        xtor: Codata,
                        name: id("head"),
                        args: context(vec![binding("out", Chirality::Cns, Ty::I64)]),
                    },
                    DtorSig {
                        xtor: Codata,
                        name: id("tail"),
                        args: context(vec![binding("rest", Chirality::Cns, ty("Stream"))]),
                    },
                ],
            }],
            max_id: 0,
        }
    }

    // Checks row patterns, then type-checks the complete generated flat program.
    fn compile(scope: TypingContext, matrix: Matrix) -> Prog {
        let mut result = program(scope.clone());

        let signature = PatternSignature {
            data_types: &result.data_types,
            codata_types: &result.codata_types,
        };

        let omega = subject_typing(&scope);

        for row in &matrix {
            check_patterns(&row.patterns, &omega, &signature).unwrap();
        }

        let mut state = CompilationState::new(&result);

        result.defs[0].body = compile_matrix(
            &atoms(&scope),
            matrix,
            &FailureTarget::Impossible,
            &signature,
            &mut state,
        )
        .unwrap();

        result.defs.extend(state.generated_defs);
        result.max_id = state.max_id;

        assert_eq!(crate::typing::check_program(&result), Ok(()));

        result
    }

    // Uses Core's existing simultaneous substitution for branch and call parameters.
    fn instantiate(body: &Statement, parameters: &TypingContext, args: &[Argument]) -> Statement {
        assert_eq!(parameters.bindings.len(), args.len());

        let mut producers = vec![];
        let mut consumers = vec![];

        for (binding, arg) in parameters.bindings.iter().zip(args) {
            match (&binding.chi, arg) {
                (Chirality::Prd, Argument::Producer(p)) => {
                    producers.push((binding.var.clone(), p.clone()));
                }
                (Chirality::Cns, Argument::Consumer(c)) => {
                    consumers.push((binding.var.clone(), c.clone()));
                }
                _ => panic!("Parameter and argument chiralities differ"),
            }
        }

        body.clone().subst_sim(&producers, &consumers)
    }

    // Executes only the flat Core fragment needed here, with a fixed step limit.
    // Exit returns its code to the test; it never terminates the test process.
    fn run(program: &Prog, args: Vec<Argument>) -> i64 {
        let main = &program.defs[0];
        let mut statement = instantiate(&main.body, &main.context, &args);

        for _ in 0..1000 {
            statement = match &statement {
                Statement::Exit(exit) => match exit.arg.as_ref() {
                    Term::Literal(literal) => return literal.lit,
                    other => panic!("Expected a literal exit code: {other:?}"),
                },

                Statement::Call(call) => {
                    let def = program
                        .defs
                        .iter()
                        .find(|def| def.name == call.name)
                        .unwrap();

                    instantiate(&def.body, &def.context, &call.args.entries)
                }

                Statement::Cut(cut) => match (cut.producer.as_ref(), cut.consumer.as_ref()) {
                    (Term::Xtor(value), Term::XCase(case)) => {
                        let clause = case
                            .clauses
                            .iter()
                            .find(|clause| clause.xtor == value.name)
                            .unwrap();

                        instantiate(&clause.body, &clause.context, &value.args.entries)
                    }

                    (Term::XCase(new), Term::Xtor(observation)) => {
                        let clause = new
                            .clauses
                            .iter()
                            .find(|clause| clause.xtor == observation.name)
                            .unwrap();

                        instantiate(&clause.body, &clause.context, &observation.args.entries)
                    }

                    (Term::Literal(_), Term::Mu(mu)) => mu
                        .statement
                        .as_ref()
                        .clone()
                        .subst_var(mu.variable.clone(), cut.producer.as_ref().clone()),

                    other => panic!("Unsupported test cut: {other:?}"),
                },

                other => panic!("Unsupported test statement: {other:?}"),
            };
        }

        panic!("Test reduction exceeded its step limit");
    }

    #[test]
    fn empty_matrix_uses_failure_even_without_subjects() {
        for scope in [
            TypingContext::default(),
            context(vec![binding("s", Chirality::Prd, ty("Nat"))]),
        ] {
            let compiled = compile(scope, vec![]);

            assert_eq!(compiled.defs[0].body, FailureTarget::Impossible.emit(),);
        }
    }

    #[test]
    fn exhausted_subjects_choose_the_first_row() {
        let compiled = compile(
            TypingContext::default(),
            vec![row(vec![], exit(10)), row(vec![], exit(20))],
        );

        assert_eq!(run(&compiled, vec![]), 10);
        assert_eq!(compiled.defs.len(), 1);
    }

    #[test]
    fn irrefutable_column_substitutes_the_subject_and_preserves_priority() {
        let body = Statement::Exit(Exit {
            arg: Rc::new(Term::XVar(XVar {
                prdcns: Prd,
                var: id("x"),
                ty: Ty::I64,
            })),
            ty: Ty::I64,
        });

        let compiled = compile(
            context(vec![binding("s", Chirality::Prd, Ty::I64)]),
            vec![
                row(vec![pvar("x", Ty::I64)], body),
                row(
                    vec![AnyPattern::Producer(Pattern::Wildcard {
                        chi: Prd,
                        ty: Ty::I64,
                    })],
                    exit(20),
                ),
            ],
        );

        assert_eq!(run(&compiled, vec![Argument::Producer(integer(42))]), 42,);
        assert_eq!(compiled.defs.len(), 1);
    }

    #[test]
    fn nested_constructors_use_declaration_order_and_match_all_depths() {
        let compiled = compile(
            context(vec![binding("s", Chirality::Prd, ty("Nat"))]),
            vec![
                row(vec![ctor("Succ", vec![ctor("Zero", vec![])])], exit(10)),
                row(
                    vec![ctor("Succ", vec![ctor("Succ", vec![pvar("x", ty("Nat"))])])],
                    exit(20),
                ),
                row(vec![ctor("Zero", vec![])], exit(30)),
            ],
        );

        let Statement::Cut(cut) = &compiled.defs[0].body else {
            panic!("Expected a cut")
        };

        let Term::XCase(case) = cut.consumer.as_ref() else {
            panic!("Expected a case consumer")
        };

        let names: Vec<_> = case
            .clauses
            .iter()
            .map(|clause| clause.xtor.clone())
            .collect();

        assert_eq!(names, vec![id("Zero"), id("Succ")]);

        for (input, expected) in [(0, 30), (1, 10), (2, 20), (3, 20)] {
            assert_eq!(
                run(&compiled, vec![Argument::Producer(nat(input))]),
                expected,
            );
        }
    }

    #[test]
    fn absent_constructor_specialization_uses_failure() {
        let compiled = compile(
            context(vec![binding("s", Chirality::Prd, ty("Nat"))]),
            vec![row(vec![ctor("Zero", vec![])], exit(10))],
        );

        assert_eq!(run(&compiled, vec![Argument::Producer(nat(0))]), 10);
        assert_eq!(run(&compiled, vec![Argument::Producer(nat(1))]), 1);
    }

    #[test]
    fn mixed_groups_preserve_remaining_subjects_and_first_match_priority() {
        let compiled = compile(
            context(vec![
                binding("a", Chirality::Prd, ty("Nat")),
                binding("b", Chirality::Prd, ty("Nat")),
            ]),
            vec![
                row(vec![ctor("Zero", vec![]), wildcard()], exit(10)),
                row(vec![pvar("x", ty("Nat")), ctor("Zero", vec![])], exit(20)),
                row(
                    vec![
                        ctor("Succ", vec![pvar("y", ty("Nat"))]),
                        ctor("Succ", vec![pvar("z", ty("Nat"))]),
                    ],
                    exit(30),
                ),
            ],
        );

        assert!(
            compiled.defs.len() > 1,
            "Expected lifted fallback definitions",
        );

        for (a, b, expected) in [(0, 0, 10), (0, 1, 10), (1, 0, 20), (1, 1, 30), (2, 3, 30)] {
            assert_eq!(
                run(
                    &compiled,
                    vec![Argument::Producer(nat(a)), Argument::Producer(nat(b)),],
                ),
                expected,
            );
        }
    }

    #[test]
    fn an_earlier_irrefutable_row_shadows_later_constructor_rows() {
        let compiled = compile(
            context(vec![binding("s", Chirality::Prd, ty("Nat"))]),
            vec![
                row(vec![wildcard()], exit(10)),
                row(vec![ctor("Zero", vec![])], exit(20)),
            ],
        );

        for input in [0, 1, 2] {
            assert_eq!(run(&compiled, vec![Argument::Producer(nat(input))]), 10,);
        }
    }

    #[test]
    fn nested_destructors_preserve_covariables_and_allow_short_fallbacks() {
        let use_alpha = Statement::Cut(Cut::new(
            integer(42),
            Term::XVar(XVar {
                prdcns: Cns,
                var: id("alpha"),
                ty: Ty::I64,
            }),
            Ty::I64,
        ));

        let compiled = compile(
            context(vec![binding("k", Chirality::Cns, ty("Stream"))]),
            vec![
                row(
                    vec![dtor(
                        "tail",
                        vec![dtor("head", vec![cvar("alpha", Ty::I64)])],
                    )],
                    use_alpha,
                ),
                row(vec![dtor("head", vec![cvar("beta", Ty::I64)])], exit(20)),
                row(
                    vec![dtor("tail", vec![cvar("rest", ty("Stream"))])],
                    exit(30),
                ),
            ],
        );

        let Statement::Cut(cut) = &compiled.defs[0].body else {
            panic!("Expected a cut")
        };

        let Term::XCase(new) = cut.producer.as_ref() else {
            panic!("Expected a new producer")
        };

        let names: Vec<_> = new
            .clauses
            .iter()
            .map(|clause| clause.xtor.clone())
            .collect();

        assert_eq!(names, vec![id("head"), id("tail")]);

        let unused = Term::XVar(XVar {
            prdcns: Cns,
            var: id("unused"),
            ty: ty("Stream"),
        });

        for (input, expected) in [
            (observation("tail", observation("head", sink())), 42),
            (observation("head", sink()), 20),
            (observation("tail", observation("tail", unused)), 30),
        ] {
            assert_eq!(run(&compiled, vec![Argument::Consumer(input)]), expected,);
        }
    }

    #[test]
    fn an_earlier_short_clause_shadows_a_later_long_clause() {
        let compiled = compile(
            context(vec![binding("k", Chirality::Cns, ty("Stream"))]),
            vec![
                row(
                    vec![dtor("tail", vec![cvar("rest", ty("Stream"))])],
                    exit(30),
                ),
                row(
                    vec![dtor(
                        "tail",
                        vec![dtor("head", vec![cvar("alpha", Ty::I64)])],
                    )],
                    exit(10),
                ),
                row(vec![dtor("head", vec![cvar("beta", Ty::I64)])], exit(20)),
            ],
        );

        assert_eq!(
            run(
                &compiled,
                vec![Argument::Consumer(observation(
                    "tail",
                    observation("head", sink()),
                ))],
            ),
            30,
        );
    }

    #[test]
    fn backtracking_preserves_mixed_chirality_constructor_fields() {
        let send = |args| {
            AnyPattern::Producer(Pattern::Xtor(Xtor {
                prdcns: Prd,
                name: id("Send"),
                args,
                ty: ty("Request"),
            }))
        };

        let compiled = compile(
            context(vec![binding("request", Chirality::Prd, ty("Request"))]),
            vec![
                row(
                    vec![send(vec![
                        ctor("Succ", vec![ctor("Zero", vec![])]),
                        dtor("head", vec![cvar("alpha", Ty::I64)]),
                    ])],
                    exit(10),
                ),
                row(
                    vec![send(vec![
                        pvar("x", ty("Nat")),
                        dtor("tail", vec![cvar("rest", ty("Stream"))]),
                    ])],
                    exit(20),
                ),
                row(
                    vec![send(vec![pvar("x", ty("Nat")), cvar("k", ty("Stream"))])],
                    exit(30),
                ),
            ],
        );

        assert!(compiled.defs.len() > 1);

        for (number, observation, expected) in [
            (1, observation("head", sink()), 10),
            (2, observation("head", sink()), 30),
            (1, observation("tail", observation("head", sink())), 20),
            (0, observation("head", sink()), 30),
        ] {
            let input = Term::Xtor(Xtor {
                prdcns: Prd,
                name: id("Send"),
                ty: ty("Request"),
                args: Arguments {
                    entries: vec![
                        Argument::Producer(nat(number)),
                        Argument::Consumer(observation),
                    ],
                },
            });

            assert_eq!(run(&compiled, vec![Argument::Producer(input)]), expected,);
        }
    }
}
