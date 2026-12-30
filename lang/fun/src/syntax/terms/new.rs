//! This module defines a copattern match of a codata type in Fun.

use derivative::Derivative;
use miette::SourceSpan;
use printer::tokens::NEW;
use printer::*;

use crate::syntax::copatterns::Copattern;
use crate::syntax::*;
use crate::traits::*;
use crate::typing::copatterns;
use crate::typing::coverage::check_new_coverage;
use crate::typing::*;

use std::collections::HashSet;

/// This struct defines a copattern match of a codata type. It consists of a list of clauses, and
/// after typechecking also of the inferred type.
///
/// Example:
/// ```text
/// new { Head => 1, Tail => const1() }
/// ```
/// constructs a stream with head `1` and tail `const1()`.
#[derive(Derivative, Debug, Clone)]
#[derivative(PartialEq, Eq)]
pub struct New {
    /// The source location
    #[derivative(PartialEq = "ignore")]
    pub span: SourceSpan,
    /// Clauses in source order, each headed by an observation path or wildcard.
    pub clauses: Vec<Clause<Copattern>>,
    /// The (inferred) type of the term
    pub ty: Option<Ty>,
}

impl OptTyped for New {
    fn get_type(&self) -> Option<Ty> {
        self.ty.clone()
    }
}

impl Print for New {
    fn print<'a>(&'a self, cfg: &PrintCfg, alloc: &'a Alloc<'a>) -> Builder<'a> {
        alloc
            .keyword(NEW)
            .append(alloc.space())
            .append(print_clauses(&self.clauses, cfg, alloc))
    }
}

impl From<New> for Term {
    fn from(value: New) -> Self {
        Term::New(value)
    }
}

/// Checks a comatch against its expected codata type and checks exhaustiveness.
///
/// Checks clause heads in source order and extends the outer context
/// with each head's bindings when checking its body.
/// Each body's expected type is determined by the final observation -
/// or, in case of a wildcard, by the source codata type.
impl Check for New {
    fn check(
        mut self,
        symbol_table: &mut SymbolTable,
        context: &TypingContext,
        expected: &Ty,
    ) -> Result<Self, Error> {
        // Validate the expected type and create its monomorphic instance if needed.
        expected.check(&Some(self.span), symbol_table)?;

        let (name, type_args) = match expected {
            Ty::I64 { .. } => {
                return Err(Error::ExpectedI64ForNew { span: self.span });
            }
            Ty::Decl {
                name, type_args, ..
            } => (name, type_args),
        };

        // Look up the instantiated type and require a codata declaration.
        let type_name = name.clone() + &type_args.print_to_string(None);
        match symbol_table.types.get(&type_name) {
            Some((Polarity::Codata, _, _)) => {}
            Some((Polarity::Data, _, _)) => {
                return Err(Error::ExpectedDataForNew {
                    span: self.span,
                    data: type_name,
                });
            }
            None => {
                return Err(Error::Undefined {
                    span: Some(self.span),
                    name: type_name,
                });
            }
        };

        // Preserve source order because clause selection follows first-match priority.
        let mut new_clauses = vec![];
        for mut clause in self.clauses {
            // The head determines its bindings and the expected type of this clause's body.
            let (annotated_head, delta, body_ty) =
                copatterns::check_copattern(clause.head, expected, symbol_table)?;

            // Give this body access to outer bindings and all bindings introduced by its head.
            let mut clause_context = context.clone();
            clause_context.bindings.extend(delta.bindings.clone());

            clause.body = clause.body.check(symbol_table, &clause_context, &body_ty)?;
            // Store only the head's introduced bindings in the clause.
            clause.context = delta;
            clause.head = annotated_head;

            new_clauses.push(clause);
        }

        self.clauses = new_clauses;

        // Reject non-exhaustive comatches after checking all clause heads and bodies.
        let coverage_report = check_new_coverage(&self.clauses, expected, symbol_table)?;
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

        // The comatch has the input codata type shared by all clause heads.
        self.ty = Some(expected.clone());
        Ok(self)
    }
}

impl UsedBinders for New {
    fn used_binders(&self, used: &mut HashSet<Var>) {
        self.clauses.used_binders(used);
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::parser::fun;
    use crate::syntax::util::dummy_span;
    use crate::test_common::*;

    fn lpair_i64() -> Ty {
        Ty::mk_decl("LPair", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]))
    }

    fn fun_i64() -> Ty {
        Ty::mk_decl("Fun", TypeArgs::mk(vec![Ty::mk_i64(), Ty::mk_i64()]))
    }

    #[test]
    fn check_lpair() {
        let result = New {
            span: dummy_span(),
            clauses: vec![
                Clause {
                    span: dummy_span(),
                    head: destructor_pattern("fst", vec![], None),
                    context: TypingContext::default(),
                    body: Lit::mk(1).into(),
                },
                Clause {
                    span: dummy_span(),
                    head: destructor_pattern("snd", vec![], None),
                    context: TypingContext::default(),
                    body: Lit::mk(2).into(),
                },
            ],
            ty: None,
        }
        .check(
            &mut symbol_table_lpair(),
            &TypingContext::default(),
            &lpair_i64(),
        )
        .unwrap();

        let expected = New {
            span: dummy_span(),
            clauses: vec![
                Clause {
                    span: dummy_span(),
                    head: destructor_pattern("fst", vec![], Some(lpair_i64())),
                    context: TypingContext::default(),
                    body: Lit::mk(1).into(),
                },
                Clause {
                    span: dummy_span(),
                    head: destructor_pattern("snd", vec![], Some(lpair_i64())),
                    context: TypingContext::default(),
                    body: Lit::mk(2).into(),
                },
            ],
            ty: Some(lpair_i64()),
        };

        assert_eq!(result, expected);
    }

    #[test]
    fn check_fun() {
        let mut binders = TypingContext::default();
        binders.add_var("x", Ty::mk_i64());
        binders.add_covar("a", Ty::mk_i64());

        let result = New {
            span: dummy_span(),
            clauses: vec![Clause {
                span: dummy_span(),
                head: destructor_pattern(
                    "apply",
                    vec![
                        pattern_binder("x", None, None),
                        pattern_binder("a", None, None),
                    ],
                    None,
                ),
                context: TypingContext::default(),
                body: XVar::mk("x").into(),
            }],
            ty: None,
        }
        .check(
            &mut symbol_table_fun(),
            &TypingContext::default(),
            &fun_i64(),
        )
        .unwrap();

        let expected = New {
            span: dummy_span(),
            clauses: vec![Clause {
                span: dummy_span(),
                head: destructor_pattern(
                    "apply",
                    vec![
                        pattern_binder("x", Some(Prd), Some(Ty::mk_i64())),
                        pattern_binder("a", Some(Cns), Some(Ty::mk_i64())),
                    ],
                    Some(fun_i64()),
                ),
                context: binders,
                body: XVar {
                    span: dummy_span(),
                    var: "x".to_owned(),
                    ty: Some(Ty::mk_i64()),
                    chi: Some(Prd),
                }
                .into(),
            }],
            ty: Some(fun_i64()),
        };

        assert_eq!(result, expected);
    }

    #[test]
    fn check_new_fail() {
        let result = New {
            span: dummy_span(),
            clauses: vec![Clause {
                span: dummy_span(),
                head: destructor_pattern("apply", vec![], None),
                context: TypingContext::default(),
                body: Lit::mk(1).into(),
            }],
            ty: None,
        }
        .check(
            &mut symbol_table_list_template(),
            &TypingContext::default(),
            &Ty::mk_decl("List", TypeArgs::mk(vec![Ty::mk_i64()])),
        );

        assert!(matches!(result, Err(Error::ExpectedDataForNew { .. })));
    }

    fn example_empty() -> New {
        New {
            span: dummy_span(),
            clauses: vec![],
            ty: None,
        }
    }

    fn example_stream() -> New {
        New {
            span: dummy_span(),
            clauses: vec![
                Clause {
                    span: dummy_span(),
                    head: destructor_pattern("head", vec![], None),
                    context: TypingContext::default(),
                    body: Lit::mk(2).into(),
                },
                Clause {
                    span: dummy_span(),
                    head: destructor_pattern("tail", vec![], None),
                    context: TypingContext::default(),
                    body: Lit::mk(4).into(),
                },
            ],
            ty: None,
        }
    }

    #[test]
    fn display_empty() {
        assert_eq!(
            example_empty().print_to_string(Default::default()),
            "new { }"
        );
    }

    #[test]
    fn parse_empty() {
        let parser = fun::TermParser::new();
        assert_eq!(parser.parse("new { }"), Ok(example_empty().into()));
    }

    #[test]
    fn display_stream() {
        assert_eq!(
            example_stream().print_to_string(Default::default()),
            "new {\n    head => 2,\n    tail => 4\n}"
        );
    }

    #[test]
    fn parse_stream() {
        let parser = fun::TermParser::new();
        assert_eq!(
            parser.parse("new { head => 2, tail => 4 }"),
            Ok(example_stream().into())
        );
    }
}
