//! This module defines the context of a statement, which lists the AxCut variables in the order
//! of the AxCut context. Each AxCut variable is held by the mcode variable with its name and id,
//! see [`variable`].

use axcut::syntax::{ContextBinding, Identifier};
use mcode::syntax::{Expression, Variable};

use crate::names::variable;

/// This struct defines the context. It lists the AxCut variables in the order of the AxCut
/// context. Variables are compared by their id, not by their name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Context {
    variables: Vec<Identifier>,
}

impl Context {
    /// This function creates a context from a list of AxCut variables.
    /// - `variables` are the variables in the order of the AxCut context.
    pub fn new(variables: Vec<Identifier>) -> Context {
        Context { variables }
    }

    /// This function decides whether an AxCut variable is in the context.
    /// - `var` is the AxCut variable.
    fn contains(&self, var: &Identifier) -> bool {
        self.variables.iter().any(|bound| bound.id == var.id)
    }

    /// This function returns the mcode variable holding an AxCut variable of the context.
    /// - `var` is the AxCut variable.
    ///
    /// # Panics
    ///
    /// A panic is caused if the variable is not in the context, which means that the AxCut
    /// program was not linearized.
    pub fn lookup(&self, var: &Identifier) -> Variable {
        assert!(self.contains(var), "variable {var:?} is not in the context");
        variable(var)
    }

    /// This function adds a variable at the end of the context.
    /// - `var` is the AxCut variable.
    ///
    /// # Panics
    ///
    /// A panic is caused if the variable is already in the context, because its mcode variable
    /// would be overwritten while its value is still needed.
    pub fn push(&mut self, var: Identifier) {
        assert!(!self.contains(&var), "variable {var:?} is bound twice");
        self.variables.push(var);
    }

    /// This function removes the given AxCut variables from the end of the context and returns
    /// their mcode variables in the same order.
    /// - `vars` are the AxCut variables at the end of the context.
    ///
    /// # Panics
    ///
    /// A panic is caused if the end of the context does not consist of exactly these variables,
    /// which means that the AxCut program was not linearized.
    pub fn pop_tail(&mut self, vars: &[Identifier]) -> Vec<Variable> {
        assert!(
            vars.len() <= self.variables.len(),
            "context is shorter than {vars:?}"
        );
        let tail = self.variables.split_off(self.variables.len() - vars.len());
        tail.iter()
            .zip(vars)
            .map(|(bound, var)| {
                assert_eq!(
                    bound.id, var.id,
                    "{var:?} is not at its place in the context"
                );
                variable(bound)
            })
            .collect()
    }

    /// This function removes the given AxCut variable from the end of the context and returns
    /// its mcode variable.
    /// - `var` is the AxCut variable at the end of the context.
    ///
    /// # Panics
    ///
    /// A panic is caused if the end of the context is not this variable, which means that the
    /// AxCut program was not linearized.
    pub fn pop(&mut self, var: &Identifier) -> Variable {
        self.pop_tail(std::slice::from_ref(var)).remove(0)
    }

    /// This function computes the context after a `substitute` and the copies it needs. The new
    /// context consists of the new bindings. A new binding with the id of the old variable it
    /// replaces is the same variable and needs no copy. Every other new binding gets a copy of
    /// the value of the old variable. The copies have to happen simultaneously.
    /// - `rearrange` are the pairs of new bindings and old variables of the `substitute`.
    ///
    /// # Panics
    ///
    /// A panic is caused if an old variable is not in the context or a new variable is bound
    /// twice.
    pub fn substitute(
        &self,
        rearrange: &[(ContextBinding, Identifier)],
    ) -> (Context, Vec<(Variable, Expression)>) {
        let mut context = Context::default();
        let mut copies = Vec::new();
        for (new, old) in rearrange {
            let value = self.lookup(old);
            if new.var.id != old.id {
                copies.push((variable(&new.var), value.into()));
            }
            context.push(new.var.clone());
        }
        (context, copies)
    }

    /// This function returns the mcode variables in the order of the context.
    pub fn variables(&self) -> Vec<Variable> {
        self.variables.iter().map(variable).collect()
    }
}
