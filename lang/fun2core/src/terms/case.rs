//! This module defines the translation of a pattern match.

use crate::{
    compile::{Compile, CompileState, share},
    terms::clause::compile_clause,
    types::compile_ty,
};
use core_lang::pattern_typing::PatternSignature;
use core_lang::syntax::terms::Cns;
use fun::traits::OptTyped;

use std::rc::Rc;

impl Compile for fun::syntax::terms::Case {
    /// This implementation translates a checked
    /// [Fun case expression](fun::syntax::terms::Case) using a
    /// [nested Core case consumer](core_lang::syntax::terms::NestedXCase).
    ///
    /// ```text
    /// 〚t.case { pi_i => p_i }〛_c
    ///   = 〚t〛_{case^N { P[pi_i] => 〚p_i〛_c' }}
    /// ```
    ///
    /// Here P denotes pattern translation, and c' is the supplied consumer
    /// after optional continuation sharing.
    /// Clause order and nested pattern structure are preserved.
    /// Flattening is performed by a later Core pass.
    ///
    /// # Panics
    ///
    /// Panics if required type annotations or signatures are missing,
    /// or checked translation invariants are violated.
    fn compile_with_cont(
        self,
        cont: core_lang::syntax::terms::Term<Cns>,
        state: &mut CompileState,
    ) -> core_lang::syntax::Statement {
        // if there is more than one clause and the consumer is a not a leaf, we share it by
        // lifting it to the top level to avoid exponential blowup
        let cont = if self.clauses.len() <= 1
            || matches!(
                cont,
                core_lang::syntax::Term::XVar(_)
            )
            // check if consumer is μ~x.exit p with p a leaf
            || matches!(&cont, core_lang::syntax::Term::Mu(core_lang::syntax::terms::Mu { statement, .. })
                if (matches!(&**statement, core_lang::syntax::Statement::Exit(core_lang::syntax::statements::Exit { arg, .. })
                    if matches!(**arg, core_lang::syntax::Term::XVar(_)) || matches!(**arg, core_lang::syntax::Term::Literal(_))))
            ) {
            cont
        } else {
            share(cont, state)
        };

        // Use the translated declarations to resolve constructor argument positions.
        let signature = PatternSignature {
            data_types: state.data_types,
            codata_types: state.codata_types,
        };

        // Build a nested case consumer while preserving source clause order.
        let new_cont = core_lang::syntax::terms::NestedXCase {
            prdcns: Cns,
            clauses: self
                .clauses
                .into_iter()
                .map(|clause| compile_clause(clause, cont.clone(), state, &signature))
                .collect(),
            // The case consumes the scrutinee's type.
            ty: compile_ty(
                &self
                    .scrutinee
                    .get_type()
                    .expect("Types should be annotated before translation"),
            ),
        }
        .into();

        // Evaluate the scrutinee with the nested case as its consumer.
        Rc::unwrap_or_clone(self.scrutinee).compile_with_cont(new_cont, state)
    }
}

#[cfg(test)]
mod compile_tests {
    use crate::{
        compile::{Compile, CompileState},
        test_fixtures::list_i64,
    };
    use core_lang::syntax::{
        AnyPattern, Cns, NestedClause, NestedXCase, Pattern, Prd, Term, Ty, XVar, Xtor,
    };
    use core_macros::{covar, ctor, cut, id, lit, mu, var};
    use fun::{
        parse_term,
        syntax::{Ty as FunTy, context::TypingContext},
        test_common::symbol_table_list,
        typing::check::Check,
    };
    use std::{
        collections::{HashSet, VecDeque},
        rc::Rc,
    };

    #[test]
    fn compile_list() {
        let term = parse_term!("(Cons(1,Nil)).case[i64] { Nil => 0, Cons(x,xs) => x }");
        let term_typed = term
            .check(
                &mut symbol_table_list(),
                &TypingContext::default(),
                &FunTy::mk_i64(),
            )
            .unwrap();

        let declarations = [list_i64()];
        let mut state = CompileState {
            used_vars: HashSet::from(["x".to_string(), "xs".to_string()]),
            data_types: &declarations,
            codata_types: &[],
            used_labels: &mut HashSet::default(),
            current_label: "",
            lifted_statements: &mut VecDeque::default(),
        };
        let result = term_typed.compile(&mut state, Ty::I64);
        let list_ty = Ty::Decl(id!("List[i64]"));

        let expected_case: Term<Cns> = NestedXCase {
            prdcns: Cns,
            clauses: vec![
                NestedClause {
                    pattern: AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id!("Nil"),
                        args: vec![],
                        ty: list_ty.clone(),
                    })),
                    body: Rc::new(cut!(lit!(0), covar!(id!("a0"))).into()),
                },
                NestedClause {
                    pattern: AnyPattern::Producer(Pattern::Xtor(Xtor {
                        prdcns: Prd,
                        name: id!("Cons"),
                        args: vec![
                            AnyPattern::Producer(Pattern::XVar(XVar::var(id!("x"), Ty::I64))),
                            AnyPattern::Producer(Pattern::XVar(XVar::var(
                                id!("xs"),
                                list_ty.clone(),
                            ))),
                        ],
                        ty: list_ty.clone(),
                    })),
                    body: Rc::new(cut!(var!(id!("x")), covar!(id!("a0"))).into()),
                },
            ],
            ty: list_ty.clone(),
        }
        .into();

        let expected: Term<Prd> = mu!(
            id!("a0"),
            cut!(
                ctor!(
                    id!("Cons"),
                    [lit!(1), ctor!(id!("Nil"), [], list_ty.clone())],
                    list_ty.clone()
                ),
                expected_case,
                list_ty
            )
        )
        .into();

        assert_eq!(result, expected);
    }
}
