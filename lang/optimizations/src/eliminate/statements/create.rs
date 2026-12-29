use crate::eliminate::{Eliminate, EliminateState};
use axcut::syntax::statements::Create;

impl Eliminate for Create {
    type Target = Self;
    fn eliminate(mut self, state: &mut EliminateState) -> Self::Target {
        self.clauses = self
            .clauses
            .into_iter()
            .map(|clause| clause.eliminate(state))
            .collect();
        self.next = self.next.eliminate(state);
        self
    }
}
