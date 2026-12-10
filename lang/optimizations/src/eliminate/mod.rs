mod flow;
mod lift;
pub mod program;
mod statements;

use axcut::syntax::{ID, Identifier};
use flow::{Flow, Value};
use lift::Lifter;
use std::{collections::HashSet, rc::Rc};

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
    /// A variable has a known value if exactly one value flows into it and that value is not a
    /// wire. Wires are not followed. No entry means the value is unknown.
    fn known_value(&self, var: &Identifier) -> Option<Value> {
        match self.flow.from.get(var) {
            Some(values) if values.len() == 1 => match values.iter().next() {
                Some(Value::Wire(_)) | None => None,
                Some(value) => Some(value.clone()),
            },
            _ => None,
        }
    }

    fn known_lit(&self, var: &Identifier) -> Option<i64> {
        match self.known_value(var) {
            Some(Value::Lit(lit)) => Some(lit),
            _ => None,
        }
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
