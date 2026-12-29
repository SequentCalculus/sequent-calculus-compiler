mod expand_definitions;
mod flow;
mod lift;
pub mod program;
mod statements;

use axcut::syntax::{ID, Identifier};
use lift::Lifter;
use std::{collections::HashMap, rc::Rc};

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
    renamed_binders: HashMap<ID, Identifier>,
}

impl EliminateState {
    /// The substitution that replaces all renamed binders
    fn renaming(&self) -> Vec<(ID, Identifier)> {
        self.renamed_binders
            .iter()
            .map(|(old, mut new)| {
                while let Some(next) = self.renamed_binders.get(&new.id) {
                    new = next;
                }
                (*old, new.clone())
            })
            .collect()
    }

    fn value_of(&self, ident: &Identifier) -> &Rc<Value> {
        self.flow
            .get(ident)
            .unwrap_or_else(|| panic!("No flow information for {:?}!!", ident))
    }
}
