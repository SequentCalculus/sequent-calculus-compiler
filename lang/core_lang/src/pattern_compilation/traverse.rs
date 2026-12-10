//! Traverses Core syntax and compiles nested matches into flat Core.

use super::compile::compile_match;

use std::rc::Rc;
use std::vec;

use crate::pattern_typing::{PatternError, PatternSignature};
use crate::syntax::{Arguments, Chi, Prog, Statement, Term, arguments::Argument};

use super::state::CompilationState;

/// Compiles nested matches throughout a Core term, preserving its chirality.
pub(crate) fn compile_term<C: Chi>(
    term: Term<C>,
    signature: &PatternSignature<'_>,
    state: &mut CompilationState,
) -> Result<Term<C>, PatternError> {
    match term {
        Term::XVar(xvar) => Ok(Term::XVar(xvar)),
        Term::Literal(lit) => Ok(Term::Literal(lit)),
        Term::Op(mut op) => {
            let first = Rc::unwrap_or_clone(op.fst);
            let second = Rc::unwrap_or_clone(op.snd);
            op.fst = Rc::new(compile_term(first, signature, state)?);
            op.snd = Rc::new(compile_term(second, signature, state)?);

            Ok(Term::Op(op))
        }
        Term::Mu(mut mu) => {
            mu.statement = Rc::new(compile_statement(
                Rc::unwrap_or_clone(mu.statement),
                signature,
                state,
            )?);

            Ok(Term::Mu(mu))
        }
        Term::Xtor(mut xtor) => {
            xtor.args = compile_arguments(xtor.args, signature, state)?;

            Ok(Term::Xtor(xtor))
        }
        Term::XCase(mut xcase) => {
            let mut clauses = vec![];

            for mut clause in xcase.clauses {
                clause.body = Rc::new(compile_statement(
                    Rc::unwrap_or_clone(clause.body),
                    signature,
                    state,
                )?);
                clauses.push(clause);
            }

            xcase.clauses = clauses;

            Ok(Term::XCase(xcase))
        }
        Term::NestedXCase(mut xcase) => {
            let mut clauses = vec![];

            for mut clause in xcase.clauses {
                clause.body = Rc::new(compile_statement(
                    Rc::unwrap_or_clone(clause.body),
                    signature,
                    state,
                )?);
                clauses.push(clause);
            }

            xcase.clauses = clauses;

            compile_match(&xcase, signature, state)
        }
    }
}

pub(crate) fn compile_statement(
    statement: Statement,
    signature: &PatternSignature<'_>,
    state: &mut CompilationState,
) -> Result<Statement, PatternError> {
    match statement {
        Statement::Cut(mut cut) => {
            cut.producer = Rc::new(compile_term(
                Rc::unwrap_or_clone(cut.producer),
                signature,
                state,
            )?);
            cut.consumer = Rc::new(compile_term(
                Rc::unwrap_or_clone(cut.consumer),
                signature,
                state,
            )?);

            Ok(Statement::Cut(cut))
        }
        Statement::IfC(mut ifc) => {
            ifc.fst = Rc::new(compile_term(
                Rc::unwrap_or_clone(ifc.fst),
                signature,
                state,
            )?);
            ifc.snd = match ifc.snd {
                Some(second) => Some(Rc::new(compile_term(
                    Rc::unwrap_or_clone(second),
                    signature,
                    state,
                )?)),
                None => None,
            };
            ifc.thenc = Rc::new(compile_statement(
                Rc::unwrap_or_clone(ifc.thenc),
                signature,
                state,
            )?);
            ifc.elsec = Rc::new(compile_statement(
                Rc::unwrap_or_clone(ifc.elsec),
                signature,
                state,
            )?);

            Ok(Statement::IfC(ifc))
        }
        Statement::PrintI64(mut print) => {
            print.arg = Rc::new(compile_term(
                Rc::unwrap_or_clone(print.arg),
                signature,
                state,
            )?);
            print.next = Rc::new(compile_statement(
                Rc::unwrap_or_clone(print.next),
                signature,
                state,
            )?);

            Ok(Statement::PrintI64(print))
        }
        Statement::Call(mut call) => {
            call.args = compile_arguments(call.args, signature, state)?;

            Ok(Statement::Call(call))
        }
        Statement::Exit(mut exit) => {
            exit.arg = Rc::new(compile_term(
                Rc::unwrap_or_clone(exit.arg),
                signature,
                state,
            )?);

            Ok(Statement::Exit(exit))
        }
    }
}

/// Compiles nested matches in argument terms, preserving order and chirality.
pub(crate) fn compile_arguments(
    args: Arguments,
    signature: &PatternSignature<'_>,
    state: &mut CompilationState,
) -> Result<Arguments, PatternError> {
    let mut res = Arguments::default();

    for entry in args.entries {
        match entry {
            Argument::Producer(p) => {
                let compiled_arg = Argument::Producer(compile_term(p, signature, state)?);
                res.entries.push(compiled_arg);
            }
            Argument::Consumer(c) => {
                let compiled_arg = Argument::Consumer(compile_term(c, signature, state)?);
                res.entries.push(compiled_arg);
            }
        }
    }

    Ok(res)
}

/// Compiles nested matches throughout a Core program.
///
/// Requires well-typed and exhaustive nested matches.
pub fn compile_program(mut program: Prog) -> Result<Prog, PatternError> {
    let mut state = CompilationState::new(&program);
    let signature = PatternSignature {
        data_types: &program.data_types,
        codata_types: &program.codata_types,
    };
    let mut defs = vec![];

    for mut def in program.defs {
        def.body = compile_statement(def.body, &signature, &mut state)?;
        defs.push(def);
    }
    defs.append(&mut state.generated_defs);
    program.defs = defs;
    program.max_id = state.max_id;

    Ok(program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::syntax::statements::print::PrintI64;
    use crate::syntax::*;
    use std::collections::BTreeSet;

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

    fn pvar(name: &str, ty: Ty) -> Term<Prd> {
        Term::XVar(XVar {
            prdcns: Prd,
            var: id(name),
            ty,
        })
    }

    fn cvar(name: &str, ty: Ty) -> Term<Cns> {
        Term::XVar(XVar {
            prdcns: Cns,
            var: id(name),
            ty,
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

    fn nested_clause(pattern: AnyPattern, body: Statement) -> NestedClause {
        NestedClause {
            pattern,
            body: Rc::new(body),
        }
    }

    // Exhaustive constructor/wildcard clauses that exercise backtracking.
    fn nested_case(success: Statement, fallback: Statement) -> Term<Cns> {
        let zero = AnyPattern::Producer(Pattern::Xtor(Xtor {
            prdcns: Prd,
            name: id("Zero"),
            args: vec![],
            ty: ty("Nat"),
        }));

        NestedXCase {
            prdcns: Cns,
            ty: ty("Nat"),
            clauses: vec![
                nested_clause(
                    AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Succ"),
                        args: vec![zero],
                        ty: ty("Nat"),
                    })),
                    success,
                ),
                nested_clause(
                    AnyPattern::Producer(Pattern::Wildcard {
                        chi: Prd,
                        ty: ty("Nat"),
                    }),
                    fallback,
                ),
            ],
        }
        .into()
    }

    // A closed I64 computation with a captured return consumer.
    fn nested_value(input: usize) -> Term<Prd> {
        let success = Statement::Cut(Cut::new(integer(10), cvar("ret", Ty::I64), Ty::I64));
        let fallback = Statement::Cut(Cut::new(integer(20), cvar("ret", Ty::I64), Ty::I64));

        Term::Mu(Mu {
            prdcns: Prd,
            variable: id("ret"),
            ty: Ty::I64,
            statement: Rc::new(Statement::Cut(Cut::new(
                nat(input),
                nested_case(success, fallback),
                ty("Nat"),
            ))),
        })
    }

    fn nested_new() -> Term<Prd> {
        let head = AnyPattern::Consumer(Pattern::Xtor(Xtor {
            prdcns: Cns,
            name: id("head"),
            ty: ty("Stream"),
            args: vec![AnyPattern::Consumer(Pattern::XVar(XVar {
                prdcns: Cns,
                var: id("out"),
                ty: Ty::I64,
            }))],
        }));

        let tail = AnyPattern::Consumer(Pattern::Xtor(Xtor {
            prdcns: Cns,
            name: id("tail"),
            ty: ty("Stream"),
            args: vec![AnyPattern::Consumer(Pattern::XVar(XVar {
                prdcns: Cns,
                var: id("next"),
                ty: ty("Stream"),
            }))],
        }));

        NestedXCase {
            prdcns: Prd,
            ty: ty("Stream"),
            clauses: vec![
                nested_clause(
                    head,
                    Statement::Cut(Cut::new(nested_value(1), cvar("out", Ty::I64), Ty::I64)),
                ),
                nested_clause(tail, exit(nested_value(2))),
            ],
        }
        .into()
    }

    fn ctor(name: &str, args: Vec<ContextBinding>) -> CtorSig {
        CtorSig {
            xtor: Data,
            name: id(name),
            args: context(args),
        }
    }

    fn dtor(name: &str, args: Vec<ContextBinding>) -> DtorSig {
        DtorSig {
            xtor: Codata,
            name: id(name),
            args: context(args),
        }
    }

    fn program(body: Statement) -> Prog {
        Prog {
            defs: vec![Def {
                name: id("main"),
                context: TypingContext::default(),
                body,
            }],
            data_types: vec![
                DataDeclaration {
                    dat: Data,
                    name: id("Nat"),
                    xtors: vec![
                        ctor("Zero", vec![]),
                        ctor("Succ", vec![binding("pred", Chirality::Prd, ty("Nat"))]),
                    ],
                },
                DataDeclaration {
                    dat: Data,
                    name: id("Request"),
                    xtors: vec![ctor(
                        "Send",
                        vec![
                            binding("payload", Chirality::Prd, Ty::I64),
                            binding("reply", Chirality::Cns, ty("Nat")),
                        ],
                    )],
                },
            ],
            codata_types: vec![CodataDeclaration {
                dat: Codata,
                name: id("Stream"),
                xtors: vec![
                    dtor("head", vec![binding("out", Chirality::Cns, Ty::I64)]),
                    dtor("tail", vec![binding("next", Chirality::Cns, ty("Stream"))]),
                ],
            }],
            max_id: 0,
        }
    }

    // The flat checker rejects remaining NestedXCase nodes in child positions too.
    fn compile_checked(original: Prog) -> Prog {
        let data_types = original.data_types.clone();
        let codata_types = original.codata_types.clone();

        let definitions: Vec<_> = original
            .defs
            .iter()
            .map(|def| (def.name.clone(), def.context.clone()))
            .collect();

        let compiled = compile_program(original).unwrap();

        assert_eq!(compiled.data_types, data_types);
        assert_eq!(compiled.codata_types, codata_types);
        assert!(compiled.defs.len() >= definitions.len());

        for ((name, context), def) in definitions.iter().zip(&compiled.defs) {
            assert_eq!(&def.name, name);
            assert_eq!(&def.context, context);
        }

        assert_eq!(crate::typing::check_program(&compiled), Ok(()));

        let _focused = compiled.clone().focus();

        compiled
    }

    #[test]
    fn preserves_programs_without_nested_matches_and_empty_programs() {
        let sink = Term::Mu(Mu {
            prdcns: Cns,
            variable: id("unused"),
            ty: ty("Nat"),
            statement: Rc::new(exit(integer(0))),
        });

        let call = Statement::Call(Call {
            name: id("worker"),
            ty: Ty::I64,
            args: Arguments {
                entries: vec![Argument::Producer(integer(4)), Argument::Consumer(sink)],
            },
        });

        let body = Statement::PrintI64(PrintI64 {
            newline: false,
            arg: Rc::new(Term::Op(Op {
                fst: Rc::new(integer(2)),
                op: BinOp::Sum,
                snd: Rc::new(integer(3)),
            })),
            next: Rc::new(call),
        });

        let mut original = program(body);

        original.defs.push(Def {
            name: id("worker"),
            context: context(vec![
                binding("x", Chirality::Prd, Ty::I64),
                binding("k", Chirality::Cns, ty("Nat")),
            ]),
            body: exit(pvar("x", Ty::I64)),
        });

        assert_eq!(compile_checked(original.clone()), original);

        let mut empty = program(exit(integer(0)));
        empty.defs.clear();

        assert_eq!(compile_checked(empty.clone()), empty);
    }

    #[test]
    fn visits_operation_operands_conditionals_prints_and_exits() {
        for has_second in [false, true] {
            let body = Statement::IfC(IfC {
                sort: IfSort::LessOrEqual,
                fst: Rc::new(Term::Op(Op {
                    fst: Rc::new(nested_value(0)),
                    op: BinOp::Sum,
                    snd: Rc::new(nested_value(1)),
                })),
                snd: if has_second {
                    Some(Rc::new(nested_value(2)))
                } else {
                    None
                },
                thenc: Rc::new(Statement::PrintI64(PrintI64 {
                    newline: true,
                    arg: Rc::new(nested_value(3)),
                    next: Rc::new(exit(nested_value(4))),
                })),
                elsec: Rc::new(exit(nested_value(5))),
            });

            let compiled = compile_checked(program(body));

            let Statement::IfC(ifc) = &compiled.defs[0].body else {
                panic!("Expected a conditional")
            };

            assert_eq!(ifc.sort, IfSort::LessOrEqual);
            assert_eq!(ifc.snd.is_some(), has_second);

            let Term::Op(op) = ifc.fst.as_ref() else {
                panic!("Expected an operation")
            };

            assert_eq!(op.op, BinOp::Sum);

            let Statement::PrintI64(print) = ifc.thenc.as_ref() else {
                panic!("Expected a print")
            };

            assert!(print.newline);
        }
    }

    #[test]
    fn visits_both_xtor_argument_chiralities_and_flat_case_bodies() {
        let producer = Term::Xtor(Xtor {
            prdcns: Prd,
            name: id("Send"),
            ty: ty("Request"),
            args: Arguments {
                entries: vec![
                    Argument::Producer(nested_value(1)),
                    Argument::Consumer(nested_case(exit(integer(10)), exit(integer(20)))),
                ],
            },
        });

        let consumer = Term::XCase(XCase {
            prdcns: Cns,
            ty: ty("Request"),
            clauses: vec![Clause {
                prdcns: Cns,
                xtor: id("Send"),
                context: context(vec![
                    binding("payload", Chirality::Prd, Ty::I64),
                    binding("reply", Chirality::Cns, ty("Nat")),
                ]),
                body: Rc::new(exit(nested_value(2))),
            }],
        });

        let compiled = compile_checked(program(Statement::Cut(Cut::new(
            producer,
            consumer,
            ty("Request"),
        ))));

        let Statement::Cut(cut) = &compiled.defs[0].body else {
            panic!("Expected a cut")
        };

        let Term::Xtor(xtor) = cut.producer.as_ref() else {
            panic!("Expected a constructor")
        };

        assert_eq!(xtor.name, id("Send"));
        assert!(matches!(
            &xtor.args.entries[..],
            [Argument::Producer(_), Argument::Consumer(_)],
        ));

        let Term::XCase(case) = cut.consumer.as_ref() else {
            panic!("Expected the original flat case")
        };

        assert_eq!(case.clauses[0].xtor, id("Send"));
    }

    #[test]
    fn visits_call_arguments_and_definitions_declared_later() {
        let call = Statement::Call(Call {
            name: id("worker"),
            ty: Ty::I64,
            args: Arguments {
                entries: vec![
                    Argument::Producer(nested_value(1)),
                    Argument::Consumer(nested_case(exit(integer(10)), exit(integer(20)))),
                ],
            },
        });

        let mut original = program(call);

        original.defs.push(Def {
            name: id("worker"),
            context: context(vec![
                binding("x", Chirality::Prd, Ty::I64),
                binding("k", Chirality::Cns, ty("Nat")),
            ]),
            body: exit(nested_value(2)),
        });

        let compiled = compile_checked(original);

        let Statement::Call(call) = &compiled.defs[0].body else {
            panic!("Expected a call")
        };

        assert_eq!(call.name, id("worker"));
        assert_eq!(call.ty, Ty::I64);
        assert!(matches!(
            &call.args.entries[..],
            [Argument::Producer(_), Argument::Consumer(_)],
        ));
    }

    #[test]
    fn compiles_clause_bodies_before_their_enclosing_case_and_new() {
        let sink = Term::Mu(Mu {
            prdcns: Cns,
            variable: id("result"),
            ty: Ty::I64,
            statement: Rc::new(exit(pvar("result", Ty::I64))),
        });

        let observation = Term::Xtor(Xtor {
            prdcns: Cns,
            name: id("head"),
            ty: ty("Stream"),
            args: Arguments {
                entries: vec![Argument::Consumer(sink)],
            },
        });

        let case: Term<Cns> = NestedXCase {
            prdcns: Cns,
            ty: ty("Nat"),
            clauses: vec![
                nested_clause(
                    AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Succ"),
                        ty: ty("Nat"),
                        args: vec![AnyPattern::Producer(Pattern::XVar(XVar {
                            prdcns: Prd,
                            var: id("n"),
                            ty: ty("Nat"),
                        }))],
                    })),
                    Statement::Cut(Cut::new(nested_new(), observation, ty("Stream"))),
                ),
                nested_clause(
                    AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id("Zero"),
                        args: vec![],
                        ty: ty("Nat"),
                    })),
                    exit(nested_value(0)),
                ),
            ],
        }
        .into();

        let compiled = compile_checked(program(Statement::Cut(Cut::new(nat(1), case, ty("Nat")))));

        assert!(
            compiled.defs.len() > 1,
            "Expected handlers from nested clause bodies",
        );
    }

    #[test]
    fn shares_ids_and_reserves_all_original_definition_names() {
        let mut existing = id("value");
        existing.id = 100;

        let mut original = program(Statement::Cut(Cut::new(
            Term::XVar(XVar {
                prdcns: Prd,
                var: existing.clone(),
                ty: ty("Nat"),
            }),
            nested_case(exit(integer(10)), exit(integer(20))),
            ty("Nat"),
        )));

        original.defs[0].context = context(vec![ContextBinding {
            var: existing,
            chi: Chirality::Prd,
            ty: ty("Nat"),
        }]);

        original.defs.push(Def {
            name: id("second"),
            context: TypingContext::default(),
            body: Statement::Cut(Cut::new(
                nat(1),
                nested_case(exit(integer(10)), exit(integer(20))),
                ty("Nat"),
            )),
        });

        original.defs.push(Def {
            name: id("match_fail_0"),
            context: TypingContext::default(),
            body: exit(integer(0)),
        });

        original.max_id = 100;

        let compiled = compile_checked(original);
        let mut subject_ids = vec![];

        for def in &compiled.defs[..2] {
            let Statement::Cut(cut) = &def.body else {
                panic!("Expected a cut")
            };

            let Term::Mu(mu) = cut.consumer.as_ref() else {
                panic!("Expected a whole-subject binder")
            };

            subject_ids.push(mu.variable.id);
        }

        assert!(subject_ids[0] > 100);
        assert!(subject_ids[1] > subject_ids[0]);
        assert!(compiled.max_id >= subject_ids[1]);

        let names: Vec<_> = compiled.defs[3..]
            .iter()
            .map(|def| def.name.name.clone())
            .collect();

        assert!(!names.is_empty());
        assert!(names.iter().all(|name| name != "match_fail_0"));

        let unique: BTreeSet<_> = names.iter().collect();
        assert_eq!(unique.len(), names.len());
    }

    #[test]
    fn propagates_match_errors_from_deep_argument_positions() {
        let invalid: Term<Cns> = NestedXCase {
            prdcns: Cns,
            clauses: vec![],
            ty: Ty::I64,
        }
        .into();

        let arg = Term::Mu(Mu {
            prdcns: Prd,
            variable: id("ret"),
            ty: Ty::I64,
            statement: Rc::new(Statement::Cut(Cut::new(integer(0), invalid, Ty::I64))),
        });

        let mut original = program(Statement::Call(Call {
            name: id("worker"),
            args: Arguments {
                entries: vec![Argument::Producer(arg)],
            },
            ty: Ty::I64,
        }));

        original.defs.push(Def {
            name: id("worker"),
            context: context(vec![binding("x", Chirality::Prd, Ty::I64)]),
            body: exit(pvar("x", Ty::I64)),
        });

        assert_eq!(
            compile_program(original),
            Err(PatternError::ExpectedDataType { found: Ty::I64 }),
        );
    }
}
