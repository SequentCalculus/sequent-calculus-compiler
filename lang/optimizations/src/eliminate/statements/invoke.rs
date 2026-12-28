use crate::eliminate::{
    Eliminate, EliminateState, flow::Value::Create, statements::clause::eliminate_clause_with,
};
use axcut::syntax::statements::{Invoke, Statement};

impl Eliminate for Invoke {
    type Target = Statement;
    fn eliminate(self, state: &mut EliminateState) -> Self::Target {
        let Create(clauses) = &**state.value_of(&self.var) else {
            return self.into();
        };
        let Some(matching_clause) = clauses.iter().find(|c| c.xtor == self.tag).cloned() else {
            return self.into();
        };

        eliminate_clause_with(matching_clause, self.args.vars(), state)
    }
}
