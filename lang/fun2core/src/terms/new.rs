//! This module defines the translation of a copattern match.

use crate::{
    compile::{Compile, CompileState},
    terms::clause::compile_coclause,
    types::compile_ty,
};
use core_lang::pattern_typing::PatternSignature;
use core_lang::syntax::{
    Ty,
    terms::{Cns, Prd},
};

use std::rc::Rc;

impl Compile for fun::syntax::terms::New {
    /// This implementation translates a checked
    /// [Fun comatch](fun::syntax::terms::New) into a
    /// [nested Core producer](core_lang::syntax::terms::NestedXCase).
    ///
    /// ```text
    /// 〚new { q_i => p_i }〛
    ///   = new^N { Q[q_i]_a_i => 〚p_i〛_a_i }
    /// ```
    ///
    /// Here q_i is a non-empty observation path or an outer wildcard.
    /// Each a_i is fresh and has the translated clause body's type.
    /// For a wildcard, Q[_]_a_i is the consumer binder a_i.
    /// Clause order is preserved; flattening happens in a later Core pass.
    ///
    /// # Panics
    ///
    /// Panics if required type annotations or signatures are missing,
    /// or checked translation invariants are violated.
    fn compile(self, state: &mut CompileState, _ty: Ty) -> core_lang::syntax::terms::Term<Prd> {
        // Resolve clause heads against the translated data and codata declarations.
        let signature = PatternSignature {
            data_types: state.data_types,
            codata_types: state.codata_types,
        };
        core_lang::syntax::terms::NestedXCase {
            prdcns: Prd,
            clauses: self
                .clauses
                .into_iter()
                .map(|clause| compile_coclause(clause, state, &signature))
                .collect(),
            ty: compile_ty(
                &self
                    .ty
                    .expect("Types should be annotated before translation"),
            ),
        }
        .into()
    }

    /// This implementation sends the
    /// [translated comatch](Compile::compile) to the supplied consumer
    /// using a [Core cut](core_lang::syntax::statements::Cut).
    ///
    /// ```text
    /// 〚new { q_i => p_i }〛_c
    ///   = ⟨〚new { q_i => p_i }〛 | c⟩
    /// ```
    ///
    /// The cut uses the overall codata type of the comatch.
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
        let ty = compile_ty(
            &self
                .ty
                .clone()
                .expect("Types should be annotated before translation"),
        );
        // Connect the constructed object to the surrounding result consumer.
        core_lang::syntax::statements::Cut {
            producer: Rc::new(self.compile(state, ty.clone())),
            ty,
            consumer: Rc::new(cont),
        }
        .into()
    }
}

#[cfg(test)]
mod compile_tests {
    use crate::{
        compile::{Compile, CompileState},
        test_fixtures::{expected_lpair, lpair_i64},
    };
    use core_lang::syntax::{Identifier, Ty};
    use fun::{
        parse_term,
        syntax::{Ty as FunTy, TypeArgs, context::TypingContext},
        test_common::symbol_table_lpair,
        typing::check::Check,
    };
    use std::collections::{HashSet, VecDeque};

    #[test]
    fn compile_lpair() {
        let term = parse_term!("new { fst => 1, snd => 2 }");
        let term_typed = term
            .check(
                &mut symbol_table_lpair(),
                &TypingContext::default(),
                &FunTy::mk_decl(
                    "LPair",
                    TypeArgs::mk(vec![FunTy::mk_i64(), FunTy::mk_i64()]),
                ),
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
        let pair_ty = Ty::Decl(Identifier::new("LPair[i64, i64]".to_string()));

        let result = term_typed.compile(&mut state, pair_ty);

        assert_eq!(result, expected_lpair("a0", "a1"));
    }
}
