use crate::eliminate::{
    Eliminate, EliminateState, flow::Value::Xtor, statements::clause::eliminate_clause_with,
};
use axcut::syntax::statements::{Statement, Switch};

impl Eliminate for Switch {
    type Target = Statement;
    fn eliminate(mut self, state: &mut EliminateState) -> Self::Target {
        if let Xtor(xtor, args) = &**state.value_of(&self.var)
            && let Some(pos) = self.clauses.iter().position(|clause| clause.xtor == *xtor)
        {
            let args = args.clone();
            let matching_clause = self.clauses.swap_remove(pos);
            // Eliminating the clause and thus doing a substitution
            // invalidates some of the flow information. The following
            // for-loop allows us to recover later on
            for (binder, arg) in matching_clause.context.iter_vars().zip(&args) {
                let value = state.value_of(arg).clone();
                state.flow.insert(binder.clone(), value);
                state.renamed_binders.insert(binder.id, arg.clone());
            }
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
