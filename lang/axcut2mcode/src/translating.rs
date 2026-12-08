//! This module defines a trait for the translation from linearized [AxCut](axcut) into
//! [mcode](mcode), together with the state threaded through the translation.

use axcut::syntax::{Identifier, TypeDeclaration};
use mcode::syntax::{Def, Fun, Label, Statement, Val, Variable};

use crate::names::Names;
use crate::renaming::Renaming;

use std::collections::HashMap;

/// This struct defines the state of the translation from linearized [AxCut](axcut) into
/// [mcode](mcode). It consists of the type declarations, the name generator, the label of each
/// top-level definition, the prefix of the names emitted for the body currently translated, the
/// parameters of each label, and the labels, functions, and constant blocks emitted while
/// translating the bodies.
pub struct TranslatingState<'a> {
    /// The type declarations of the AxCut program
    pub types: &'a [TypeDeclaration],
    /// The generator for fresh names
    pub names: Names,
    /// The mcode label of each top-level definition
    pub defines: HashMap<Identifier, Label>,
    /// The name of the top-level definition or of the function for a clause of a closure whose
    /// body is currently translated, which prefixes the names of the labels, functions, and
    /// constant blocks emitted for the body
    pub prefix: String,
    /// The parameters of each mcode label, i.e., of each top-level definition and each emitted
    /// label
    pub label_parameters: HashMap<Label, Vec<Variable>>,
    /// The labels emitted for parts of the bodies, in the order of their creation
    pub emitted_defs: Vec<Def>,
    /// The functions emitted for the methods of closures
    pub funs: Vec<Fun>,
    /// The constant blocks emitted for the method tables of closures
    pub vals: Vec<Val>,
}

impl TranslatingState<'_> {
    /// This function emits a label for a part of a body and returns the label. The label is
    /// generated before the body is translated, and the label is placed before all labels emitted
    /// while translating its body, so the labels appear in the order in which they are nested.
    /// The annotation of the label consists of the free variables of its body, where a jump
    /// needs the parameters of its target.
    /// - `hint` is appended to the prefix of the body currently translated to form the name of
    ///   the label.
    /// - `translate_body` translates the body of the label.
    pub fn emit_def(
        &mut self,
        hint: &str,
        translate_body: impl FnOnce(&mut Self) -> Statement,
    ) -> Label {
        let label = self.names.fresh_label(&format!("{}_{hint}", self.prefix));
        let position = self.emitted_defs.len();
        let body = translate_body(self);
        let parameters: Vec<Variable> = body
            .free_variables(&|target| self.label_parameters[target].clone())
            .into_iter()
            .collect();
        self.label_parameters
            .insert(label.clone(), parameters.clone());
        self.emitted_defs.insert(
            position,
            Def {
                label: label.clone(),
                parameters,
                body,
            },
        );
        label
    }
}

/// This trait provides a method for the translation from linearized [AxCut](axcut) into
/// [mcode](mcode).
pub trait Translating {
    type Target;
    /// This method translates an AxCut statement into mcode. The AxCut program has to be
    /// linearized, so the context of each statement is exactly what the statement consumes.
    /// - `rho` is the [renaming](Renaming) of the current context into mcode variables.
    /// - `state` is the [state](TranslatingState) threaded through the translation.
    fn translate(&self, rho: Renaming, state: &mut TranslatingState) -> Self::Target;
}
