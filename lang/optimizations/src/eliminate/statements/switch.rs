use crate::eliminate::{
    Eliminate, EliminateState, flow::Value, statements::clause::eliminate_clause_with,
};
use axcut::syntax::statements::{Statement, Switch};

impl Eliminate for Switch {
    type Target = Statement;
    fn eliminate(mut self, state: &mut EliminateState) -> Self::Target {
        if let Some(Value::Xtor(xtor, args)) = state.known_value(&self.var)
            && state.in_scope(args.iter())
            && let Some(pos) = self.clauses.iter().position(|clause| clause.xtor == xtor)
        {
            let matching_clause = self.clauses.swap_remove(pos);
            return eliminate_clause_with(matching_clause, args, state);
        }

        self.clauses = self
            .clauses
            .into_iter()
            .map(|clause| clause.eliminate(state))
            .collect();
        self.into()
    }
}
