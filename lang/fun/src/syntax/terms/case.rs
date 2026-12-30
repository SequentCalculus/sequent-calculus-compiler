//! This module defines a pattern match of a data type in Fun.

use derivative::Derivative;
use miette::SourceSpan;
use printer::tokens::{CASE, DOT};
use printer::*;

use crate::syntax::patterns::Pattern;
use crate::syntax::*;
use crate::traits::*;
use crate::typing::coverage::check_case_coverage;
use crate::typing::patterns::check_pattern;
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
    /// Clauses in source order, each headed by a potentially nested pattern.
    pub clauses: Vec<Clause<Pattern>>,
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

/// Returns the first outer constructor name in source order.
///
/// Variable and Wildcard heads are skipped.
fn first_constructor_name(clauses: &[Clause<Pattern>]) -> Option<&Name> {
    clauses.iter().find_map(|clause| match &clause.head {
        Pattern::XVar(_) | Pattern::Wildcard { .. } => None,
        Pattern::Constructor { name, .. } => Some(name),
    })
}

/// Determines a scrutinee type candidate from available type information.
///
/// Uses variable contexts, declared signatures and existing annotations.
/// Constructor instatiation uses the surrounding case's type arguments.
/// Required monomorphic instances may be added to the symbol table.
///
/// Reports CannotInferScrutineeType when the available information is insufficient.
/// The caller must subsequently check the complete expression against this type.
fn infer_scrutinee_type(
    scrutinee: &Term,
    context: &TypingContext,
    type_args_hint: &TypeArgs,
    span: SourceSpan,
    symbol_table: &mut SymbolTable,
) -> Result<Ty, Error> {
    match scrutinee {
        Term::XVar(xvar) => context.lookup_var(&xvar.var, &xvar.span),
        Term::Call(call) => match symbol_table.defs.get(&call.name) {
            Some((_, return_ty)) => Ok(return_ty.clone()),
            None => Err(Error::Undefined {
                span: Some(call.span),
                name: call.name.clone(),
            }),
        },
        Term::Destructor(destructor) => {
            let key = destructor.id.clone() + &destructor.type_args.print_to_string(None);
            // Ensure the receiver's codata instance exists before reading the return type.
            match symbol_table.lookup_ty_for_dtor(&destructor.span, &key) {
                Ok(ty) => ty,
                Err(_) => {
                    // Instantiate the codata template using the destructor call's own type arguments.
                    symbol_table
                        .lookup_ty_template_for_dtor(&destructor.id, &destructor.type_args)?
                }
            };

            // The destructor's result type is the type of the complete scutinee expression.
            match symbol_table.dtors.get(&key) {
                Some((_, return_ty)) => Ok(return_ty.clone()),
                None => Err(Error::Undefined {
                    span: Some(destructor.span),
                    name: destructor.id.clone(),
                }),
            }
        }
        Term::Constructor(constructor) => {
            // Constructor terms use the surrounding case's type arguments as an isntatiation hint.
            let key = constructor.id.clone() + &type_args_hint.print_to_string(None);
            match symbol_table.lookup_ty_for_ctor(&constructor.span, &key) {
                Ok((ty, _)) => Ok(ty),
                Err(_) => {
                    // Create the missing data instance form its declaration template.
                    let (ty, _) = symbol_table
                        .lookup_ty_template_for_ctor(&constructor.id, type_args_hint)?;
                    Ok(ty)
                }
            }
        }
        Term::Paren(paren) => infer_scrutinee_type(
            paren.inner.as_ref(),
            context,
            type_args_hint,
            span,
            symbol_table,
        ),
        Term::Lit(_) | Term::Op(_) => Ok(Ty::mk_i64()),
        Term::Let(l) => {
            l.var_ty.check(&Some(l.span), symbol_table)?;

            // The binding is in scope when determining the result type of the in-term.
            let mut let_context = context.clone();
            let_context.add_var(&l.variable, l.var_ty.clone());

            infer_scrutinee_type(
                l.in_term.as_ref(),
                &let_context,
                type_args_hint,
                span,
                symbol_table,
            )
        }
        // The exit code is i64, but the exit expression has no unique type.
        Term::Exit(exit) => match &exit.ty {
            Some(ty) => Ok(ty.clone()),
            None => Err(Error::CannotInferScrutineeType {
                span: Some(exit.span),
            }),
        },
        Term::IfC(ifc) => {
            if let Some(ty) = &ifc.ty {
                Ok(ty.clone())
            } else {
                // Use a branch's type as a candidate - full checking will validate both branches.
                match infer_scrutinee_type(
                    ifc.thenc.as_ref(),
                    context,
                    type_args_hint,
                    span,
                    symbol_table,
                ) {
                    Ok(ty) => Ok(ty),
                    // Try the else-branch only when the then-branch lacks sufficient type information.
                    Err(Error::CannotInferScrutineeType { .. }) => infer_scrutinee_type(
                        ifc.elsec.as_ref(),
                        context,
                        type_args_hint,
                        span,
                        symbol_table,
                    ),
                    Err(error) => Err(error),
                }
            }
        }
        // Printing preserves the result type of the following expression.
        Term::PrintI64(print) => infer_scrutinee_type(
            print.next.as_ref(),
            context,
            type_args_hint,
            span,
            symbol_table,
        ),
        // Remaining expression forms require an existing result type annotation.
        _ => match scrutinee.get_type() {
            Some(ty) => Ok(ty),
            None => Err(Error::CannotInferScrutineeType { span: Some(span) }),
        },
    }
}

/// Checks a pattern match against its expected result type and checks exhaustiveness.
///
/// Determines the scrutinee type and requires a declared data type.
/// Checks clause heads in source order and checks each body against
/// the same expected result type in its extended context.
impl Check for Case {
    fn check(
        mut self,
        symbol_table: &mut SymbolTable,
        context: &TypingContext,
        expected: &Ty,
    ) -> Result<Self, Error> {
        if self.clauses.is_empty() {
            return Err(Error::EmptyMatch { span: self.span });
        }

        // Determine the scrutinee type from an outer constructor, when available.
        let scrutinee_ty = match first_constructor_name(&self.clauses) {
            Some(name) => {
                // the name of the constructor in the symbol table for the instantiated data type
                let sig_key = name.clone() + &self.type_args.print_to_string(None);
                match symbol_table.lookup_ty_for_ctor(&self.span, &sig_key) {
                    Ok((ty, _)) => ty,
                    Err(_) => {
                        // if there is no instance yet, we create one from the template
                        let (ty, _) =
                            symbol_table.lookup_ty_template_for_ctor(name, &self.type_args)?;
                        ty
                    }
                }
            }
            None => infer_scrutinee_type(
                &self.scrutinee,
                context,
                &self.type_args,
                self.span,
                symbol_table,
            )?,
        };

        // Require a declared data type regardless of how the scrutinee type was determined.
        scrutinee_ty.check(&Some(self.span), symbol_table)?;
        match &scrutinee_ty {
            Ty::Decl {
                name, type_args, ..
            } => {
                let key = name.clone() + &type_args.print_to_string(None);
                match symbol_table.types.get(&key) {
                    Some((Polarity::Data, _, _)) => {}
                    Some((Polarity::Codata, _, _)) => {
                        return Err(Error::Mismatch {
                            span: self.span,
                            expected: "data type for case expression".to_string(),
                            got: scrutinee_ty.print_to_string(None),
                        });
                    }
                    None => {
                        return Err(Error::Undefined {
                            span: Some(self.span),
                            name: key,
                        });
                    }
                }

                // A non-empty list supplies explicit constraints on the scrutinee's type arguments.
                if !self.type_args.args.is_empty() {
                    // Check arity before zipping so no type arguments are silently ignored.
                    if type_args.args.len() != self.type_args.args.len() {
                        return Err(Error::WrongNumberOfTypeArguments {
                            span: self.type_args.span,
                            expected: type_args.args.len(),
                            got: self.type_args.args.len(),
                        });
                    }

                    // Compare each supplied argument with the scrutinee's corresponding type argument.
                    for (expected_ty, ty) in type_args.args.iter().zip(self.type_args.args.iter()) {
                        check_equality(&self.span, symbol_table, expected_ty, ty)?;
                    }
                }
            }
            Ty::I64 { .. } => {
                return Err(Error::Mismatch {
                    span: self.span,
                    expected: "data type for case expression".to_string(),
                    got: scrutinee_ty.print_to_string(None),
                });
            }
        }

        // We check the scrutinee `e` in `e.case {...}` against this type.
        self.scrutinee = self.scrutinee.check(symbol_table, context, &scrutinee_ty)?;

        // Preserve source order because clause selection follows first-match priority.
        let mut new_clauses = vec![];
        for mut clause in self.clauses {
            // Check the head against the producer scrutinee and collect its introduced bindings.
            let (annotated_head, delta) =
                check_pattern(clause.head, Chirality::Prd, &scrutinee_ty, symbol_table)?;

            // Extend the outer context separately for each clause body.
            let mut clause_context = context.clone();
            clause_context.bindings.extend(delta.bindings.clone());

            // Every clause body must produce the expected result type of the whole case.
            let checked_body = clause.body.check(symbol_table, &clause_context, expected)?;

            clause.head = annotated_head;
            // Store only the head's introduced bindings in the clause.
            clause.context = delta;
            clause.body = checked_body;

            new_clauses.push(clause);
        }

        self.clauses = new_clauses;

        // Reject non-exhaustive matches after checking all clause heads and bodies.
        let coverage_report = check_case_coverage(&self.clauses, &scrutinee_ty, symbol_table)?;
        if let Some(witness) = &coverage_report.missing {
            return Err(Error::NonExhaustiveMatch {
                span: self.span,
                witness: witness.print_to_string(None),
            });
        }

        // Collect warnings for clauses made unreachable by preceding clauses.
        for idx in coverage_report.redundant {
            let clause_span = self.clauses[idx].span;
            let redundant_warning = Warning::RedundantClause { span: clause_span };

            symbol_table.warnings.push(redundant_warning);
        }

        // Record the case's result type, which may differ from the scrutinee type.
        self.ty = Some(expected.clone());
        Ok(self)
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
    use super::*;
    use crate::parser::fun;
    use crate::syntax::util::dummy_span;
    use crate::test_common::*;

    fn list_i64() -> Ty {
        Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()]))
    }

    #[test]
    fn check_case_list() {
        let mut outer = TypingContext::default();
        outer.add_var("x", list_i64());

        let mut binders = TypingContext::default();
        binders.add_var("x", Ty::mk_i64());
        binders.add_var("xs", list_i64());

        let result = Case {
            span: dummy_span(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            clauses: vec![
                Clause {
                    span: dummy_span(),
                    head: constructor_pattern("Nil", vec![], None),
                    context: TypingContext::default(),
                    body: Lit::mk(1).into(),
                },
                Clause {
                    span: dummy_span(),
                    head: constructor_pattern(
                        "Cons",
                        vec![
                            pattern_binder("x", None, None),
                            pattern_binder("xs", None, None),
                        ],
                        None,
                    ),
                    context: TypingContext::default(),
                    body: XVar::mk("x").into(),
                },
            ],
            ty: None,
        }
        .check(&mut symbol_table_list_template(), &outer, &Ty::mk_i64())
        .unwrap();

        let expected = Case {
            span: dummy_span(),
            scrutinee: Rc::new(
                XVar {
                    span: dummy_span(),
                    var: "x".to_owned(),
                    ty: Some(list_i64()),
                    chi: Some(Prd),
                }
                .into(),
            ),
            type_args: TypeArgs::mk(vec![Ty::mk_i64()]),
            clauses: vec![
                Clause {
                    span: dummy_span(),
                    head: constructor_pattern("Nil", vec![], Some(list_i64())),
                    context: TypingContext::default(),
                    body: Lit::mk(1).into(),
                },
                Clause {
                    span: dummy_span(),
                    head: constructor_pattern(
                        "Cons",
                        vec![
                            pattern_binder("x", Some(Prd), Some(Ty::mk_i64())),
                            pattern_binder("xs", Some(Prd), Some(list_i64())),
                        ],
                        Some(list_i64()),
                    ),
                    context: binders,
                    body: XVar {
                        span: dummy_span(),
                        var: "x".to_owned(),
                        ty: Some(Ty::mk_i64()),
                        chi: Some(Prd),
                    }
                    .into(),
                },
            ],
            ty: Some(Ty::mk_i64()),
        };

        assert_eq!(result, expected);
    }

    #[test]
    fn check_case_fail() {
        let result = example_tup().check(
            &mut symbol_table_list_template(),
            &TypingContext::default(),
            &Ty::mk_i64(),
        );

        assert!(matches!(
            result,
            Err(Error::UndefinedWrongTypeArguments { .. })
        ));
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
        Case {
            span: dummy_span(),
            scrutinee: Rc::new(XVar::mk("x").into()),
            type_args: TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]),
            clauses: vec![Clause {
                span: dummy_span(),
                head: constructor_pattern(
                    "Tup",
                    vec![
                        pattern_binder("x", None, None),
                        pattern_binder("y", None, None),
                    ],
                    None,
                ),
                context: TypingContext::default(),
                body: Lit::mk(2).into(),
            }],
            ty: None,
        }
    }

    #[test]
    fn display_empty() {
        assert_eq!(
            example_empty().print_to_string(Default::default()),
            "x.case { }"
        );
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
        );
    }

    #[test]
    fn parse_tup() {
        let parser = fun::TermParser::new();
        assert_eq!(
            parser.parse("x.case[i64,i64] { Tup(x,y) => 2 }"),
            Ok(example_tup().into())
        );
    }
}
