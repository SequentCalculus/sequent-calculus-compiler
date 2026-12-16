use crate::eliminate::{
    Eliminate, EliminateState, flow::Value, statements::clause::eliminate_clause_with,
};
use axcut::{
    syntax::statements::{Invoke, Statement},
    traits::free_vars::FreeVars,
};
use std::collections::HashSet;

impl Eliminate for Invoke {
    type Target = Statement;
    fn eliminate(self, state: &mut EliminateState) -> Self::Target {
        let Some(Value::Create(create_var)) = state.known_value(&self.var) else {
            return self.into();
        };
        let Some(matching_clause) = state
            .flow
            .create_clauses
            .get(&create_var)
            .and_then(|clauses| clauses.iter().find(|c| c.xtor == self.tag))
            .cloned()
        else {
            return self.into();
        };

        // The clause body may refer to variables from where the closure was created
        let mut free_vars = HashSet::new();
        let _ = matching_clause.body.clone().free_vars(&mut free_vars);
        for id in matching_clause.context.iter_ids() {
            free_vars.remove(&id);
        }
        if !free_vars.is_subset(&state.scope) {
            return self.into();
        }

        eliminate_clause_with(matching_clause, self.args.vars(), state)
    }
}
