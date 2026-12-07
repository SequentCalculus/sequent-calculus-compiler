//! This module contains the abstract syntax of mcode. A [program](Program) consists of labels
//! (`def`), functions (`fun`), and constant blocks (`val`). The body of a label is a
//! [statement](Statement), which is a sequence of instructions ending in a jump, an `extern`
//! statement, or `undefined`. All operands are [expressions](Expression), i.e., either a variable
//! or a value.

pub mod expressions;
pub mod names;
pub mod program;
pub mod statements;

mod printing;

pub use expressions::{Expression, Operator, Value};
pub use names::{ConstantName, FunctionName, Label, Variable};
pub use program::{Def, Fun, Program, Val};
pub use statements::{ExternClause, Statement};
