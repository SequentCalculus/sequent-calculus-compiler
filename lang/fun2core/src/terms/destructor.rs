//! This module defines the translation of a destructor.

use crate::{
    arguments::compile_subst,
    compile::{Compile, CompileState, bind_many},
    types::compile_ty,
};
use core_lang::syntax::{names::Identifier, terms::Cns};
use fun::traits::OptTyped;

impl Compile for fun::syntax::terms::Destructor {
    /// This implementation of [Compile::compile_with_cont] proceeds as follows.
    /// ```text
    /// 〚t.D(t_1, ...) 〛_{c} = bind_many_v(〚t_1, ...〛)[λas.〚t〛_{D(as, c)}]
    /// ```
    ///
    /// # Panics
    ///
    /// A panic is caused if the types are not annotated in the program.
    fn compile_with_cont(
        self,
        cont: core_lang::syntax::terms::Term<Cns>,
        state: &mut CompileState,
    ) -> core_lang::syntax::Statement {
        bind_many(
            // 〚t_1, ...〛
            compile_subst(self.args, state).into(),
            Box::new(|mut bindings, state| {
                bindings.push_back(cont.into());
                // new continuation: D(as, c)
                let new_cont = core_lang::syntax::terms::Xtor {
                    prdcns: Cns,
                    name: Identifier::new(self.id),
                    args: bindings.into(),
                    ty: compile_ty(
                        &self
                            .scrutinee
                            .get_type()
                            .expect("Types should be annotated before translation"),
                    ),
                }
                .into();

                // 〚t〛_{new_cont}
                self.scrutinee.compile_with_cont(new_cont, state)
            }),
            state,
        )
    }
}

#[cfg(test)]
mod compile_tests {
    use crate::{
        compile::{Compile, CompileState},
        test_fixtures::{expected_lpair, lpair_i64},
    };
    use core_lang::syntax::{Identifier, Prd, Term, Ty};
    use core_macros::{covar, cut, dtor, id, mu};
    use fun::{
        parser::parse_term, syntax::context::TypingContext, test_common::symbol_table_lpair,
        typing::check::Check,
    };
    use std::collections::{HashSet, VecDeque};

    fn check_projection(name: &str) {
        let source = format!("new {{ fst => 1, snd => 2 }}.{name}[i64, i64]");
        let term_typed = parse_term(&source)
            .unwrap()
            .check(
                &mut symbol_table_lpair(),
                &TypingContext::default(),
                &fun::syntax::Ty::mk_i64(),
            )
            .unwrap();

        let declarations = [lpair_i64()];
        let mut state = CompileState {
            used_vars: HashSet::default(),
            data_types: &[],
            codata_types: &declarations,
            used_labels: &mut HashSet::default(),
            current_label: "",
            lifted_statements: &mut VecDeque::default(),
        };
        let result = term_typed.compile(&mut state, Ty::I64);
        let pair_ty = Ty::Decl(Identifier::new("LPair[i64, i64]".to_string()));

        // The enclosing mu binds a0; the comatch clauses bind a1 and a2.
        let expected: Term<Prd> = mu!(
            id!("a0"),
            cut!(
                expected_lpair("a1", "a2"),
                dtor!(
                    Identifier::new(name.to_string()),
                    [covar!(id!("a0"))],
                    pair_ty.clone()
                ),
                pair_ty
            )
        )
        .into();

        assert_eq!(result, expected);
    }

    #[test]
    fn compile_fst() {
        check_projection("fst");
    }

    #[test]
    fn compile_snd() {
        check_projection("snd");
    }
}
