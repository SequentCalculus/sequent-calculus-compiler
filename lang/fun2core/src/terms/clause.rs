//! This module defines the translation for a clause in a pattern or copattern match.

use crate::copatterns::compile_copattern;
use crate::patterns::compile_pattern;
use crate::{
    compile::{Compile, CompileState},
    types::compile_ty,
};
use core_lang::{
    pattern_typing::PatternSignature,
    syntax::{AnyPattern, Chirality, XVar, names::Identifier, terms::Cns},
};
use fun::syntax::copatterns::Copattern as FunCopattern;
use fun::syntax::patterns::Pattern as FunPattern;
use fun::traits::OptTyped;

use std::rc::Rc;

/// This function translates an annotated
/// [case clause in Fun](fun::syntax::terms::Clause) into a
/// [nested clause in Core](core_lang::syntax::terms::NestedClause).
///
/// The head is translated as a producer pattern.
/// The body is translated with [Compile::compile_with_cont] using the
/// supplied result consumer. Pattern binders scope over the generated statement.
pub fn compile_clause(
    clause: fun::syntax::terms::Clause<FunPattern>,
    cont: core_lang::syntax::terms::Term<Cns>,
    state: &mut CompileState,
    signature: &PatternSignature<'_>,
) -> core_lang::syntax::terms::NestedClause {
    // Translate the head without flattening its nested patterns.
    let pattern = compile_pattern(clause.head, Chirality::Prd, signature);
    // Send the clause body's result to the supplied consumer.
    let body = clause.body.compile_with_cont(cont, state);

    core_lang::syntax::terms::NestedClause {
        pattern,
        body: Rc::new(body),
    }
}

/// This function translates an annotated
/// [comatch clause in Fun](fun::syntax::terms::Clause) into a
/// [nested clause in Core](core_lang::syntax::terms::NestedClause).
///
/// A fresh result consumer closes the clause head and is shared with the
/// body translation. Its type is the clause body's type.
///
/// # Panics
///
/// Panics if required type annotations or signatures are missing,
/// or checked translation invariants are violated.
pub fn compile_coclause(
    clause: fun::syntax::terms::Clause<FunCopattern>,
    state: &mut CompileState,
    signature: &PatternSignature<'_>,
) -> core_lang::syntax::terms::NestedClause {
    let ty = compile_ty(
        &clause
            .get_type()
            .expect("Types should be annotated before translation"),
    );
    // Create one fresh consumer for this clause's result.
    let fresh_covar = state.fresh_covar();
    let name = Identifier::new(fresh_covar);
    let alpha = XVar::covar(name, ty);

    // Bind the consumer in the head and use the same name when translating the body.
    let pattern = compile_copattern(clause.head, alpha.clone(), signature);
    let body = clause.body.compile_with_cont(alpha.into(), state);

    core_lang::syntax::terms::NestedClause {
        pattern: AnyPattern::Consumer(pattern),
        body: Rc::new(body),
    }
}
