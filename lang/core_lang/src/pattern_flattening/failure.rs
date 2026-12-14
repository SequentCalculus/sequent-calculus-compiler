//! Failure targets used during Core pattern compilation.

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::syntax::{Call, Exit, Literal, Statement, Term, Ty, TypingContext};
use crate::traits::TypedFreeVars;

/// The fallback used when no row matches the current subproblem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureTarget {
    /// A failure path unreachable in an exhaustive source match.
    Impossible,
    /// Calls a generated top-level failure handler with its required arguments.
    Call(Call),
}

impl FailureTarget {
    /// Builds an existing Core Statement for this failure target.
    ///
    /// Impossible paths are represented by a nonzero exit.
    pub fn emit(&self) -> Statement {
        match self {
            Self::Impossible => {
                let literal = Term::Literal(Literal { lit: 1 });

                Statement::Exit(Exit {
                    arg: Rc::new(literal),
                    ty: Ty::I64,
                })
            }
            Self::Call(call) => Statement::Call(call.clone()),
        }
    }
}

/// Collects free variables and covariables in a deterministic parameter order.
///
/// The same order must be used for handler parameters and call arguments.
pub fn free_context(statement: &Statement) -> TypingContext {
    let mut free_vars = BTreeSet::new();
    statement.typed_free_vars(&mut free_vars);

    let mut context = TypingContext::default();

    for binding in free_vars {
        context.bindings.push(binding);
    }

    context
}
