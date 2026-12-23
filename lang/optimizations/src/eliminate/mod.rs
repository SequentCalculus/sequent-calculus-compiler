mod expand_call_sites;
mod flow;
mod lift;
pub mod program;
mod statements;

use axcut::syntax::Identifier;
use lift::Lifter;
use std::rc::Rc;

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
}

impl EliminateState {
    fn value_of(&self, ident: &Identifier) -> &Value {
        self.flow
            .get(ident)
            .unwrap_or_else(|| panic!("No flow information for {:?}!!", ident))
            .as_ref()
    }
}
