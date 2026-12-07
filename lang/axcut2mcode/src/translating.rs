//! This module defines a trait for the translation from linearized [AxCut](axcut) into
//! [mcode](mcode), together with the state threaded through the translation.

use axcut::syntax::{Identifier, TypeDeclaration};
use mcode::syntax::{Def, Fun, Label, Val, Variable};

use crate::names::Names;
use crate::renaming::Renaming;

use std::collections::HashMap;

/// This struct defines the state of the translation from linearized [AxCut](axcut) into
/// [mcode](mcode). It consists of the type declarations, the name generator, the label of each
/// top-level definition, the parameters of each label, and the labels, functions, and constant
/// blocks emitted while translating the bodies.
pub struct TranslatingState<'a> {
    /// The type declarations of the AxCut program
    pub types: &'a [TypeDeclaration],
    /// The generator for fresh names
    pub names: Names,
    /// The mcode label of each top-level definition
    pub defines: HashMap<Identifier, Label>,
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
