//! This module defines the renaming ρ, which maps the variables of the AxCut context to the mcode
//! variables holding their values.

use axcut::syntax::{ContextBinding, Identifier};
use mcode::syntax::Variable;

/// This struct defines the renaming ρ. It mirrors the AxCut context: the entries are in the same
/// order as the bindings of the context, and each maps an AxCut variable to an mcode variable.
/// Several AxCut variables can map to the same mcode variable after a `substitute` has duplicated
/// a variable. Variables are looked up by their id, not by their name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renaming {
    bindings: Vec<(Identifier, Variable)>,
}

impl Renaming {
    /// This function creates a renaming from a list of pairs of AxCut and mcode variables.
    /// - `bindings` are the pairs in the order of the AxCut context.
    pub fn new(bindings: Vec<(Identifier, Variable)>) -> Renaming {
        Renaming { bindings }
    }

    /// This function looks up the mcode variable of an AxCut variable.
    /// - `var` is the AxCut variable.
    ///
    /// # Panics
    ///
    /// A panic is caused if the variable is not in the context, which means that the AxCut
    /// program was not linearized.
    pub fn lookup(&self, var: &Identifier) -> &Variable {
        self.bindings
            .iter()
            .rev()
            .find(|(bound, _)| bound.id == var.id)
            .map(|(_, variable)| variable)
            .unwrap_or_else(|| panic!("variable {var:?} is not in the context"))
    }

    /// This function adds a binding at the end of the renaming.
    /// - `var` is the AxCut variable.
    /// - `variable` is the mcode variable holding its value.
    pub fn push(&mut self, var: Identifier, variable: Variable) {
        self.bindings.push((var, variable));
    }

    /// This function removes the bindings for the given AxCut variables from the end of the
    /// renaming and returns their mcode variables in the same order.
    /// - `vars` are the AxCut variables at the end of the context.
    ///
    /// # Panics
    ///
    /// A panic is caused if the end of the renaming does not consist of exactly these variables,
    /// which means that the AxCut program was not linearized.
    pub fn pop_tail(&mut self, vars: &[Identifier]) -> Vec<Variable> {
        assert!(
            vars.len() <= self.bindings.len(),
            "context is shorter than {vars:?}"
        );
        let tail = self.bindings.split_off(self.bindings.len() - vars.len());
        tail.into_iter()
            .zip(vars)
            .map(|((bound, variable), var)| {
                assert_eq!(
                    bound.id, var.id,
                    "{var:?} is not at its place in the context"
                );
                variable
            })
            .collect()
    }

    /// This function removes the binding for the given AxCut variable from the end of the
    /// renaming and returns its mcode variable.
    /// - `var` is the AxCut variable at the end of the context.
    ///
    /// # Panics
    ///
    /// A panic is caused if the end of the renaming is not this variable, which means that the
    /// AxCut program was not linearized.
    pub fn pop(&mut self, var: &Identifier) -> Variable {
        self.pop_tail(std::slice::from_ref(var)).remove(0)
    }

    /// This function computes the renaming after a `substitute`. The new context consists of the
    /// new bindings, each of which takes the mcode variable of the old variable it replaces.
    /// - `rearrange` are the pairs of new bindings and old variables of the `substitute`.
    pub fn substitute(&self, rearrange: &[(ContextBinding, Identifier)]) -> Renaming {
        Renaming {
            bindings: rearrange
                .iter()
                .map(|(new, old)| (new.var.clone(), self.lookup(old).clone()))
                .collect(),
        }
    }

    /// This function returns the mcode variables in the order of the context.
    pub fn variables(&self) -> Vec<Variable> {
        self.bindings
            .iter()
            .map(|(_, variable)| variable.clone())
            .collect()
    }
}
