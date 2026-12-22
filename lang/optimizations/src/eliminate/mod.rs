mod flow;
mod lift;
pub mod program;
mod statements;

use axcut::syntax::{ID, Identifier};
use lift::Lifter;
use std::{collections::HashSet, rc::Rc};

use crate::eliminate::flow::{Flow, Value};

trait Eliminate {
    type Target;
    fn eliminate(self, state: &mut EliminateState) -> Self::Target;
}

impl<T: Eliminate + Clone> Eliminate for Rc<T> {
    type Target = Rc<T::Target>;
    fn eliminate(self, state: &mut EliminateState) -> Self::Target {
        Rc::new(Rc::unwrap_or_clone(self).eliminate(state))
    }
}

struct EliminateState {
    lifter: Lifter,
    flow: Flow,
    // The flow is global, so a known value may mention variables that are not in scope
    scope: HashSet<ID>,
}

impl EliminateState {
    fn value_of(&self, ident: &Identifier) -> &Value {
        self.flow.get(ident)
            .unwrap_or_else(|| panic!("No flow information for {:?}!!", ident))
            .as_ref()
    }

    fn in_scope<'b>(&self, mut vars: impl Iterator<Item = &'b Identifier>) -> bool {
        vars.all(|var| self.scope.contains(&var.id))
    }

    fn with_bound<T>(
        &mut self,
        ids: impl IntoIterator<Item = ID>,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let ids: Vec<ID> = ids.into_iter().collect();
        self.scope.extend(ids.iter().copied());
        let result = f(self);
        for id in ids {
            self.scope.remove(&id);
        }
        result
    }
}
