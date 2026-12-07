//! This module defines the declarations and programs of mcode.

use super::expressions::Value;
use super::names::{ConstantName, FunctionName, Label, Variable};
use super::statements::Statement;

/// This struct defines a label declaration `def label[parameters] = body`. For the first label of
/// a program, the parameters are bound positionally to the arguments of the host. For every other
/// label, they only annotate the free variables of the body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def {
    /// The name of the label
    pub label: Label,
    /// The parameters of the first label, or the free-variable annotation of any other label
    pub parameters: Vec<Variable>,
    /// The statement executed when jumping to the label
    pub body: Statement,
}

/// This struct defines a function declaration `fun name(parameters) = target`. Invoking the
/// function binds the arguments positionally to the parameters, discards all other variables, and
/// continues at the target label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fun {
    /// The name of the function
    pub name: FunctionName,
    /// The parameters to which the arguments are bound
    pub parameters: Vec<Variable>,
    /// The label at which execution continues
    pub target: Label,
}

/// This struct defines a constant block `val name = values`, which can be read with `fetch`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Val {
    /// The name of the constant block
    pub name: ConstantName,
    /// The contents of the constant block
    pub values: Vec<Value>,
}

/// This struct defines programs in mcode. They consist of a list of labels, a list of functions,
/// and a list of constant blocks. Execution begins at the first label, so the order of the labels
/// matters, while the order of functions and constant blocks does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    /// The labels, starting with the entry point
    pub defs: Vec<Def>,
    /// The functions
    pub funs: Vec<Fun>,
    /// The constant blocks
    pub vals: Vec<Val>,
}
