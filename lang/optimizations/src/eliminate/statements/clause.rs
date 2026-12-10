use std::rc::Rc;

use crate::eliminate::{Eliminate, EliminateState};
use axcut::{
    syntax::{Identifier, Statement, statements::Clause},
    traits::substitution::Subst,
};

// Eliminate this matching `Clause` by substituting the given xtor arguments into its body
pub fn eliminate_clause_with(
    clause: Clause,
    xtor_args: Vec<Identifier>,
    state: &mut EliminateState,
) -> Statement {
    let old = clause.context.iter_ids();
    let subst = old.zip(xtor_args).collect::<Vec<_>>();
    let substituted = clause.body.subst_sim(&subst);
    Rc::unwrap_or_clone(substituted.eliminate(state))
}

impl Eliminate for Clause {
    type Target = Self;
    fn eliminate(mut self, state: &mut EliminateState) -> Self::Target {
        self.body = state.with_bound(self.context.iter_ids(), |state| self.body.eliminate(state));
        self
    }
}
