//! This module defines the values, expressions, and operators of mcode.

use super::names::{ConstantName, FunctionName, Variable};

/// This enum defines the values that can be written in mcode programs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// A 64-bit word, written in decimal. For now only positive numbers are allowed.
    Word(u64),
    /// The name of a function, which can be called with `invoke`.
    Function(FunctionName),
    /// The name of a constant block, which can be read with `fetch`.
    Constant(ConstantName),
    /// The null reference, which `check` distinguishes from references to heap blocks.
    Null,
    /// The undefined value. Passing it around is allowed, observing it is undefined behavior.
    Undefined,
}

/// This enum defines the expressions of mcode, which are the operands of all statements. An
/// expression is either a variable or a value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expression {
    /// A variable, which evaluates to the value it currently holds.
    Variable(Variable),
    /// A value, which evaluates to itself.
    Value(Value),
}

impl From<Variable> for Expression {
    fn from(variable: Variable) -> Expression {
        Expression::Variable(variable)
    }
}

impl From<Value> for Expression {
    fn from(value: Value) -> Expression {
        Expression::Value(value)
    }
}

/// This enum defines the binary operators of mcode. All operators take two words and return a
/// word. The comparison operators return 1 if the comparison holds and 0 otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operator {
    /// Addition modulo 2^64, written `add`.
    Add,
    /// Subtraction modulo 2^64, written `sub`.
    Sub,
    /// Multiplication modulo 2^64, written `mul`.
    Mul,
    /// Unsigned division, written `div`. Division by zero is undefined behavior.
    Div,
    /// Unsigned remainder, written `mod`. Division by zero is undefined behavior.
    Mod,
    /// Bitwise and, written `and`.
    And,
    /// Bitwise exclusive or, written `xor`.
    Xor,
    /// Equality, written `equ`.
    Equ,
    /// Unsigned less-than, written `sma`.
    Sma,
    /// Unsigned greater-than, written `gre`.
    Gre,
}
