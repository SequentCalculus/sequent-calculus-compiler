//! This module defines a pattern match of a data type in Fun.

use derivative::Derivative;
use miette::SourceSpan;
use printer::tokens::{CASE, DOT};
use printer::*;

use crate::syntax::*;
use crate::traits::*;
use crate::typing::inference::{TypeInference, TypeInferenceState};
use crate::typing::inference::{TypeVarMapping, World};
use crate::typing::*;

use std::{collections::HashSet, rc::Rc};

/// This struct defines a pattern match of a data type. It consists of the scrutinee on which to
/// match, a list of type arguments instantiating the type parameters of the data type, a list of
/// clauses, and after typechecking also of the inferred type.
///
/// Example:
/// ```text
/// l.case[i64] { Nil => 0, Cons(x, xs) => 1 + len(xs) }
/// ```
/// matches on list `l` with type argument `i64`, i.e., requires the list to be `List[i64]`. It
/// has clauses for the patterns `Nil` and `Cons(x, xs)`.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub struct Case {
    /// The source location
    #[derivative(PartialEq = "ignore")]
    pub span: SourceSpan,
    /// The term to be matched on
    pub scrutinee: Rc<Term>,
    /// The type arguments instantiating the type parameters of the type
    pub type_args: TypeArgs,
    /// The list of clauses
    pub clauses: Vec<Clause>,
    /// The (inferred) type of the term
    pub ty: Option<Ty>,
}

impl OptTyped for Case {
    fn get_type(&self) -> Option<Ty> {
        self.ty.clone()
    }
}

impl Print for Case {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        if matches!(*self.scrutinee, Term::Destructor(_)) {
            self.scrutinee
                .print(cfg, alloc)
                .append(alloc.line_())
                .append(DOT)
                .append(alloc.keyword(CASE))
                .append(self.type_args.print(cfg, alloc))
                .append(alloc.space())
                .append(print_clauses(&self.clauses, cfg, alloc))
                .nest(cfg.indent)
                .align()
        } else {
            self.scrutinee
                .print(cfg, alloc)
                .append(DOT)
                .append(alloc.keyword(CASE))
                .append(self.type_args.print(cfg, alloc))
                .append(alloc.space())
                .append(print_clauses(&self.clauses, cfg, alloc))
        }
    }
}

impl From<Case> for Term {
    fn from(value: Case) -> Self {
        Term::Case(value)
    }
}

impl TypeInference for Case {
    fn collect_constraints(
        &mut self,
        state: &mut TypeInferenceState,
        context: &TypingContext,
        expected_ty: Ty,
    ) -> Result<(), Error> {
        let Some(first_clause) = self.clauses.first() else {
            return Err(Error::EmptyMatch { span: self.span });
        };
        self.ty = Some(expected_ty.clone());

        // the data type matched on is the one declaring the constructor of the first clause
        let (data_name, type_params, declared_xtors) = state
            .symbol_table
            .data_type_of_ctor(&first_clause.xtor, self.span)?;

        // the type parameters of the data type are instantiated with the annotated type arguments
        // or with fresh type variables
        self.type_args.check(&mut state.symbol_table)?;
        let instantiation =
            type_params.instantiate(&self.type_args.args, self.span, &mut state.fresh_names)?;

        for clause in &mut self.clauses {
            // checking that that type of the clause is the same for all clauses
            let (clause_type, _, _) = state
                .symbol_table
                .data_type_of_ctor(&clause.xtor, self.span)?;
            if clause_type != data_name {
                return Err(Error::Mismatch {
                    span: self.span,
                    expected: data_name,
                    got: clause_type,
                });
            }

            let Some((own_type_params, ctor_params)) =
                state.symbol_table.ctor_templates.get(&clause.xtor).cloned()
            else {
                return Err(Error::Undefined {
                    span: Some(self.span),
                    name: clause.xtor.clone(),
                });
            };

            // the own type parameters of the constructor are bound by the clause
            let mut clause_instantiation = instantiation.clone();
            clause_instantiation.extend(clause.type_param_instantiation(&own_type_params)?);
            let ctor_params = ctor_params.subst_ty(&clause_instantiation);

            // every clause must have the same out type, the expected type of the whole case block
            clause.collect_constraints(
                &own_type_params,
                &ctor_params,
                context,
                state,
                expected_ty.clone(),
            )?;
        }

        check_and_order_clauses(
            &mut self.clauses,
            Polarity::Data,
            &declared_xtors,
            self.span,
        )?;

        let scrutinee_type = Ty::mk_instance(&data_name, &type_params, &instantiation, None);
        self.scrutinee
            .collect_constraints(state, context, scrutinee_type)
    }

    fn insert_inferred_types(
        &mut self,
        type_vars: &TypeVarMapping,
        symbol_table: &mut SymbolTable,
        world: &World,
    ) -> Result<(), Error> {
        for ty in &mut self.type_args.args {
            ty.insert_inferred(&Some(self.span), type_vars, symbol_table)?;
        }

        self.scrutinee
            .insert_inferred_types(type_vars, symbol_table, world)?;

        for clause in &mut self.clauses {
            let (own_type_params, _) = symbol_table.ctor_templates[&clause.xtor].clone();
            clause.insert_inferred_types(&own_type_params, type_vars, symbol_table, world)?;
        }

        Ty::insert_inferred_annotation(&mut self.ty, self.span, type_vars, symbol_table)
    }
}

impl UsedBinders for Case {
    fn used_binders(&self, used: &mut HashSet<Var>) {
        self.scrutinee.used_binders(used);
        self.clauses.used_binders(used);
    }
}

#[cfg(test)]
mod test {
    use printer::*;

    use crate::parser::fun;
    use crate::syntax::util::dummy_span;
    use crate::syntax::*;
    use crate::test_common::*;
    use crate::typing::inference::TypeInference;
    use crate::typing::inference::TypeInferenceState;
    use crate::typing::inference::VariationalConstraint;
    use crate::typing::*;

    use std::rc::Rc;

    #[test]
    fn inference_case_list_no_annotation() {
        let mut ctx_case_names = NameContext::default();
        ctx_case_names.bindings.push("x".to_string());
        ctx_case_names.bindings.push("xs".to_string());

        let mut ctx = TypingContext::default();
        ctx.add_var("x", Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])));
        let symbol_table = symbol_table_list_template();
        let mut term = Case {
            span: dummy_span(),
            clauses: vec![
                Clause {
                    span: dummy_span(),
                    pol: Polarity::Data,
                    xtor: "Nil".to_owned(),
                    type_params: TypeContext::default(),
                    context_names: NameContext::default(),
                    context: TypingContext::default(),
                    body: Lit::mk(1).into(),
                },
                Clause {
                    span: dummy_span(),
                    pol: Polarity::Data,
                    xtor: "Cons".to_owned(),
                    type_params: TypeContext::default(),
                    context_names: ctx_case_names.clone(),
                    context: TypingContext::default(),
                    body: XVar::mk("x").into(),
                },
            ],
            scrutinee: Rc::new(XVar::mk("x").into()),
            type_args: TypeArgs::mk(vec![]),
            ty: None,
        };

        let mut state = TypeInferenceState {
            symbol_table,
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        term.collect_constraints(&mut state, &ctx, Ty::mk_ty_var("x"))
            .unwrap();

        let expected = vec![
            // Nil
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_i64()),
            // Cons
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_ty_var("0")),
            // scrutinee
            VariationalConstraint::equal(
                Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_ty_var("0")])),
                Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])),
            ),
        ];

        let TypeInferenceState {
            constraints: result,
            ..
        } = state;

        assert_eq!(result, expected);
        assert_eq!(term.ty, Some(Ty::mk_ty_var("x")));
    }

    #[test]
    fn inference_case_list_with_annotation() {
        let mut ctx_case_names = NameContext::default();
        ctx_case_names.bindings.push("x".to_string());
        ctx_case_names.bindings.push("xs".to_string());

        let mut ctx = TypingContext::default();
        ctx.add_var("x", Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])));
        let symbol_table = symbol_table_list_template();
        let mut term = Case {
            span: dummy_span(),
            clauses: vec![
                Clause {
                    span: dummy_span(),
                    pol: Polarity::Data,
                    xtor: "Nil".to_owned(),
                    type_params: TypeContext::default(),
                    context_names: NameContext::default(),
                    context: TypingContext::default(),
                    body: Lit::mk(1).into(),
                },
                Clause {
                    span: dummy_span(),
                    pol: Polarity::Data,
                    xtor: "Cons".to_owned(),
                    type_params: TypeContext::default(),
                    context_names: ctx_case_names.clone(),
                    context: TypingContext::default(),
                    body: XVar::mk("x").into(),
                },
            ],
            scrutinee: Rc::new(XVar::mk("x").into()),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            ty: None,
        };

        let mut state = TypeInferenceState {
            symbol_table,
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        term.collect_constraints(&mut state, &ctx, Ty::mk_ty_var("x"))
            .unwrap();

        let expected = vec![
            // Nil
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_i64()),
            // Cons
            VariationalConstraint::equal(Ty::mk_ty_var("x"), Ty::mk_i64()),
            // scrutinee,
            VariationalConstraint::equal(
                Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])),
                Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])),
            ),
        ];

        let TypeInferenceState {
            constraints: result,
            ..
        } = state;

        assert_eq!(result, expected);
        assert_eq!(term.ty, Some(Ty::mk_ty_var("x")));
    }

    #[test]
    fn inference_not_all_cases() {
        let mut ctx_case_names = NameContext::default();
        ctx_case_names.bindings.push("x".to_string());
        ctx_case_names.bindings.push("xs".to_string());
        let mut ctx = TypingContext::default();
        ctx.add_var("x", Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])));
        let symbol_table = symbol_table_list_template();
        let mut term = Case {
            span: dummy_span(),
            clauses: vec![Clause {
                span: dummy_span(),
                pol: Polarity::Data,
                xtor: "Cons".to_owned(),
                type_params: TypeContext::default(),
                context_names: ctx_case_names.clone(),
                context: TypingContext::default(),
                body: XVar::mk("x").into(),
            }],
            scrutinee: Rc::new(XVar::mk("x").into()),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            ty: None,
        };

        let mut state = TypeInferenceState {
            symbol_table,
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        let result = term.collect_constraints(&mut state, &ctx, Ty::mk_ty_var("x"));
        assert!(
            result.is_err_and(
                |e| matches!(e, Error::MissingCtorInCase { ctor, .. } if ctor == "Nil")
            )
        );
    }

    #[test]
    fn inference_wrong_case() {
        let mut ctx_names = NameContext::default();
        ctx_names.bindings.push("x".to_string());
        ctx_names.bindings.push("y".to_string());
        let symbol_table = symbol_table_list_template();

        let mut state = TypeInferenceState {
            symbol_table,
            fresh_names: Default::default(),
            constraints: Default::default(),
            choices: Default::default(),
        };

        let result = Case {
            span: dummy_span(),
            clauses: vec![Clause {
                span: dummy_span(),
                pol: Polarity::Data,
                xtor: "Tup".to_owned(),
                type_params: TypeContext::default(),
                context_names: ctx_names,
                context: TypingContext::default(),
                body: XVar::mk("x").into(),
            }],
            scrutinee: Rc::new(Lit::mk(1).into()),
            type_args: TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]),
            ty: None,
        }
        .collect_constraints(&mut state, &TypingContext::default(), Ty::mk_ty_var("x"));

        assert!(result.is_err())
    }

    fn example_empty() -> Case {
        Case {
            span: dummy_span(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            type_args: TypeArgs::default(),
            clauses: vec![],
            ty: None,
        }
    }

    fn example_tup() -> Case {
        let mut ctx_names = NameContext::default();
        ctx_names.bindings.push("x".to_string());
        ctx_names.bindings.push("y".to_string());
        Case {
            span: dummy_span(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            type_args: TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]),
            clauses: vec![Clause {
                span: dummy_span(),
                pol: Polarity::Data,
                xtor: "Tup".to_owned(),
                type_params: TypeContext::default(),
                context_names: ctx_names,
                context: TypingContext::default(),
                body: Term::Lit(Lit::mk(2)),
            }],
            ty: None,
        }
    }

    #[test]
    fn display_empty() {
        assert_eq!(
            example_empty().print_to_string(Default::default()),
            "x.case { }"
        )
    }

    #[test]
    fn parse_empty() {
        let parser = fun::TermParser::new();
        assert_eq!(parser.parse("x.case { }"), Ok(example_empty().into()));
    }

    #[test]
    fn display_tup() {
        assert_eq!(
            example_tup().print_to_string(Default::default()),
            "x.case[i64, i64] { Tup(x, y) => 2 }"
        )
    }

    #[test]
    fn parse_tup() {
        let parser = fun::TermParser::new();
        assert_eq!(
            parser.parse("x.case[i64,i64] { Tup(x,y) => 2 }"),
            Ok(example_tup().into())
        );
    }

    const EX: &str = "data Ex { Pack[B+](x: B, y: B) }";

    /// This function infers the types of a match with the declarations `EX`, in a context where
    /// `e` is an `Ex`.
    fn infer_case(term: &str) -> Result<Case, Error> {
        let mut ctx = TypingContext::default();
        ctx.add_var("e", Ty::mk_decl("Ex", TypeArgs::default()));
        match test_util::infer_term_with_declarations(EX, term, &ctx)? {
            Term::Case(case) => Ok(case),
            term => panic!("expected a match, got {term:?}"),
        }
    }

    #[test]
    fn inference_existential_clause() {
        let case = infer_case("e.case { Pack[C](x, y) => 0 }").unwrap();
        let rigid = Ty::mk_decl("C", TypeArgs::default());
        let clause_types: Vec<Ty> = case.clauses[0]
            .context
            .bindings
            .iter()
            .map(|binding| binding.ty.clone())
            .collect();
        assert_eq!(clause_types, vec![rigid.clone(), rigid]);
    }

    #[test]
    fn inference_existential_clause_is_rigid() {
        let result = infer_case("e.case { Pack[C](x, y) => x + 1 }");
        assert!(matches!(result, Err(Error::ConflictingTypes { .. })));
    }

    #[test]
    fn inference_existential_clause_wrong_arity() {
        let result = infer_case("e.case { Pack(x, y) => 0 }");
        assert!(matches!(
            result,
            Err(Error::WrongNumberOfTypeArguments { .. })
        ));
    }

    #[test]
    fn inference_escaping_existential() {
        let result = infer_case("e.case { Pack[C](x, y) => x }");
        assert!(matches!(
            result,
            Err(Error::EscapingTypeParameter { name, .. }) if name == "C"
        ));
    }

    #[test]
    fn inference_existential_clause_cannot_shadow_type_param() {
        let result = fun::ProgParser::new()
            .parse(&format!(
                "{EX}\ndef f[C+](e: Ex): i64 {{ e.case {{ Pack[C](x, y) => 0 }} }}"
            ))
            .unwrap()
            .check();
        assert!(matches!(result, Err(Error::DefinedMultipleTimes { .. })));
    }
}
