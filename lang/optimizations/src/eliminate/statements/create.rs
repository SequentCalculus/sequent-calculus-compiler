use crate::eliminate::{Eliminate, EliminateState};
use axcut::syntax::statements::Create;

impl Eliminate for Create {
    type Target = Self;
    fn eliminate(mut self, state: &mut EliminateState) -> Self::Target {
        self.clauses = self
            .clauses
            .into_iter()
            .map(|c| c.eliminate(state))
            .collect();
        self.next = state.with_bound([self.var.id], |state| self.next.eliminate(state));
        self
    }
}
