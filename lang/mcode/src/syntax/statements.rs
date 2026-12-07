//! This module defines the statements of mcode.

use super::expressions::{Expression, Operator};
use super::names::{Label, Variable};

/// This struct defines a clause of an `extern` statement, written `(x, ...) -> l`. If the world
/// continues the program with this clause, the results are bound positionally to the parameters
/// and execution continues at the target label. All other variables are kept.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternClause {
    /// The variables to which the results are bound
    pub parameters: Vec<Variable>,
    /// The label at which execution continues
    pub target: Label,
}

/// This enum defines the statements of mcode. A statement is a sequence of instructions, each of
/// which contains the remaining statement in `next`. The sequence ends in one of the terminators
/// `jump`, `switch`, `invoke`, `extern`, or `undefined`. The terminators `jump`, `switch`, and
/// `extern` keep all variables, while `invoke` binds the parameters of the function and keeps no
/// other variable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    /// An operation `target = operator left right; next`.
    Operation {
        target: Variable,
        operator: Operator,
        left: Expression,
        right: Expression,
        next: Box<Statement>,
    },
    /// A read from a constant block `target = fetch constant index; next`.
    Fetch {
        target: Variable,
        constant: Expression,
        index: Expression,
        next: Box<Statement>,
    },
    /// An allocation `target = new size; next` of a heap block with `size` words, each initialized
    /// with the undefined value.
    New {
        target: Variable,
        size: Expression,
        next: Box<Statement>,
    },
    /// A read from a heap block `target = get reference index; next`.
    Get {
        target: Variable,
        reference: Expression,
        index: Expression,
        next: Box<Statement>,
    },
    /// A write to a heap block `set reference index value; next`.
    Set {
        reference: Expression,
        index: Expression,
        value: Expression,
        next: Box<Statement>,
    },
    /// A deallocation `delete reference size; next` of a heap block with exactly `size` words.
    Delete {
        reference: Expression,
        size: Expression,
        next: Box<Statement>,
    },
    /// A null check `target = check reference; next`, which yields 1 for a reference to a heap
    /// block and 0 for `null`.
    Check {
        target: Variable,
        reference: Expression,
        next: Box<Statement>,
    },
    /// A simultaneous binding `let x = e, ...; next`. The targets must be distinct.
    Let {
        bindings: Vec<(Variable, Expression)>,
        next: Box<Statement>,
    },
    /// A direct jump `jump target`.
    Jump { target: Label },
    /// An indexed jump `switch scrutinee(l, ...)`. The word selects the label, an index out of
    /// range is undefined behavior.
    Switch {
        scrutinee: Expression,
        targets: Vec<Label>,
    },
    /// An indirect jump `invoke callee(e, ...)` to a function with positional arguments.
    Invoke {
        callee: Expression,
        arguments: Vec<Expression>,
    },
    /// An interaction with the world `extern name(e, ..., (x, ...) -> l, ...)`. Which names
    /// exist is not part of mcode, the specification interprets `exit`, `output`, and `input`.
    Extern {
        name: String,
        arguments: Vec<Expression>,
        clauses: Vec<ExternClause>,
    },
    /// Undefined behavior, written `undefined`.
    Undefined,
}
